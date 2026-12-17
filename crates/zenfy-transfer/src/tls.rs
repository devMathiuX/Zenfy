//! TLS 1.3 configuration with fingerprint pinning instead of a CA (ADR 0008).

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, Error, SignatureScheme};
use zenfy_crypto::{Identity, certificate_public_key, fingerprint_of};
use zenfy_proto::{ALPN, Fingerprint};

// `ring`'s provider has no post-quantum key exchange; rustls marks it deprecated
// for that reason. We accept this for now (ADR 0008): it keeps the build small
// and portable to Android/iOS. Revisit with aws-lc-rs before v1.0.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Returns the fingerprint of a peer certificate, if it carries exactly one Ed25519 key.
#[must_use]
pub fn cert_fingerprint(cert: &CertificateDer<'_>) -> Option<Fingerprint> {
    certificate_public_key(cert.as_ref()).map(|pk| fingerprint_of(&pk))
}

fn verify_ed25519(
    message: &[u8],
    cert: &CertificateDer<'_>,
    dss: &DigitallySignedStruct,
) -> Result<HandshakeSignatureValid, Error> {
    if dss.scheme != SignatureScheme::ED25519 {
        return Err(Error::PeerIncompatible(
            rustls::PeerIncompatible::NoSignatureSchemesInCommon,
        ));
    }
    let pk = certificate_public_key(cert.as_ref()).ok_or(Error::InvalidCertificate(
        rustls::CertificateError::BadEncoding,
    ))?;
    if zenfy_crypto::verify(&pk, message, dss.signature()) {
        Ok(HandshakeSignatureValid::assertion())
    } else {
        Err(Error::InvalidCertificate(
            rustls::CertificateError::BadSignature,
        ))
    }
}

fn check_cert(cert: &CertificateDer<'_>, pin: Option<&Fingerprint>) -> Result<(), Error> {
    let fp = cert_fingerprint(cert).ok_or(Error::InvalidCertificate(
        rustls::CertificateError::BadEncoding,
    ))?;
    match pin {
        Some(p) if *p != fp => Err(Error::InvalidCertificate(
            rustls::CertificateError::ApplicationVerificationFailure,
        )),
        _ => Ok(()),
    }
}

#[derive(Debug)]
struct PinVerifier {
    pin: Option<Fingerprint>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        check_cert(end_entity, self.pin.as_ref())?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls13RequiredForQuic,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_ed25519(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

#[derive(Debug)]
struct AnyPeerVerifier;

impl ClientCertVerifier for AnyPeerVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        check_cert(end_entity, None)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls13RequiredForQuic,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_ed25519(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

/// Local certificate and key in rustls form.
pub(crate) struct LocalCert {
    cert: CertificateDer<'static>,
    key: Vec<u8>,
}

impl LocalCert {
    pub(crate) fn new(identity: &Identity) -> Result<Self, zenfy_crypto::CryptoError> {
        Ok(Self {
            cert: CertificateDer::from(identity.certificate_der()?),
            key: identity.to_pkcs8().to_vec(),
        })
    }

    fn key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone()))
    }
}

/// Builds the server-side rustls config: TLS 1.3 only, mutual auth, ALPN `zenfy/1`.
pub(crate) fn server_config(local: &LocalCert) -> Result<rustls::ServerConfig, Error> {
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(Arc::new(AnyPeerVerifier))
        .with_single_cert(vec![local.cert.clone()], local.key())?;
    cfg.alpn_protocols = vec![ALPN.to_vec()];
    Ok(cfg)
}

/// Builds a client-side rustls config, optionally pinning the server's fingerprint.
pub(crate) fn client_config(
    local: &LocalCert,
    pin: Option<Fingerprint>,
) -> Result<rustls::ClientConfig, Error> {
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinVerifier { pin }))
        .with_client_auth_cert(vec![local.cert.clone()], local.key())?;
    cfg.alpn_protocols = vec![ALPN.to_vec()];
    Ok(cfg)
}
