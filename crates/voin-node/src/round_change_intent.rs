//! Durable anti-equivocation intent for locally signed BFT round-change messages.
//!
//! This sidecar intentionally avoids changing the existing safety-record schema.
//! The canonical round-change bytes are hashed and fsynced before the signer is
//! called. Replays of the exact same intent are allowed; a different intent for
//! the same target round is rejected after restart.

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_consensus::{signing::round_change_signing_bytes, RoundChange};

use crate::validator_keys::{ValidatorKeyError, ValidatorKeyProvider};

const RECORD_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IntentPayload {
    version: u16,
    chain_id: u64,
    validator_id: String,
    height: u64,
    target_round: u32,
    signing_digest: String,
    sequence: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: IntentPayload,
    checksum: String,
}

pub struct PersistentRoundChangeIntentStore {
    path: PathBuf,
    _lock: File,
    payload: Option<IntentPayload>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentDisposition {
    Persisted,
    ExactRetry,
}

impl PersistentRoundChangeIntentStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RoundChangeIntentError> {
        let path = path.as_ref().to_path_buf();
        let parent = parent_dir(&path);
        fs::create_dir_all(parent)?;
        let lock_path = path.with_extension("round-change.lock");
        let lock = OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).open(lock_path)?;
        lock.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                RoundChangeIntentError::AlreadyOpen
            } else {
                RoundChangeIntentError::Io(error)
            }
        })?;
        let payload = read_payload(&path)?;
        if let Some(value) = &payload {
            validate(value)?;
        }
        Ok(Self { path, _lock: lock, payload })
    }

    pub fn authorize(
        &mut self,
        chain_id: u64,
        validator_id: &str,
        height: u64,
        target_round: u32,
        signing_bytes: &[u8],
    ) -> Result<IntentDisposition, RoundChangeIntentError> {
        if validator_id.trim().is_empty() || height == 0 || target_round == 0 || signing_bytes.is_empty() {
            return Err(RoundChangeIntentError::InvalidIntent);
        }
        let digest = hex::encode(Sha256::digest(signing_bytes));
        if let Some(current) = &self.payload {
            if current.chain_id != chain_id || current.validator_id != validator_id {
                return Err(RoundChangeIntentError::ContextMismatch);
            }
            if current.height > height || (current.height == height && current.target_round > target_round) {
                return Err(RoundChangeIntentError::Regression);
            }
            if current.height == height && current.target_round == target_round {
                if current.signing_digest == digest {
                    return Ok(IntentDisposition::ExactRetry);
                }
                return Err(RoundChangeIntentError::ConflictingIntent);
            }
            if current.height == height && target_round < current.target_round {
                return Err(RoundChangeIntentError::Regression);
            }
        }
        let sequence = self.payload.as_ref().map_or(1, |value| value.sequence.checked_add(1)
            .ok_or(RoundChangeIntentError::SequenceOverflow)).into_result()?;
        let payload = IntentPayload {
            version: RECORD_VERSION, chain_id, validator_id: validator_id.to_owned(),
            height, target_round, signing_digest: digest, sequence,
        };
        validate(&payload)?;
        self.persist(&payload)?;
        self.payload = Some(payload);
        Ok(IntentDisposition::Persisted)
    }

    fn persist(&self, payload: &IntentPayload) -> Result<(), RoundChangeIntentError> {
        let canonical = serde_json::to_vec(payload)?;
        let envelope = Envelope {
            payload: payload.clone(),
            checksum: hex::encode(Sha256::digest(&canonical)),
        };
        let mut bytes = serde_json::to_vec(&envelope)?;
        bytes.push(b'\n');
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_| RoundChangeIntentError::Clock)?.as_nanos();
        let temp = self.path.with_extension(format!("round-change.tmp.{}.{}", std::process::id(), nonce));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        if let Err(error) = std::io::Write::write_all(&mut file, &bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(RoundChangeIntentError::Io(error));
        }
        drop(file);
        if let Err(error) = fs::rename(&temp, &self.path) {
            let _ = fs::remove_file(&temp);
            return Err(RoundChangeIntentError::Io(error));
        }
        File::open(parent_dir(&self.path))?.sync_all()?;
        Ok(())
    }
}

