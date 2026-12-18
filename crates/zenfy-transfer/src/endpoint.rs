//! QUIC endpoint: binds the UDP socket, accepts and opens authenticated connections.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use socket2::{Domain, Protocol, Socket, Type};
use zenfy_crypto::Identity;
use zenfy_proto::Fingerprint;

use crate::TransferError;
use crate::tls::{self, LocalCert, cert_fingerprint};

/// Transport tuning knobs (PROTOCOL.md §4, informative).
#[derive(Debug, Clone)]
pub struct Tuning {
    /// Per-stream receive window in bytes.
    pub stream_window: u32,
    /// Per-connection receive window in bytes.
    pub conn_window: u32,
    /// UDP socket send/receive buffer size requested from the OS.
    pub socket_buffer: usize,
    /// Use BBR instead of CUBIC congestion control.
    pub bbr: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            stream_window: 16 << 20,
            conn_window: 64 << 20,
            socket_buffer: 4 << 20,
            bbr: false,
        }
    }
}

fn transport(tuning: &Tuning) -> quinn::TransportConfig {
    let mut t = quinn::TransportConfig::default();
    t.stream_receive_window(tuning.stream_window.into())
        .receive_window(tuning.conn_window.into())
        .send_window(u64::from(tuning.conn_window))
        .max_concurrent_uni_streams(64u32.into())
        .max_concurrent_bidi_streams(4u32.into())
        .keep_alive_interval(Some(Duration::from_secs(10)))
        .max_idle_timeout(Some(quinn::IdleTimeout::from(quinn::VarInt::from_u32(
            30_000,
        ))));
    if tuning.bbr {
        t.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
    }
    t
}

/// An authenticated connection to a peer.
#[derive(Debug, Clone)]
pub struct PeerConnection {
    /// The underlying QUIC connection.
    pub conn: quinn::Connection,
    /// The peer's certificate fingerprint, proven by the TLS handshake.
    pub fingerprint: Fingerprint,
    /// The peer's address.
    pub addr: SocketAddr,
}

impl PeerConnection {
    fn from_conn(conn: quinn::Connection) -> Result<Self, TransferError> {
        let certs = conn
            .peer_identity()
            .and_then(|id| {
                id.downcast::<Vec<rustls::pki_types::CertificateDer<'static>>>()
                    .ok()
            })
            .ok_or(TransferError::NoPeerCertificate)?;
        let fingerprint = certs
            .first()
            .and_then(cert_fingerprint)
            .ok_or(TransferError::NoPeerCertificate)?;
        let addr = conn.remote_address();
        Ok(Self {
            conn,
            fingerprint,
            addr,
        })
    }
}

/// A QUIC endpoint that both accepts and opens connections.
#[derive(Clone)]
pub struct Endpoint {
    inner: quinn::Endpoint,
    /// A second handle to the QUIC socket, for [`Endpoint::nudge`].
    raw: Arc<std::net::UdpSocket>,
    local: Arc<LocalCert>,
    transport: Arc<quinn::TransportConfig>,
}

impl core::fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Endpoint")
            .field("local_addr", &self.inner.local_addr().ok())
            .finish_non_exhaustive()
    }
}

impl Endpoint {
    /// Binds a UDP socket on `addr` and starts listening.
    ///
    /// For an IPv6 unspecified address the socket is dual-stack where the OS allows.
    ///
    /// # Errors
    /// Fails if the socket cannot be bound or TLS cannot be configured.
    pub fn bind(
        identity: &Identity,
        addr: SocketAddr,
        tuning: &Tuning,
    ) -> Result<Self, TransferError> {
        let local =
            Arc::new(LocalCert::new(identity).map_err(|e| TransferError::Tls(e.to_string()))?);
        let transport = Arc::new(transport(tuning));

        let server_tls =
            tls::server_config(&local).map_err(|e| TransferError::Tls(e.to_string()))?;
        let server_crypto = QuicServerConfig::try_from(server_tls)
            .map_err(|e| TransferError::Tls(e.to_string()))?;
        let mut server = quinn::ServerConfig::with_crypto(Arc::new(server_crypto));
        server.transport_config(transport.clone());

        let socket = Socket::new(Domain::for_address(addr), Type::DGRAM, Some(Protocol::UDP))?;
        if addr.is_ipv6() {
            let _ = socket.set_only_v6(false);
        }
        // Best effort: the OS may cap these (e.g. net.core.rmem_max on Linux).
        let _ = socket.set_recv_buffer_size(tuning.socket_buffer);
        let _ = socket.set_send_buffer_size(tuning.socket_buffer);
        socket.bind(&addr.into())?;
        let std_socket: std::net::UdpSocket = socket.into();
        let raw = Arc::new(std_socket.try_clone()?);

        let runtime = quinn::default_runtime().ok_or(TransferError::NoRuntime)?;
        let inner = quinn::Endpoint::new(
            quinn::EndpointConfig::default(),
            Some(server),
            std_socket,
            runtime,
        )?;
        Ok(Self {
            inner,
            raw,
            local,
            transport,
        })
    }

