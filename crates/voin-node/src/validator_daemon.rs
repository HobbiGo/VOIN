//! Persistent validator host daemon with mutually authenticated TLS peer mesh.
//!
//! This daemon authenticates transport peers against the configured validator
//! certificate pins and keeps durable node stores open for the process lifetime.
//! It intentionally does not sign or accept BFT votes yet: production consensus
//! signing bytes and audited validator key providers remain protocol release gates.

use std::{collections::BTreeSet, path::Path, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::{io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt}, sync::{broadcast, mpsc, Mutex, Notify}, time::sleep};
use voin_core::{ChainConfig, ExecutionConfig};
use voin_consensus::ProposalBlockVerifier;
use crate::{
    consensus_driver::{CommitPayloadResolver, ConsensusDriverError, PersistentConsensusDriver},
    p2p::{encode_frame, AuthenticatedPeerSession, ConsensusWireFrame, P2pError, P2P_PROTOCOL_VERSION, MAX_P2P_FRAME_BYTES},
    validator_keys::ValidatorKeyProvider,
    consensus_evidence::ConsensusEvidenceStore,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
    transport::{connect_mutual_tls, MutualTlsServer, TlsPeerStream, TlsTransportError},
    validator_config::{ValidatorConfigError, ValidatorRuntimeConfig},
    peer_supervision::PeerReconnectBackoff,
    peer_replay::{PersistentPeerReplayStore, InboundDisposition, PeerReplayError},
    health::{serve_health_endpoint, ValidatorHealth, HealthEndpointError},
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

#[derive(Clone)]
struct ConsensusBroadcast {
    message: crate::p2p::ConsensusWireMessage,
    exclude_peer_id: Option<String>,
}

pub struct ValidatorDaemon;

impl ValidatorDaemon {
    pub async fn run_with_consensus<K, B, C>(
        config: ValidatorRuntimeConfig,
        driver: Arc<Mutex<PersistentConsensusDriver<K, B, C>>>,
    ) -> Result<(), ValidatorDaemonError>
    where
        K: ValidatorKeyProvider + 'static,
        B: ProposalBlockVerifier + Send + Sync + 'static,
        C: CommitPayloadResolver + 'static,
    {
        Self::run_with_consensus_starting(config, driver, None).await
    }

    /// Feature-gated deterministic development scheduler. The resolver passed here
    /// must be a clone of the resolver already installed in the driver.
    #[cfg(feature = "dev-consensus-harness")]
    pub async fn run_with_consensus_scheduled<K, B>(
        config: ValidatorRuntimeConfig,
        driver: Arc<Mutex<PersistentConsensusDriver<K, B, crate::dev_consensus_harness::DevCommitPayloadResolver>>>,
        fixture: crate::dev_consensus_harness::DevConsensusFixture,
        resolver: crate::dev_consensus_harness::DevCommitPayloadResolver,
    ) -> Result<(), ValidatorDaemonError>
    where
        K: ValidatorKeyProvider + 'static,
        B: ProposalBlockVerifier + Send + Sync + 'static,
    {
        let initial_proposal = {
            let guard = driver.lock().await;
            let engine = guard.runtime().engine();
            let context = crate::dev_consensus_harness::DevSchedulerContext {
                chain_id: engine.chain_id(),
                height: engine.height(),
                round: engine.round(),
                validator_set_hash: engine.validator_set_hash(),
                parent_hash: guard.parent_hash(),
                local_validator_id: guard.local_validator_id(),
            };
            crate::dev_consensus_harness::schedule_initial_proposal(
                &fixture, guard.validator_set(), context, &resolver,
            )
            .map_err(|error| ValidatorDaemonError::ConsensusScheduler(error))?
            .map(|proposal| (proposal.block_hash, proposal.block_data))
        };
        Self::run_with_consensus_starting(config, driver, initial_proposal).await
    }

    /// Development-only entry point: the selected proposer waits for an authenticated
    /// remote voting-power quorum before starting the deterministic proposal.
    pub async fn run_with_consensus_starting<K, B, C>(
        config: ValidatorRuntimeConfig,
        driver: Arc<Mutex<PersistentConsensusDriver<K, B, C>>>,
        initial_proposal: Option<(String, Vec<u8>)>,
    ) -> Result<(), ValidatorDaemonError>
    where
        K: ValidatorKeyProvider + 'static,
        B: ProposalBlockVerifier + Send + Sync + 'static,
        C: CommitPayloadResolver + 'static,
    {
        config.validate()?;
        {
            let guard = driver.lock().await;
            if guard.local_validator_id() != config.validator_id
                || guard.runtime().engine().chain_id() != config.chain_id
            {
                return Err(ValidatorDaemonError::ConsensusContextMismatch);
            }
        }
        let server = Arc::new(MutualTlsServer::bind(
            config.listen_addr, &config.tls.certificate_chain,
            &config.tls.private_key, &config.tls.trusted_peer_ca,
        ).await?);
        let local_addr = server.local_addr()?;
        let config = Arc::new(config);
        let (broadcast_tx, _) = broadcast::channel::<ConsensusBroadcast>(1024);
        // A proposal must not be emitted until every configured validator has
        // completed mutual-TLS + authenticated PeerHello with this process.
        let peer_ready_ids = Arc::new(Mutex::new(BTreeSet::<String>::new()));
        let peer_ready_notify = Arc::new(Notify::new());
        let total_power: u128 = config.validators.iter().map(|validator| validator.voting_power as u128).sum();
        let local_power = config.validators.iter()
            .find(|validator| validator.id == config.validator_id)
            .map(|validator| validator.voting_power as u128)
            .ok_or(ValidatorDaemonError::ConsensusContextMismatch)?;
        // Match ValidatorSet::has_quorum: the proposer plus authenticated peers
        // must represent at least ceil(2/3) of configured voting power.
        let required_remote_power = (total_power - total_power / 3).saturating_sub(local_power);
        let peer_power = config.peers.iter().map(|peer| {
            let power = config.validators.iter()
                .find(|validator| validator.id == peer.validator_id)
                .map(|validator| validator.voting_power as u128)
                .unwrap_or(0);
            (peer.validator_id.clone(), power)
        }).collect::<std::collections::BTreeMap<_, _>>();
        if let Some((block_hash, block_data)) = initial_proposal {
            let proposal_driver = Arc::clone(&driver);
            let proposal_tx = broadcast_tx.clone();
            let ready_ids = Arc::clone(&peer_ready_ids);
            let ready_notify = Arc::clone(&peer_ready_notify);
            let required_power = required_remote_power;
            let peer_power = peer_power.clone();
            tokio::spawn(async move {
                loop {
                    let notified = ready_notify.notified();
                    let authenticated_power = {
                        let connected = ready_ids.lock().await;
                        connected.iter()
                            .filter_map(|peer_id| peer_power.get(peer_id))
                            .copied()
                            .sum::<u128>()
                    };
                    if authenticated_power >= required_power { break; }
                    notified.await;
                }
                let messages = {
                    let mut guard = proposal_driver.lock().await;
                    guard.propose_block(block_hash, block_data)
                };
                match messages {
                    Ok(messages) => {
                        for message in messages {
                            let _ = proposal_tx.send(ConsensusBroadcast {
                                message,
                                exclude_peer_id: None,
                            });
                        }
                        println!("devnet_initial_proposal_submitted");
                    }
                    Err(error) => eprintln!("devnet_initial_proposal_failed error={error}"),
                }
            });
        }
        let health = Arc::new(ValidatorHealth::default());
        health.set_ready(true);
        if let Some(address) = config.health_listen_addr {
            let health_server = Arc::clone(&health);
            tokio::spawn(async move {
                if let Err(error) = serve_health_endpoint(address, health_server.clone()).await {
                    health_server.set_ready(false);
                    eprintln!("validator_health_endpoint_failed error={error}");
                }
            });
        }
        println!("voin_consensus_daemon_started validator_id={} chain_id={} listen={} consensus=ENABLED_DEVNET_ONLY",
            config.validator_id, config.chain_id, local_addr);

        for peer in config.peers.iter().filter(|peer| config.validator_id < peer.validator_id) {
            let config = Arc::clone(&config);
            let peer = peer.clone();
            let driver = Arc::clone(&driver);
            let tx = broadcast_tx.clone();
            let health = Arc::clone(&health);
            let ready_ids = Arc::clone(&peer_ready_ids);
            let ready_notify = Arc::clone(&peer_ready_notify);
            tokio::spawn(async move {
                let mut reconnect_backoff = PeerReconnectBackoff::default();
                loop {
                    match connect_mutual_tls(
                        peer.address, &peer.server_name,
                        &config.tls.certificate_chain, &config.tls.private_key,
                        &config.tls.trusted_peer_ca,
                    ).await {
                        Ok(mut stream) => {
                            match authenticate_peer(&config, &peer.validator_id, &mut stream).await {
                                Ok(()) => {
                                    reconnect_backoff.reset();
                                    ready_ids.lock().await.insert(peer.validator_id.clone());
                                    ready_notify.notify_one();
                                    let rx = tx.subscribe();
                                    health.peer_connected();
                                    if let Err(error) = serve_consensus_peer(
                                        stream, &peer.validator_id, &config, driver.clone(), tx.clone(), rx, health.clone(),
                                    ).await {
                                        eprintln!("consensus_peer_disconnected remote={} error={error}", peer.validator_id);
                                    }
                                    ready_ids.lock().await.remove(&peer.validator_id);
                                    ready_notify.notify_one();
                                    health.peer_disconnected();
                                }
                                Err(error) => {
                                    health.record_peer_auth_failure();
                                    eprintln!("consensus_peer_authentication_failed remote={} error={error}", peer.validator_id);
                                },
                            }
                        }
                        Err(error) => eprintln!("consensus_peer_connect_retry remote={} error={error}", peer.validator_id),
                    }
                    sleep(reconnect_backoff.next_delay()).await;
                }
            });
        }

        loop {
            let mut stream = server.accept().await?;
            let config = Arc::clone(&config);
            let driver = Arc::clone(&driver);
            let tx = broadcast_tx.clone();
            let health = Arc::clone(&health);
            let ready_ids = Arc::clone(&peer_ready_ids);
            let ready_notify = Arc::clone(&peer_ready_notify);
            tokio::spawn(async move {
                let peer_id = match stream.peer_certificate_der()
                    .and_then(|der| config.validator_id_for_tls_certificate(der)
                        .map_err(|error| TlsTransportError::TlsConfig(error.to_string()))) {
                    Ok(id) => id,
                    Err(error) => {
                        eprintln!("consensus_peer_certificate_rejected error={error}");
                        return;
                    }
                };
                match authenticate_peer(&config, &peer_id, &mut stream).await {
                    Ok(()) => {
                        ready_ids.lock().await.insert(peer_id.clone());
                        ready_notify.notify_one();
                        let rx = tx.subscribe();
                        health.peer_connected();
                        if let Err(error) = serve_consensus_peer(
                            stream, &peer_id, &config, driver, tx, rx, health.clone(),
                        ).await {
                            eprintln!("consensus_peer_disconnected remote={} error={error}", peer_id);
                        }
                        ready_ids.lock().await.remove(&peer_id);
                        ready_notify.notify_one();
                        health.peer_disconnected();
                    }
                    Err(error) => {
                        health.record_peer_auth_failure();
                        eprintln!("consensus_peer_authentication_failed remote={} error={error}", peer_id);
                    },
                }
            });
        }
    }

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
        let health = Arc::new(ValidatorHealth::default());
        health.set_ready(true);
        if let Some(address) = config.health_listen_addr {
            let health_server = Arc::clone(&health);
            tokio::spawn(async move {
                if let Err(error) = serve_health_endpoint(address, health_server.clone()).await {
                    health_server.set_ready(false);
                    eprintln!("validator_health_endpoint_failed error={error}");
                }
            });
        }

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

async fn serve_consensus_peer<K, B, C>(
    stream: TlsPeerStream,
    peer_id: &str,
    config: &ValidatorRuntimeConfig,
    driver: Arc<Mutex<PersistentConsensusDriver<K, B, C>>>,
    broadcast_tx: broadcast::Sender<ConsensusBroadcast>,
    mut broadcast_rx: broadcast::Receiver<ConsensusBroadcast>,
    health: Arc<ValidatorHealth>,
) -> Result<(), ValidatorDaemonError>
where
    K: ValidatorKeyProvider + 'static,
    B: ProposalBlockVerifier + Send + Sync + 'static,
    C: CommitPayloadResolver + 'static,
{
    let peer_hash = hex::encode(Sha256::digest(peer_id.as_bytes()));
    let replay_path = config.resolve_path(Path::new(&format!("peer-replay-{peer_hash}.json")));
    let mut replay = PersistentPeerReplayStore::open(replay_path)?;
    let mut session = AuthenticatedPeerSession::from_authenticated_transport_with_sequence(
        config.chain_id, peer_id.to_owned(), replay.last_inbound(peer_id),
    )?;
    let (mut reader, mut writer) = tokio::io::split(stream);
    // Keep the framed reader in its own task. read_exact is not cancellation-safe:
    // polling it directly inside select! can consume part of a frame prefix and
    // then lose that partial progress when an outbound event wins the selection.
    // A dedicated reader preserves byte-stream framing across all interleavings.
    let (incoming_tx, mut incoming_rx) = mpsc::channel::<Result<Vec<u8>, String>>(128);
    tokio::spawn(async move {
        loop {
            let incoming = read_bounded_frame(&mut reader).await.map_err(|error| error.to_string());
            let failed = incoming.is_err();
            if incoming_tx.send(incoming).await.is_err() || failed {
                break;
            }
        }
    });
    let mut last_reported_commit_height = 0u64;
    loop {
        tokio::select! {
            incoming = incoming_rx.recv() => {
                let bytes = incoming
                    .ok_or(ValidatorDaemonError::PeerReaderClosed)?
                    .map_err(ValidatorDaemonError::PeerRead)?;
                let frame: ConsensusWireFrame = serde_json::from_slice(&bytes)
                    .map_err(|_| ValidatorDaemonError::InvalidPeerFrame)?;
                if frame.sequence == replay.last_inbound(peer_id) {
                    match replay.record_inbound(peer_id, frame.sequence, &bytes)? {
                        InboundDisposition::ExactRetry => continue,
                        InboundDisposition::Accepted => unreachable!("sequence cannot be both current and next"),
                    }
                }
                let (outgoing, committed) = {
                    let mut guard = driver.lock().await;
                    let outgoing = guard.receive_authenticated_frame(&mut session, &bytes)?;
                    let ledger = guard.runtime().ledger();
                    let status = (ledger.height() > last_reported_commit_height).then(|| (
                        ledger.height(),
                        ledger.last_hash().to_owned(),
                        ledger.state().state_root(),
                    ));
                    (outgoing, status)
                };
                replay.record_inbound(peer_id, frame.sequence, &bytes)?;
                health.record_inbound();
                if let Some((height, block_hash, state_root)) = committed {
                    last_reported_commit_height = height;
                    println!("consensus_commit validator_id={} height={} block_hash={} state_root={}",
                        config.validator_id, height, block_hash, state_root);
                }
                for message in outgoing {
                    let _ = broadcast_tx.send(ConsensusBroadcast {
                        message,
                        exclude_peer_id: Some(peer_id.to_owned()),
                    });
                }
            }
            event = broadcast_rx.recv() => {
                match event {
                    Ok(event) => {
                        if event.exclude_peer_id.as_deref() == Some(peer_id) {
                            continue;
                        }
                        let outbound_sequence = replay.reserve_outbound(peer_id)?;
                        let frame = ConsensusWireFrame {
                            protocol_version: P2P_PROTOCOL_VERSION,
                            chain_id: config.chain_id,
                            sender_id: config.validator_id.clone(),
                            sequence: outbound_sequence,
                            message: event.message,
                        };
                        write_bounded_frame(&mut writer, &encode_frame(&frame)?).await?;
                        health.record_outbound();
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return Ok(()),
                }
            }
        }
    }
}

async fn read_bounded_frame<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Vec<u8>, ValidatorDaemonError> {
    let mut prefix = [0u8; 4];
    reader.read_exact(&mut prefix).await?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_P2P_FRAME_BYTES {
        return Err(ValidatorDaemonError::InvalidConsensusFrameLength);
    }
    let mut bytes = vec![0u8; length];
    reader.read_exact(&mut bytes).await?;
    Ok(bytes)
}

async fn write_bounded_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    bytes: &[u8],
) -> Result<(), ValidatorDaemonError> {
    if bytes.is_empty() || bytes.len() > MAX_P2P_FRAME_BYTES {
        return Err(ValidatorDaemonError::InvalidConsensusFrameLength);
    }
    writer.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    writer.write_all(bytes).await?;
    writer.flush().await?;
    Ok(())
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
    let _unexpected_application_frame = stream.read_frame().await?;
    Err(ValidatorDaemonError::ConsensusProtocolNotEnabled)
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
    #[error(transparent)]
    ConsensusDriver(#[from] ConsensusDriverError),
    #[error(transparent)]
    P2p(#[from] P2pError),
    #[error("validator consensus driver context does not match host configuration")]
    ConsensusContextMismatch,
    #[cfg(feature = "dev-consensus-harness")]
    #[error("development consensus scheduler failed: {0}")]
    ConsensusScheduler(String),
    #[error("outbound peer sequence overflow")]
    OutboundSequenceOverflow,
    #[error("inbound peer frame could not be decoded")]
    InvalidPeerFrame,
    #[error(transparent)]
    PeerReplay(#[from] PeerReplayError),
    #[error(transparent)]
    HealthEndpoint(#[from] HealthEndpointError),
    #[error("consensus peer reader task closed unexpectedly")]
    PeerReaderClosed,
    #[error("consensus peer reader failed: {0}")]
    PeerRead(String),
    #[error("consensus frame length is empty or exceeds the protocol limit")]
    InvalidConsensusFrameLength,
}