/// Persist the exact canonical intent before invoking the real key provider.
pub fn sign_round_change_persistently<K: ValidatorKeyProvider>(
    store: &mut PersistentRoundChangeIntentStore,
    provider: &K,
    mut message: RoundChange,
) -> Result<RoundChange, RoundChangeIntentError> {
    if message.validator_id != provider.local_validator_id() {
        return Err(RoundChangeIntentError::WrongLocalValidator);
    }
    let bytes = round_change_signing_bytes(&message)?;
    store.authorize(
        message.chain_id, &message.validator_id, message.height,
        message.target_round, &bytes,
    )?;
    message.signature = provider.sign_local(provider.local_algorithm(), &bytes)?;
    if message.signature.is_empty() {
        return Err(RoundChangeIntentError::EmptySignature);
    }
    Ok(message)
}

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|value| !value.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn read_payload(path: &Path) -> Result<Option<IntentPayload>, RoundChangeIntentError> {
    let bytes = match fs::read(path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let envelope: Envelope = serde_json::from_slice(&bytes)?;
    let canonical = serde_json::to_vec(&envelope.payload)?;
    if hex::encode(Sha256::digest(&canonical)) != envelope.checksum {
        return Err(RoundChangeIntentError::ChecksumMismatch);
    }
    validate(&envelope.payload)?;
    Ok(Some(envelope.payload))
}

fn validate(payload: &IntentPayload) -> Result<(), RoundChangeIntentError> {
    if payload.version != RECORD_VERSION {
        return Err(RoundChangeIntentError::UnsupportedVersion(payload.version));
    }
    if payload.height == 0 || payload.target_round == 0 || payload.validator_id.trim().is_empty()
        || payload.signing_digest.len() != 64 || payload.sequence == 0 {
        return Err(RoundChangeIntentError::InvalidRecord);
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum RoundChangeIntentError {
    #[error("round-change intent I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("round-change intent JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("round-change signing encoding error: {0}")]
    Encoding(#[from] voin_consensus::signing::ConsensusEncodingError),
    #[error("validator key provider failed: {0}")]
    KeyProvider(#[from] ValidatorKeyError),
    #[error("round-change intent store is already open")]
    AlreadyOpen,
    #[error("round-change intent belongs to another validator or chain")]
    ContextMismatch,
    #[error("round-change target round or height regressed")]
    Regression,
    #[error("conflicting round-change intent already persisted for this target round")]
    ConflictingIntent,
    #[error("round-change intent does not match the local validator")]
    WrongLocalValidator,
    #[error("round-change signer returned an empty signature")]
    EmptySignature,
    #[error("round-change intent checksum mismatch")]
    ChecksumMismatch,
    #[error("unsupported round-change intent record version: {0}")]
    UnsupportedVersion(u16),
    #[error("round-change intent record is invalid")]
    InvalidRecord,
    #[error("round-change intent parameters are invalid")]
    InvalidIntent,
    #[error("round-change intent sequence overflow")]
    SequenceOverflow,
    #[error("system clock is before Unix epoch")]
    Clock,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> PathBuf {
        std::env::temp_dir().join(format!("voin-round-change-{}-{}.json",
            std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }

    #[test]
    fn exact_intent_is_retryable_but_conflicting_intent_is_rejected_after_restart() {
        let path = path();
        {
            let mut store = PersistentRoundChangeIntentStore::open(&path).unwrap();
            assert_eq!(store.authorize(71, "validator-1", 1, 2, b"canonical-A").unwrap(),
                IntentDisposition::Persisted);
        }
        {
            let mut store = PersistentRoundChangeIntentStore::open(&path).unwrap();
            assert_eq!(store.authorize(71, "validator-1", 1, 2, b"canonical-A").unwrap(),
                IntentDisposition::ExactRetry);
            assert!(matches!(store.authorize(71, "validator-1", 1, 2, b"canonical-B"),
                Err(RoundChangeIntentError::ConflictingIntent)));
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("round-change.lock"));
    }

    #[test]
    fn target_round_cannot_regress_and_higher_round_is_persisted() {
        let path = path();
        let mut store = PersistentRoundChangeIntentStore::open(&path).unwrap();
        store.authorize(71, "validator-1", 1, 3, b"round-3").unwrap();
        assert!(matches!(store.authorize(71, "validator-1", 1, 2, b"round-2"),
            Err(RoundChangeIntentError::Regression)));
        assert_eq!(store.authorize(71, "validator-1", 1, 4, b"round-4").unwrap(),
            IntentDisposition::Persisted);
        drop(store);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("round-change.lock"));
    }
}

// Small local adapter to keep the sequence increment checked and explicit.
trait IntoResult<T, E> { fn into_result(self) -> Result<T, E>; }
impl<T, E> IntoResult<T, E> for Result<T, E> { fn into_result(self) -> Result<T, E> { self } }
