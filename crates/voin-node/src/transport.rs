//! Mutual-TLS transport for validator peer connections.
//!
//! This module authenticates transport certificates against an operator-managed
//! CA. The application layer MUST still bind the certificate identity to an
//! active VOIN validator ID and verify the signed VOIN handshake transcript.
//! TLS exporter bytes are exposed for that channel-binding step.

use std::{
    fs::File,
    io::{self, BufReader},
    net::SocketAddr,
    path::Path,
    sync::Arc,
    pin::Pin,
    task::{Context, Poll},
};

use thiserror::Error;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::{
    rustls::{
        self,
        pki_types::{CertificateDer, PrivateKeyDer, ServerName},
        RootCertStore,
    },
    TlsAcceptor, TlsConnector,
};

use crate::p2p::MAX_P2P_FRAME_BYTES;

const TLS_EXPORTER_LABEL: &[u8] = b"EXPORTER-VOIN-P2P-v1";

pub struct MutualTlsServer {
    listener: TcpListener,
    acceptor: TlsAcceptor,
}

pub enum TlsPeerStream {
    Inbound(tokio_rustls::server::TlsStream<TcpStream>),
    Outbound(tokio_rustls::client::TlsStream<TcpStream>),
}

impl MutualTlsServer {
    pub async fn bind(
        address: SocketAddr,
        certificate_chain: impl AsRef<Path>,
        private_key: impl AsRef<Path>,
        client_ca: impl AsRef<Path>,
    ) -> Result<Self, TlsTransportError> {
        let certificates = load_certificates(certificate_chain)?;
        let key = load_private_key(private_key)?;
        let roots = load_roots(client_ca)?;
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
            Arc::new(roots), provider.clone(),
        )
            .build()
            .map_err(|error| TlsTransportError::TlsConfig(error.to_string()))?;
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(TlsTransportError::Tls)?
            .with_client_cert_verifier(verifier)
            .with_single_cert(certificates, key)
            .map_err(TlsTransportError::Tls)?;
        let listener = TcpListener::bind(address).await.map_err(TlsTransportError::Io)?;
        Ok(Self { listener, acceptor: TlsAcceptor::from(Arc::new(config)) })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, TlsTransportError> {
        self.listener.local_addr().map_err(TlsTransportError::Io)
    }

    pub async fn accept(&self) -> Result<TlsPeerStream, TlsTransportError> {
        let (socket, _) = self.listener.accept().await.map_err(TlsTransportError::Io)?;
        let stream = self.acceptor.accept(socket).await.map_err(TlsTransportError::Io)?;
        Ok(TlsPeerStream::Inbound(stream))
    }
}

pub async fn connect_mutual_tls(
    address: SocketAddr,
    server_name: &str,
    certificate_chain: impl AsRef<Path>,
    private_key: impl AsRef<Path>,
    server_ca: impl AsRef<Path>,
) -> Result<TlsPeerStream, TlsTransportError> {
    let certificates = load_certificates(certificate_chain)?;
    let key = load_private_key(private_key)?;
    let roots = load_roots(server_ca)?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(TlsTransportError::Tls)?
        .with_root_certificates(roots)
        .with_client_auth_cert(certificates, key)
        .map_err(TlsTransportError::Tls)?;
    let connector = TlsConnector::from(Arc::new(config));
    let socket = TcpStream::connect(address).await.map_err(TlsTransportError::Io)?;
    let name = ServerName::try_from(server_name.to_owned())
        .map_err(|_| TlsTransportError::InvalidServerName)?;
    let stream = connector.connect(name, socket).await.map_err(TlsTransportError::Io)?;
    Ok(TlsPeerStream::Outbound(stream))
}

impl AsyncRead for TlsPeerStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Inbound(stream) => Pin::new(stream).poll_read(cx, buffer),
            Self::Outbound(stream) => Pin::new(stream).poll_read(cx, buffer),
        }
    }
}

impl AsyncWrite for TlsPeerStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Inbound(stream) => Pin::new(stream).poll_write(cx, bytes),
            Self::Outbound(stream) => Pin::new(stream).poll_write(cx, bytes),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Inbound(stream) => Pin::new(stream).poll_flush(cx),
            Self::Outbound(stream) => Pin::new(stream).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Inbound(stream) => Pin::new(stream).poll_shutdown(cx),
            Self::Outbound(stream) => Pin::new(stream).poll_shutdown(cx),
        }
    }
}

impl TlsPeerStream {
    /// SHA-256 fingerprint of the authenticated remote TLS leaf certificate.
    /// The caller must map this fingerprint to an active validator-set entry.
    pub fn peer_certificate_der(&self) -> Result<&[u8], TlsTransportError> {
        let certificates = match self {
            Self::Inbound(stream) => stream.get_ref().1.peer_certificates(),
            Self::Outbound(stream) => stream.get_ref().1.peer_certificates(),
        };
        certificates.and_then(|items| items.first().map(|cert| cert.as_ref()))
            .ok_or(TlsTransportError::MissingPeerCertificate)
    }

