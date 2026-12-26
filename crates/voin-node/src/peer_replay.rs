//! Durable per-peer inbound/outbound frame sequence checkpoints.
//!
//! Outbound sequence numbers are reserved and fsynced before a frame is sent.
//! Inbound checkpoints are committed after successful consensus-message handling.
//! A crash between handling and checkpointing may cause a retransmission; message
//! handlers must therefore remain idempotent for already accepted consensus data.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

const VERSION: u16 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PeerSequence {
    inbound: u64,
    inbound_digest: Option<String>,
    outbound: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    version: u16,
    peers: BTreeMap<String, PeerSequence>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: Payload,
    checksum: String,
}

pub struct PersistentPeerReplayStore {
    path: PathBuf,
    _lock: File,
    payload: Payload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboundDisposition {
    Accepted,
    ExactRetry,
}

impl PersistentPeerReplayStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PeerReplayError> {
        let path = path.as_ref().to_path_buf();
        let parent = parent_dir(&path);
        fs::create_dir_all(parent)?;
        let lock_path = path.with_extension("peer-replay.lock");
        let lock = OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).open(lock_path)?;
        lock.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                PeerReplayError::AlreadyOpen
            } else { PeerReplayError::Io(error) }
        })?;
        let payload = read_payload(&path)?.unwrap_or(Payload { version: VERSION, peers: BTreeMap::new() });
        validate(&payload)?;
        Ok(Self { path, _lock: lock, payload })
    }

    pub fn last_inbound(&self, peer: &str) -> u64 {
        self.payload.peers.get(peer).map_or(0, |value| value.inbound)
    }

    /// Persist a strictly increasing inbound sequence after the message has been handled.\n    /// Gaps are allowed because an outbound sequence may have been durably reserved\n    /// before a connection failed; replayed or conflicting old sequences are not.
    /// Exact retransmission is identified by both sequence and frame digest.
    pub fn record_inbound(
        &mut self,
        peer: &str,
        sequence: u64,
        frame_bytes: &[u8],
    ) -> Result<InboundDisposition, PeerReplayError> {
        if peer.trim().is_empty() || sequence == 0 || frame_bytes.is_empty() {
            return Err(PeerReplayError::InvalidInput);
        }
        let digest = hex::encode(Sha256::digest(frame_bytes));
        let current = self.payload.peers.get(peer).cloned().unwrap_or_default();
        if sequence == current.inbound {
            if current.inbound_digest.as_deref() == Some(digest.as_str()) {
                return Ok(InboundDisposition::ExactRetry);
            }
            return Err(PeerReplayError::ConflictingReplay);
        }
        if sequence < current.inbound {
            return Err(PeerReplayError::OutOfOrder);
        }
        let mut next = self.payload.clone();
        let entry = next.peers.entry(peer.to_owned()).or_default();
        entry.inbound = sequence;
        entry.inbound_digest = Some(digest);
        self.persist(next)?;
        Ok(InboundDisposition::Accepted)
    }

    /// Reserve and persist an outbound sequence before writing the network frame.
    pub fn reserve_outbound(&mut self, peer: &str) -> Result<u64, PeerReplayError> {
        if peer.trim().is_empty() { return Err(PeerReplayError::InvalidInput); }
        let mut next = self.payload.clone();
        let entry = next.peers.entry(peer.to_owned()).or_default();
        let sequence = entry.outbound.checked_add(1).ok_or(PeerReplayError::SequenceOverflow)?;
        entry.outbound = sequence;
        self.persist(next)?;
        Ok(sequence)
    }

    fn persist(&mut self, payload: Payload) -> Result<(), PeerReplayError> {
        let canonical = serde_json::to_vec(&payload)?;
        let envelope = Envelope {
            payload: payload.clone(),
            checksum: hex::encode(Sha256::digest(&canonical)),
        };
        let mut bytes = serde_json::to_vec(&envelope)?;
        bytes.push(b'\n');
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_| PeerReplayError::Clock)?.as_nanos();
        let temp = self.path.with_extension(format!("peer-replay.tmp.{}.{}", std::process::id(), nonce));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        if let Err(error) = std::io::Write::write_all(&mut file, &bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(PeerReplayError::Io(error));
        }
        drop(file);
        if let Err(error) = fs::rename(&temp, &self.path) {
            let _ = fs::remove_file(&temp);
            return Err(PeerReplayError::Io(error));
        }
        File::open(parent_dir(&self.path))?.sync_all()?;
        self.payload = payload;
        Ok(())
    }
}

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|value| !value.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn read_payload(path: &Path) -> Result<Option<Payload>, PeerReplayError> {
    let bytes = match fs::read(path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let envelope: Envelope = serde_json::from_slice(&bytes)?;
    let canonical = serde_json::to_vec(&envelope.payload)?;
    if hex::encode(Sha256::digest(&canonical)) != envelope.checksum {
        return Err(PeerReplayError::ChecksumMismatch);
    }
    validate(&envelope.payload)?;
    Ok(Some(envelope.payload))
}

fn validate(payload: &Payload) -> Result<(), PeerReplayError> {
    if payload.version != VERSION { return Err(PeerReplayError::UnsupportedVersion(payload.version)); }
    for (peer, value) in &payload.peers {
        if peer.trim().is_empty() || (value.inbound == 0) != value.inbound_digest.is_none()
            || value.inbound_digest.as_ref().is_some_and(|digest| digest.len() != 64) {
            return Err(PeerReplayError::InvalidRecord);
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum PeerReplayError {
    #[error("peer replay store I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("peer replay store JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("peer replay store is already open")]
    AlreadyOpen,
    #[error("peer replay store checksum mismatch")]
    ChecksumMismatch,
    #[error("unsupported peer replay store version: {0}")]
    UnsupportedVersion(u16),
    #[error("peer replay store record is invalid")]
    InvalidRecord,
    #[error("peer replay input is invalid")]
    InvalidInput,
    #[error("peer frame sequence is out of order")]
    OutOfOrder,
    #[error("peer frame sequence conflicts with a previously accepted frame")]
    ConflictingReplay,
    #[error("peer sequence counter overflow")]
    SequenceOverflow,
    #[error("system clock is before Unix epoch")]
    Clock,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> PathBuf {
        std::env::temp_dir().join(format!("voin-peer-replay-{}-{}.json",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }

    #[test]
    fn inbound_and_outbound_sequences_survive_restart_and_reject_replay() {
        let path = path();
        {
            let mut store = PersistentPeerReplayStore::open(&path).unwrap();
            assert_eq!(store.reserve_outbound("validator-2").unwrap(), 1);
            assert_eq!(store.record_inbound("validator-2", 1, b"frame-1").unwrap(), InboundDisposition::Accepted);
        }
        {
            let mut store = PersistentPeerReplayStore::open(&path).unwrap();
            assert_eq!(store.last_inbound("validator-2"), 1);
            assert_eq!(store.reserve_outbound("validator-2").unwrap(), 2);
            assert_eq!(store.record_inbound("validator-2", 1, b"frame-1").unwrap(), InboundDisposition::ExactRetry);
            assert!(matches!(store.record_inbound("validator-2", 1, b"tampered"), Err(PeerReplayError::ConflictingReplay)));
            assert_eq!(store.record_inbound("validator-2", 3, b"gap").unwrap(), InboundDisposition::Accepted);
            assert_eq!(store.last_inbound("validator-2"), 3);
            assert!(matches!(store.record_inbound("validator-2", 2, b"late"), Err(PeerReplayError::OutOfOrder)));
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("peer-replay.lock"));
    }
}
