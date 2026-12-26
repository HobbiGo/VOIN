//! Persistent validator host daemon with mutually authenticated TLS peer mesh.
//!
//! This daemon authenticates transport peers against the configured validator
//! certificate pins and keeps durable node stores open for the process lifetime.
//! It intentionally does not sign or accept BFT votes yet: production consensus
//! signing bytes and audited validator key providers remain protocol release gates.

use std::{path::Path, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::time::sleep;
use voin_core::{ChainConfig, ExecutionConfig};
use crate::{
    consensus_evidence::ConsensusEvidenceStore,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
    transport::{connect_mutual_tls, MutualTlsServer, TlsPeerStream, TlsTransportError},
    validator_config::{ValidatorConfigError, ValidatorRuntimeConfig},
};

const PEER_HELLO_PROTOCOL_VERSION: u16 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PeerHello {
    protocol_version: u16,
    chain_id: u64,
    validator_id: String,
    channel_binding: [u8; 32],
}

pub struct ValidatorDaemon;

impl ValidatorDaemon {
    pub async fn run(config: ValidatorRuntimeConfig) -> Result<(), ValidatorDaemonError> {
        config.validate()?;
        std::fs::create_dir_all(&config.data_dir)?;

        // Keep exclusive safety/evidence/ledger handles alive for the daemon's
        // lifetime. A second process using the same data_dir will fail closed.
        let safety = PersistentSafetyStore::open(
            config.resolve_path(Path::new("consensus-safety.json")),
            config.chain_id,
            config.validator_id.clone(),
            config.validator_set_hash.clone(),
        )?;
        let evidence = ConsensusEvidenceStore::open(
            config.resolve_path(Path::new("consensus-evidence.json")),
            config.chain_id,
        )?;
        let execution = ExecutionConfig::new(
            ChainConfig::new(config.chain_id),
            config.fee_per_transaction,
            config.max_supply,
        );
        let ledger = NodeLedger::open(
            config.resolve_path(Path::new("blocks.jsonl")),
            execution,
            config.allocation_pairs(),
            config.genesis_hash.clone(),
            config.genesis_timestamp_ms,
        )?;
        if ledger.height().checked_add(1) != Some(safety.height()) {
            return Err(ValidatorDaemonError::StoreHeightMismatch);
        }
        let _durable_stores = (safety, evidence, ledger);

        let server = Arc::new(MutualTlsServer::bind(
            config.listen_addr,
            &config.tls.certificate_chain,
            &config.tls.private_key,
            &config.tls.trusted_peer_ca,
        ).await?);
        let local_addr = server.local_addr()?;
        let config = Arc::new(config);

        println!(
            "validator_daemon_started validator_id={} chain_id={} listen={} consensus=DISABLED",
            config.validator_id, config.chain_id, local_addr,
        );

        // Each unordered pair has exactly one dialer: the lexicographically
        // lower validator ID connects to the higher ID.
        for peer in config.peers.iter().filter(|peer| config.validator_id < peer.validator_id) {
            let config = Arc::clone(&config);
            let peer = peer.clone();
            tokio::spawn(async move {
                loop {
                    match connect_mutual_tls(
                        peer.address,
                        &peer.server_name,
                        &config.tls.certificate_chain,
                        &config.tls.private_key,
                        &config.tls.trusted_peer_ca,
                    ).await {
                        Ok(mut stream) => {
                            match authenticate_peer(&config, &peer.validator_id, &mut stream).await {
                                Ok(()) => {
                                    println!("peer_authenticated local={} remote={} direction=outbound",
                                        config.validator_id, peer.validator_id);
                                    if let Err(error) = hold_connection(&mut stream).await {
                                        eprintln!("peer_disconnected remote={} error={error}", peer.validator_id);
                                    }
                                }
                                Err(error) => eprintln!("peer_authentication_failed remote={} error={error}", peer.validator_id),
                            }
                        }
                        Err(error) => eprintln!("peer_connect_retry remote={} error={error}", peer.validator_id),
                    }
                    sleep(Duration::from_secs(2)).await;
                }
            });
        }

        loop {
            let mut stream = server.accept().await?;
            let config = Arc::clone(&config);
            tokio::spawn(async move {
                let peer_id = match stream.peer_certificate_der()
                    .and_then(|der| config.validator_id_for_tls_certificate(der).map_err(|e| TlsTransportError::TlsConfig(e.to_string()))) {
                    Ok(id) => id,
                    Err(error) => {
                        eprintln!("peer_certificate_rejected error={error}");
                        return;
                    }
                };
                match authenticate_peer(&config, &peer_id, &mut stream).await {
                    Ok(()) => {
                        println!("peer_authenticated local={} remote={} direction=inbound",
                            config.validator_id, peer_id);
                        if let Err(error) = hold_connection(&mut stream).await {
                            eprintln!("peer_disconnected remote={} error={error}", peer_id);
                        }
                    }
                    Err(error) => eprintln!("peer_authentication_failed remote={} error={error}", peer_id),
                }
            });
        }
    }
}

async fn authenticate_peer(
    config: &ValidatorRuntimeConfig,
    expected_peer_id: &str,
    stream: &mut TlsPeerStream,
) -> Result<(), ValidatorDaemonError> {
    let peer_der = stream.peer_certificate_der()?;
    let mapped_peer_id = config.validator_id_for_tls_certificate(peer_der)?;
    if mapped_peer_id != expected_peer_id {
        return Err(ValidatorDaemonError::PeerCertificateIdentityMismatch);
    }
    let binding = stream.channel_binding()?;
    let local_hello = PeerHello {
        protocol_version: PEER_HELLO_PROTOCOL_VERSION,
        chain_id: config.chain_id,
        validator_id: config.validator_id.clone(),
        channel_binding: binding,
    };
    let encoded = serde_json::to_vec(&local_hello)?;
    stream.write_frame(&encoded).await?;
    let response = stream.read_frame().await?;
    let remote_hello: PeerHello = serde_json::from_slice(&response)?;
    if remote_hello.protocol_version != PEER_HELLO_PROTOCOL_VERSION
        || remote_hello.chain_id != config.chain_id
        || remote_hello.validator_id != expected_peer_id
        || remote_hello.channel_binding != binding
    {
        return Err(ValidatorDaemonError::PeerHelloMismatch);
    }
    Ok(())
}

async fn hold_connection(stream: &mut TlsPeerStream) -> Result<(), ValidatorDaemonError> {
    // Consensus frames are deliberately not consumed until production
    // signature verification and canonical wire encoding are enabled.
    loop {
        let _unexpected_application_frame = stream.read_frame().await?;
        return Err(ValidatorDaemonError::ConsensusProtocolNotEnabled);
    }
}

#[derive(Debug, Error)]
pub enum ValidatorDaemonError {
    #[error(transparent)]
    Config(#[from] ValidatorConfigError),
    #[error(transparent)]
    Tls(#[from] TlsTransportError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Safety(#[from] crate::consensus_safety::SafetyStoreError),
    #[error(transparent)]
    Evidence(#[from] crate::consensus_evidence::EvidenceStoreError),
    #[error(transparent)]
    Ledger(#[from] crate::ledger::NodeLedgerError),
    #[error("ledger and persistent safety heights do not agree")]
    StoreHeightMismatch,
    #[error("TLS certificate fingerprint is mapped to a different validator ID")]
    PeerCertificateIdentityMismatch,
    #[error("peer hello does not match TLS identity, chain, protocol, or exporter binding")]
    PeerHelloMismatch,
    #[error("consensus protocol frames are disabled until audited signing and canonical encoding are integrated")]
    ConsensusProtocolNotEnabled,
}
