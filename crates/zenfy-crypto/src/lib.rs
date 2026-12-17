//! Device identity (Ed25519), self-signed certificates, fingerprints and the
//! first-contact pairing code.
//!
//! Pure: no file or network I/O and no async runtime. The only system call is
//! the OS random number generator. Storing the identity is the caller's job.

#![forbid(unsafe_code)]

use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use zenfy_proto::{DeviceId, Fingerprint};

mod pairing;

pub use pairing::{PairingCode, commitment, pairing_code, verify_commitment};

/// Errors from identity and certificate operations.
#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    /// The OS random number generator failed.
    #[error("random number generator failed")]
    Rng,
    /// Stored key bytes are not a valid Ed25519 PKCS#8 document.
    #[error("invalid identity key")]
    InvalidKey,
    /// The certificate could not be generated.
    #[error("certificate generation failed: {0}")]
    Certificate(String),
}

/// Fingerprint of an Ed25519 public key: `BLAKE3(public_key)` (ADR 0008).
#[must_use]
pub fn fingerprint_of(public_key: &[u8; 32]) -> Fingerprint {
    Fingerprint(*blake3::hash(public_key).as_bytes())
}

/// Verifies an Ed25519 signature.
#[must_use]
pub fn verify(public_key: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
    UnparsedPublicKey::new(&ED25519, public_key)
        .verify(message, signature)
        .is_ok()
}

/// Fills a fresh 32-byte nonce from the OS CSPRNG.
///
/// # Errors
/// Fails only if the OS random number generator fails.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut out = [0u8; N];
    SystemRandom::new()
        .fill(&mut out)
        .map_err(|_| CryptoError::Rng)?;
    Ok(out)
}

/// A device's long-term identity.
pub struct Identity {
    pkcs8: Vec<u8>,
    key: Ed25519KeyPair,
    public: [u8; 32],
}

impl core::fmt::Debug for Identity {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Identity")
            .field("device_id", &self.device_id())
            .finish_non_exhaustive()
    }
}

impl Identity {
    /// Generates a new random identity.
    ///
    /// # Errors
    /// Fails only if the OS random number generator fails.
    pub fn generate() -> Result<Self, CryptoError> {
        let doc =
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| CryptoError::Rng)?;
        Self::from_pkcs8(doc.as_ref())
    }

    /// Loads an identity from its PKCS#8 v2 encoding (as returned by [`Identity::to_pkcs8`]).
    ///
    /// # Errors
    /// Fails if the bytes are not a valid Ed25519 PKCS#8 document.
    pub fn from_pkcs8(pkcs8: &[u8]) -> Result<Self, CryptoError> {
        let key = Ed25519KeyPair::from_pkcs8(pkcs8).map_err(|_| CryptoError::InvalidKey)?;
        let public: [u8; 32] = key
            .public_key()
            .as_ref()
            .try_into()
            .map_err(|_| CryptoError::InvalidKey)?;
        Ok(Self {
            pkcs8: pkcs8.to_vec(),
            key,
            public,
        })
    }

    /// Secret PKCS#8 encoding, for storage in the OS keystore or a private file.
    #[must_use]
    pub fn to_pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    /// Ed25519 public key.
    #[must_use]
    pub fn public_key(&self) -> [u8; 32] {
        self.public
    }

    /// Public-key fingerprint.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        fingerprint_of(&self.public)
    }

    /// Device ID.
    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        self.fingerprint().device_id()
    }

    /// Signs a message.
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        let mut out = [0u8; 64];
        out.copy_from_slice(self.key.sign(message).as_ref());
        out
    }

    /// Builds the self-signed X.509 certificate used for QUIC/TLS (DER).
    ///
    /// # Errors
    /// Fails if certificate generation fails.
    pub fn certificate_der(&self) -> Result<Vec<u8>, CryptoError> {
        let err = |e: rcgen::Error| CryptoError::Certificate(e.to_string());
        let key = rcgen::KeyPair::try_from(self.pkcs8.as_slice()).map_err(err)?;
        let id = self.device_id().to_string();
        let mut params =
            rcgen::CertificateParams::new(vec![format!("{id}.zenfy.invalid")]).map_err(err)?;
        params.distinguished_name = rcgen::DistinguishedName::new();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, id);
        params.not_before = rcgen::date_time_ymd(2000, 1, 1);
        params.not_after = rcgen::date_time_ymd(9999, 12, 31);
        Ok(params.self_signed(&key).map_err(err)?.der().to_vec())
    }
}

/// DER prefix of an Ed25519 `SubjectPublicKeyInfo` (RFC 8410), followed by the 32-byte key.
const ED25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

/// Extracts the Ed25519 public key from a certificate.
///
/// The search is deliberately simple: it requires exactly one Ed25519 SPKI in
/// the certificate. Security does not rest on this parse: the TLS verifier
/// checks the handshake signature with the key returned here, so a forged key
/// cannot complete a handshake (ADR 0008).
#[must_use]
pub fn certificate_public_key(cert_der: &[u8]) -> Option<[u8; 32]> {
    let mut found = None;
    let n = ED25519_SPKI_PREFIX.len();
    for i in 0..cert_der.len().saturating_sub(n + 31) {
        if cert_der[i..i + n] == ED25519_SPKI_PREFIX {
            if found.is_some() {
                return None;
            }
            found = cert_der[i + n..i + n + 32].try_into().ok();
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_round_trips_through_pkcs8() {
        let a = Identity::generate().expect("gen");
        let b = Identity::from_pkcs8(a.to_pkcs8()).expect("load");
        assert_eq!(a.public_key(), b.public_key());
        assert_eq!(a.device_id(), b.device_id());
    }

    #[test]
    fn signatures_verify() {
        let id = Identity::generate().expect("gen");
        let sig = id.sign(b"hello");
        assert!(verify(&id.public_key(), b"hello", &sig));
        assert!(!verify(&id.public_key(), b"hellO", &sig));
    }

    #[test]
    fn certificate_carries_the_identity_key() {
        let id = Identity::generate().expect("gen");
        let der = id.certificate_der().expect("cert");
        assert_eq!(certificate_public_key(&der), Some(id.public_key()));
    }

    #[test]
    fn device_id_is_fingerprint_prefix() {
        let id = Identity::generate().expect("gen");
        assert_eq!(id.fingerprint().device_id(), id.device_id());
    }

    #[test]
    fn invalid_pkcs8_is_rejected() {
        assert!(Identity::from_pkcs8(&[1, 2, 3]).is_err());
    }

    #[test]
    fn spki_search_rejects_ambiguous_certificates() {
        let mut der = ED25519_SPKI_PREFIX.to_vec();
        der.extend([1u8; 32]);
        assert_eq!(certificate_public_key(&der), Some([1; 32]));
        der.extend(ED25519_SPKI_PREFIX);
        der.extend([2u8; 32]);
        assert_eq!(certificate_public_key(&der), None);
    }
}
