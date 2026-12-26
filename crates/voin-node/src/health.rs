//! Minimal loopback-only HTTP health and Prometheus metrics endpoint.

use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use std::net::SocketAddr;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use thiserror::Error;

#[derive(Default)]
pub struct ValidatorHealth {
    ready: AtomicBool,
    inbound_frames: AtomicU64,
    outbound_frames: AtomicU64,
    peer_auth_failures: AtomicU64,
    active_peers: AtomicU64,
}

impl ValidatorHealth {
    pub fn set_ready(&self, ready: bool) { self.ready.store(ready, Ordering::SeqCst); }
    pub fn is_ready(&self) -> bool { self.ready.load(Ordering::SeqCst) }
    pub fn record_inbound(&self) { self.inbound_frames.fetch_add(1, Ordering::Relaxed); }
    pub fn record_outbound(&self) { self.outbound_frames.fetch_add(1, Ordering::Relaxed); }
    pub fn record_peer_auth_failure(&self) { self.peer_auth_failures.fetch_add(1, Ordering::Relaxed); }
    pub fn peer_connected(&self) { self.active_peers.fetch_add(1, Ordering::Relaxed); }
    pub fn peer_disconnected(&self) {
        let mut current = self.active_peers.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_sub(1);
            match self.active_peers.compare_exchange_weak(
                current, next, Ordering::Relaxed, Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }

    fn metrics(&self) -> String {
        format!(
            "# HELP voin_validator_ready Whether the validator host passed startup checks.\n# TYPE voin_validator_ready gauge\nvoin_validator_ready {}\n# HELP voin_peer_active Current authenticated peer sessions.\n# TYPE voin_peer_active gauge\nvoin_peer_active {}\n# HELP voin_peer_auth_failures_total Peer authentication failures.\n# TYPE voin_peer_auth_failures_total counter\nvoin_peer_auth_failures_total {}\n# HELP voin_p2p_frames_in_total Successfully handled inbound frames.\n# TYPE voin_p2p_frames_in_total counter\nvoin_p2p_frames_in_total {}\n# HELP voin_p2p_frames_out_total Frames written to authenticated peers.\n# TYPE voin_p2p_frames_out_total counter\nvoin_p2p_frames_out_total {}\n",
            u8::from(self.is_ready()),
            self.active_peers.load(Ordering::Relaxed),
            self.peer_auth_failures.load(Ordering::Relaxed),
            self.inbound_frames.load(Ordering::Relaxed),
            self.outbound_frames.load(Ordering::Relaxed),
        )
    }
}

/// Serve only on a loopback address. This endpoint intentionally exposes no
/// configuration, key material, peer addresses, or transaction data.
pub async fn serve_health_endpoint(
    address: SocketAddr,
    health: Arc<ValidatorHealth>,
) -> Result<(), HealthEndpointError> {
    if !address.ip().is_loopback() { return Err(HealthEndpointError::NonLoopbackBind); }
    let listener = TcpListener::bind(address).await?;
    loop {
        let (mut stream, _) = listener.accept().await?;
        let health = Arc::clone(&health);
        tokio::spawn(async move {
            let mut request = [0u8; 1024];
            let size = match stream.read(&mut request).await {
                Ok(size) => size,
                Err(_) => return,
            };
            let first_line = std::str::from_utf8(&request[..size]).ok()
                .and_then(|text| text.lines().next()).unwrap_or("");
            let (status, content_type, body) = match first_line {
                "GET /healthz HTTP/1.1" | "GET /healthz HTTP/1.0" if health.is_ready() =>
                    ("200 OK", "text/plain; charset=utf-8", "ok\n".to_owned()),
                "GET /healthz HTTP/1.1" | "GET /healthz HTTP/1.0" =>
                    ("503 Service Unavailable", "text/plain; charset=utf-8", "not_ready\n".to_owned()),
                "GET /metrics HTTP/1.1" | "GET /metrics HTTP/1.0" =>
                    ("200 OK", "text/plain; version=0.0.4; charset=utf-8", health.metrics()),
                _ => ("404 Not Found", "text/plain; charset=utf-8", "not_found\n".to_owned()),
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(), body,
            );
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        });
    }
}

#[derive(Debug, Error)]
pub enum HealthEndpointError {
    #[error("health endpoint must bind to a loopback address")]
    NonLoopbackBind,
    #[error("health endpoint I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_metrics_are_exported_without_sensitive_configuration() {
        let health = ValidatorHealth::default();
        health.set_ready(true);
        health.peer_connected();
        health.record_inbound();
        let metrics = health.metrics();
        assert!(metrics.contains("voin_validator_ready 1"));
        assert!(metrics.contains("voin_peer_active 1"));
        assert!(metrics.contains("voin_p2p_frames_in_total 1"));
        assert!(!metrics.contains("private_key"));
    }

    #[test]
    fn endpoint_rejects_non_loopback_bind() {
        assert!("127.0.0.1".parse::<std::net::IpAddr>().unwrap().is_loopback());
        assert!(!"0.0.0.0".parse::<std::net::IpAddr>().unwrap().is_loopback());
    }
}