    /// The bound local address.
    ///
    /// # Errors
    /// Fails if the OS cannot report the address.
    pub fn local_addr(&self) -> Result<SocketAddr, TransferError> {
        Ok(self.inner.local_addr()?)
    }

    /// Sends one tiny non-QUIC datagram to `addr` from the QUIC socket.
    ///
    /// Stateful firewalls (Windows Defender Firewall in particular) drop
    /// unsolicited inbound UDP to an app the user has not allowed, but let in
    /// replies from an address the app recently sent to. Nudging every
    /// discovered peer keeps that door open, so a peer can connect to us
    /// first. Peers drop the datagram: it is too short to parse as QUIC.
    /// Best effort: errors are ignored.
    pub fn nudge(&self, addr: SocketAddr) {
        let to = match (addr, self.raw.local_addr()) {
            (SocketAddr::V4(v4), Ok(SocketAddr::V6(_))) => {
                SocketAddr::new(v4.ip().to_ipv6_mapped().into(), v4.port())
            }
            (SocketAddr::V6(_), Ok(SocketAddr::V4(_))) => return,
            _ => addr,
        };
        let _ = self.raw.send_to(&[0], to);
    }

    /// Connects to a peer, optionally pinning its fingerprint.
    ///
    /// # Errors
    /// Fails if the handshake fails, including a pinned-fingerprint mismatch.
    pub async fn connect(
        &self,
        addr: SocketAddr,
        pin: Option<Fingerprint>,
    ) -> Result<PeerConnection, TransferError> {
        let tls =
            tls::client_config(&self.local, pin).map_err(|e| TransferError::Tls(e.to_string()))?;
        let crypto =
            QuicClientConfig::try_from(tls).map_err(|e| TransferError::Tls(e.to_string()))?;
        let mut cfg = quinn::ClientConfig::new(Arc::new(crypto));
        cfg.transport_config(self.transport.clone());
        let conn = self.inner.connect_with(cfg, addr, "zenfy.invalid")?.await?;
        let peer = PeerConnection::from_conn(conn)?;
        if let Some(p) = pin
            && p != peer.fingerprint
        {
            return Err(TransferError::FingerprintMismatch);
        }
        Ok(peer)
    }

    /// Waits for the next incoming connection attempt. Returns `None` once closed.
    pub async fn accept(&self) -> Option<Incoming> {
        self.inner.accept().await.map(Incoming)
    }

    /// Closes the endpoint and all its connections.
    pub fn close(&self) {
        self.inner.close(0u32.into(), b"bye");
    }

    /// Waits until all connections are cleanly closed.
    pub async fn wait_idle(&self) {
        self.inner.wait_idle().await;
    }
}

/// An incoming connection attempt; call [`Incoming::establish`] to finish the handshake.
#[derive(Debug)]
pub struct Incoming(quinn::Incoming);

impl Incoming {
    /// Remote address of the attempt.
    #[must_use]
    pub fn remote_address(&self) -> SocketAddr {
        self.0.remote_address()
    }

    /// Completes the TLS handshake.
    ///
    /// # Errors
    /// Fails if the handshake fails.
    pub async fn establish(self) -> Result<PeerConnection, TransferError> {
        let conn = self.0.await?;
        PeerConnection::from_conn(conn)
    }

    /// Refuses the attempt (e.g. rate limiting).
    pub fn refuse(self) {
        self.0.refuse();
    }
}