    /// Exporter-derived channel binding. Feed this into the VOIN signed peer
    /// handshake; never replace it with a caller-generated random constant.
    pub fn channel_binding(&self) -> Result<[u8; 32], TlsTransportError> {
        let mut output = [0u8; 32];
        match self {
            Self::Inbound(stream) => {
                stream.get_ref().1
                    .export_keying_material(&mut output, TLS_EXPORTER_LABEL, None)
                    .map_err(TlsTransportError::Tls)?;
            }
            Self::Outbound(stream) => {
                stream.get_ref().1
                    .export_keying_material(&mut output, TLS_EXPORTER_LABEL, None)
                    .map_err(TlsTransportError::Tls)?;
            }
        }
        Ok(output)
    }

    /// Read one bounded, big-endian length-prefixed application frame.
    pub async fn read_frame(&mut self) -> Result<Vec<u8>, TlsTransportError> {
        match self {
            Self::Inbound(stream) => read_frame_from(stream).await,
            Self::Outbound(stream) => read_frame_from(stream).await,
        }
    }

    /// Write one bounded, big-endian length-prefixed application frame.
    pub async fn write_frame(&mut self, frame: &[u8]) -> Result<(), TlsTransportError> {
        if frame.is_empty() || frame.len() > MAX_P2P_FRAME_BYTES {
            return Err(TlsTransportError::FrameSize);
        }
        match self {
            Self::Inbound(stream) => write_frame_to(stream, frame).await,
            Self::Outbound(stream) => write_frame_to(stream, frame).await,
        }
    }
}

async fn read_frame_from<S: AsyncRead + Unpin>(stream: &mut S) -> Result<Vec<u8>, TlsTransportError> {
    let mut prefix = [0u8; 4];
    stream.read_exact(&mut prefix).await.map_err(TlsTransportError::Io)?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_P2P_FRAME_BYTES {
        return Err(TlsTransportError::FrameSize);
    }
    let mut frame = vec![0u8; length];
    stream.read_exact(&mut frame).await.map_err(TlsTransportError::Io)?;
    Ok(frame)
}

async fn write_frame_to<S: AsyncWrite + Unpin>(
    stream: &mut S,
    frame: &[u8],
) -> Result<(), TlsTransportError> {
    let length = u32::try_from(frame.len()).map_err(|_| TlsTransportError::FrameSize)?;
    stream.write_all(&length.to_be_bytes()).await.map_err(TlsTransportError::Io)?;
    stream.write_all(frame).await.map_err(TlsTransportError::Io)?;
    stream.flush().await.map_err(TlsTransportError::Io)
}

fn load_certificates(path: impl AsRef<Path>) -> Result<Vec<CertificateDer<'static>>, TlsTransportError> {
    let file = File::open(path).map_err(TlsTransportError::Io)?;
    rustls_pemfile::certs(&mut BufReader::new(file))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| TlsTransportError::Pem(error.to_string()))
}

fn load_private_key(path: impl AsRef<Path>) -> Result<PrivateKeyDer<'static>, TlsTransportError> {
    let file = File::open(path).map_err(TlsTransportError::Io)?;
    rustls_pemfile::private_key(&mut BufReader::new(file))
        .map_err(|error| TlsTransportError::Pem(error.to_string()))?
        .ok_or(TlsTransportError::MissingPrivateKey)
}

fn load_roots(path: impl AsRef<Path>) -> Result<RootCertStore, TlsTransportError> {
    let certificates = load_certificates(path)?;
    let mut roots = RootCertStore::empty();
    for certificate in certificates {
        roots.add(certificate).map_err(TlsTransportError::Tls)?;
    }
    if roots.is_empty() {
        return Err(TlsTransportError::EmptyTrustStore);
    }
    Ok(roots)
}

#[derive(Debug, Error)]
pub enum TlsTransportError {
    #[error("TLS transport I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("TLS configuration or handshake error: {0}")]
    Tls(#[from] rustls::Error),
    #[error("PEM certificate/key parsing failed: {0}")]
    Pem(String),
    #[error("TLS verifier configuration failed: {0}")]
    TlsConfig(String),
    #[error("certificate file contains no certificates")]
    EmptyTrustStore,
    #[error("private key file contains no supported private key")]
    MissingPrivateKey,
    #[error("mutual TLS session has no authenticated peer certificate")]
    MissingPeerCertificate,
    #[error("TLS server name is invalid")]
    InvalidServerName,
    #[error("transport frame is empty or exceeds the configured limit")]
    FrameSize,
}
