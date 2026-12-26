//! Durable anti-equivocation signing intents for a validator.
//!
//! This module is a persistence primitive, not a complete BFT implementation.
//! The caller MUST verify proposal/round-change/commit certificates before
//! advancing height or recording a lock. A vote intent is fsynced before the
//! caller is allowed to produce the corresponding signature.

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_consensus::{BftVote, VotePhase};

const SAFETY_RECORD_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct VoteIntent {
    block_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SafetyPayload {
    record_version: u16,
    chain_id: u64,
    validator_id: String,
    validator_set_hash: String,
    height: u64,
    round: u32,
    sequence: u64,
    locked_block_hash: Option<String>,
    locked_round: Option<u32>,
    locked_certificate_digest: Option<String>,
    last_round_change_certificate_digest: Option<String>,
    prevote_intent: Option<VoteIntent>,
    precommit_intent: Option<VoteIntent>,
    last_committed_block_hash: Option<String>,
    last_commit_certificate_digest: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SafetyEnvelope {
    payload: SafetyPayload,
    checksum: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteIntentStatus {
    PersistedNow,
    AlreadyPersistedIdenticalIntent,
}

pub struct PersistentSafetyStore {
    path: PathBuf,
    _lock_file: File,
    state: SafetyPayload,
    poisoned: bool,
}

impl PersistentSafetyStore {
    /// Obtains an exclusive sidecar lock for the lifetime of this handle.
    pub fn open(
        path: impl AsRef<Path>,
        chain_id: u64,
        validator_id: impl Into<String>,
        validator_set_hash: impl Into<String>,
    ) -> Result<Self, SafetyStoreError> {
        let path = path.as_ref().to_path_buf();
        let validator_id = validator_id.into();
        let validator_set_hash = validator_set_hash.into();
        if validator_id.trim().is_empty() { return Err(SafetyStoreError::EmptyValidatorId); }
        if validator_set_hash.trim().is_empty() { return Err(SafetyStoreError::EmptyValidatorSetHash); }
        let parent = parent_dir(&path);
        fs::create_dir_all(parent).map_err(SafetyStoreError::Io)?;

        let lock_path = path.with_extension("safety.lock");
        let lock_file = OpenOptions::new().read(true).write(true).create(true).truncate(false)
            .open(lock_path).map_err(SafetyStoreError::Io)?;
        lock_file.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                SafetyStoreError::AlreadyOpen
            } else { SafetyStoreError::Io(error) }
        })?;

        let state = match read_payload(&path)? {
            Some(state) => {
                if state.chain_id != chain_id { return Err(SafetyStoreError::WrongChain); }
                if state.validator_id != validator_id { return Err(SafetyStoreError::WrongValidator); }
                if state.validator_set_hash != validator_set_hash {
                    return Err(SafetyStoreError::ValidatorSetChanged);
                }
                validate_state(&state)?;
                state
            }
            None => SafetyPayload {
                record_version: SAFETY_RECORD_VERSION,
                chain_id,
                validator_id,
                validator_set_hash,
                height: 1,
                round: 0,
                sequence: 0,
                locked_block_hash: None,
                locked_round: None,
                locked_certificate_digest: None,
                last_round_change_certificate_digest: None,
                prevote_intent: None,
                precommit_intent: None,
                last_committed_block_hash: None,
                last_commit_certificate_digest: None,
            },
        };

        Ok(Self { path, _lock_file: lock_file, state, poisoned: false })
    }

    pub fn chain_id(&self) -> u64 { self.state.chain_id }
    pub fn validator_id(&self) -> &str { &self.state.validator_id }
    pub fn validator_set_hash(&self) -> &str { &self.state.validator_set_hash }
    pub fn locked_round(&self) -> Option<u32> { self.state.locked_round }
    pub fn locked_certificate_digest(&self) -> Option<&str> { self.state.locked_certificate_digest.as_deref() }
    pub fn last_round_change_certificate_digest(&self) -> Option<&str> { self.state.last_round_change_certificate_digest.as_deref() }
    pub fn last_committed_block_hash(&self) -> Option<&str> { self.state.last_committed_block_hash.as_deref() }
    pub fn last_commit_certificate_digest(&self) -> Option<&str> { self.state.last_commit_certificate_digest.as_deref() }
    pub fn height(&self) -> u64 { self.state.height }
    pub fn round(&self) -> u32 { self.state.round }
    pub fn sequence(&self) -> u64 { self.state.sequence }
    pub fn locked_block_hash(&self) -> Option<&str> { self.state.locked_block_hash.as_deref() }

    /// Persist vote intent before invoking the signer. If signing fails or the
    /// process crashes, only the exact same vote can be signed on retry.
    pub fn sign_vote_with_persistence<E, F>(
        &mut self,
        height: u64,
        round: u32,
        phase: VotePhase,
        block_hash: &str,
        signer: F,
    ) -> Result<BftVote, VoteSigningError<E>>
    where
        F: FnOnce(&BftVote) -> Result<Vec<u8>, E>,
    {
        self.authorize_vote(height, round, phase, block_hash)
            .map_err(VoteSigningError::Safety)?;
        let mut vote = BftVote {
            chain_id: self.state.chain_id,
            height,
            round,
            phase,
            validator_set_hash: self.state.validator_set_hash.clone(),
            validator_id: self.state.validator_id.clone(),
            block_hash: block_hash.to_owned(),
            signature: Vec::new(),
        };
        let signature = signer(&vote).map_err(VoteSigningError::Signer)?;
        if signature.is_empty() { return Err(VoteSigningError::EmptySignature); }
        vote.signature = signature;
        Ok(vote)
    }

    /// Persist the exact vote intent before signing. Repeating the same intent
    /// after a crash is allowed; a different block for the same phase is denied.
    pub fn authorize_vote(
        &mut self,
        height: u64,
        round: u32,
        phase: VotePhase,
        block_hash: &str,
    ) -> Result<VoteIntentStatus, SafetyStoreError> {
        self.ensure_healthy()?;
        if height != self.state.height { return Err(SafetyStoreError::UnexpectedHeight); }
        if round < self.state.round { return Err(SafetyStoreError::RoundRegression); }
        if round > self.state.round { return Err(SafetyStoreError::RoundAdvanceRequiresCertificate); }

        if let Some(locked) = self.state.locked_block_hash.as_deref() {
            if !block_hash.is_empty() && block_hash != locked {
                return Err(SafetyStoreError::LockedBlockConflict);
            }
        }

        if phase == VotePhase::Precommit && !block_hash.is_empty()
            && self.state.locked_block_hash.as_deref() != Some(block_hash)
        {
            return Err(SafetyStoreError::PrecommitWithoutMatchingLock);
        }

        let intent = VoteIntent { block_hash: block_hash.to_owned() };
        let slot = match phase {
            VotePhase::Prevote => &mut self.state.prevote_intent,
            VotePhase::Precommit => &mut self.state.precommit_intent,
        };
        if let Some(existing) = slot {
            if existing == &intent {
                return Ok(VoteIntentStatus::AlreadyPersistedIdenticalIntent);
            }
            return Err(SafetyStoreError::DoubleVotePrevented);
        }
        *slot = Some(intent);
        self.persist()?;
        Ok(VoteIntentStatus::PersistedNow)
    }

    /// Advance to a higher round only after the caller verifies the
    /// protocol-defined round-change certificate. Locks are never cleared here.
    pub fn advance_round_after_verified_certificate(
        &mut self,
        height: u64,
        new_round: u32,
        certificate_digest: &str,
    ) -> Result<(), SafetyStoreError> {
        self.ensure_healthy()?;
        if height != self.state.height { return Err(SafetyStoreError::UnexpectedHeight); }
        if new_round <= self.state.round { return Err(SafetyStoreError::RoundRegression); }
        if certificate_digest.trim().is_empty() { return Err(SafetyStoreError::MissingCertificateEvidence); }
        self.state.round = new_round;
        self.state.last_round_change_certificate_digest = Some(certificate_digest.to_owned());
        self.state.prevote_intent = None;
        self.state.precommit_intent = None;
        self.persist()
    }

    /// Call only after the caller has cryptographically verified a prevote
    /// quorum certificate for this exact chain/height/round/block.
    pub fn record_verified_lock(
        &mut self,
        height: u64,
        round: u32,
        block_hash: &str,
        certificate_digest: &str,
    ) -> Result<(), SafetyStoreError> {
        self.ensure_healthy()?;
        if height != self.state.height { return Err(SafetyStoreError::UnexpectedHeight); }
        if round != self.state.round { return Err(SafetyStoreError::RoundAdvanceRequiresCertificate); }
        if block_hash.trim().is_empty() || certificate_digest.trim().is_empty() {
            return Err(SafetyStoreError::MissingCertificateEvidence);
        }
        if let Some(intent) = &self.state.prevote_intent {
            if !intent.block_hash.is_empty() && intent.block_hash != block_hash {
                return Err(SafetyStoreError::LockedBlockConflict);
            }
        }
        if let (Some(existing), Some(locked_round)) = (
            self.state.locked_block_hash.as_deref(),
            self.state.locked_round,
        ) {
            if existing != block_hash && round <= locked_round {
                return Err(SafetyStoreError::LockedBlockConflict);
            }
        }
        self.state.round = round;
        self.state.locked_block_hash = Some(block_hash.to_owned());
        self.state.locked_round = Some(round);
        self.state.locked_certificate_digest = Some(certificate_digest.to_owned());
        self.persist()
    }

    /// Advance only after the caller has verified a valid commit certificate
    /// and block. This method records the evidence digest for recovery/audit.
    pub fn advance_height_after_verified_commit(
        &mut self,
        committed_height: u64,
        committed_block_hash: &str,
        commit_certificate_digest: &str,
        next_validator_set_hash: &str,
    ) -> Result<(), SafetyStoreError> {
        self.ensure_healthy()?;
        if committed_height != self.state.height { return Err(SafetyStoreError::UnexpectedHeight); }
        if committed_block_hash.trim().is_empty()
            || commit_certificate_digest.trim().is_empty()
            || next_validator_set_hash.trim().is_empty()
        {
            return Err(SafetyStoreError::MissingCertificateEvidence);
        }
        let next_height = self.state.height.checked_add(1).ok_or(SafetyStoreError::HeightOverflow)?;
        self.state.last_committed_block_hash = Some(committed_block_hash.to_owned());
        self.state.last_commit_certificate_digest = Some(commit_certificate_digest.to_owned());
        self.state.height = next_height;
        self.state.round = 0;
        self.state.validator_set_hash = next_validator_set_hash.to_owned();
        self.state.locked_block_hash = None;
        self.state.locked_round = None;
        self.state.locked_certificate_digest = None;
        self.state.last_round_change_certificate_digest = None;
        self.state.prevote_intent = None;
        self.state.precommit_intent = None;
        self.persist()
    }

    fn ensure_healthy(&self) -> Result<(), SafetyStoreError> {
        if self.poisoned { Err(SafetyStoreError::Poisoned) } else { Ok(()) }
    }

    fn persist(&mut self) -> Result<(), SafetyStoreError> {
        self.state.sequence = self.state.sequence.checked_add(1).ok_or(SafetyStoreError::SequenceOverflow)?;
        validate_state(&self.state)?;
        let result = self.persist_inner();
        if result.is_err() { self.poisoned = true; }
        result
    }

    fn persist_inner(&mut self) -> Result<(), SafetyStoreError> {
        let bytes = encode_envelope(&self.state)?;
        let parent = parent_dir(&self.path);
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_| SafetyStoreError::Clock)?.as_nanos();
        let temp_path = self.path.with_extension(format!("safety.tmp.{}.{}", std::process::id(), nonce));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp_path)
            .map_err(SafetyStoreError::Io)?;
        if let Err(error) = std::io::Write::write_all(&mut file, &bytes)
            .and_then(|_| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(SafetyStoreError::Io(error));
        }
        drop(file);
        if let Err(error) = fs::rename(&temp_path, &self.path) {
            let _ = fs::remove_file(&temp_path);
            return Err(SafetyStoreError::Io(error));
        }
        File::open(parent).and_then(|dir| dir.sync_all()).map_err(SafetyStoreError::Io)?;
        Ok(())
    }
}

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn checksum(bytes: &[u8]) -> String { hex::encode(Sha256::digest(bytes)) }

fn encode_envelope(payload: &SafetyPayload) -> Result<Vec<u8>, SafetyStoreError> {
    let canonical = serde_json::to_vec(payload).map_err(SafetyStoreError::Json)?;
    let envelope = SafetyEnvelope { payload: payload.clone(), checksum: checksum(&canonical) };
    let mut bytes = serde_json::to_vec(&envelope).map_err(SafetyStoreError::Json)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn read_payload(path: &Path) -> Result<Option<SafetyPayload>, SafetyStoreError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(SafetyStoreError::Io(error)),
    };
    let envelope: SafetyEnvelope = serde_json::from_slice(&bytes).map_err(SafetyStoreError::Json)?;
    if envelope.payload.record_version != SAFETY_RECORD_VERSION {
        return Err(SafetyStoreError::UnsupportedVersion(envelope.payload.record_version));
    }
    let canonical = serde_json::to_vec(&envelope.payload).map_err(SafetyStoreError::Json)?;
    if checksum(&canonical) != envelope.checksum { return Err(SafetyStoreError::ChecksumMismatch); }
    Ok(Some(envelope.payload))
}

fn validate_state(state: &SafetyPayload) -> Result<(), SafetyStoreError> {
    if state.record_version != SAFETY_RECORD_VERSION {
        return Err(SafetyStoreError::UnsupportedVersion(state.record_version));
    }
    if state.height == 0 || state.validator_id.trim().is_empty() || state.validator_set_hash.trim().is_empty() {
        return Err(SafetyStoreError::InvalidState);
    }
    if state.locked_block_hash.is_some() != state.locked_round.is_some()
        || state.locked_block_hash.is_some() != state.locked_certificate_digest.is_some()
    {
        return Err(SafetyStoreError::InvalidState);
    }
    if let Some(round) = state.locked_round {
        if round > state.round { return Err(SafetyStoreError::InvalidState); }
    }
    Ok(())
}

#[derive(Debug)]
pub enum VoteSigningError<E> {
    Safety(SafetyStoreError),
    Signer(E),
    EmptySignature,
}

#[derive(Debug, Error)]
pub enum SafetyStoreError {
    #[error("safety store I/O error: {0}")] Io(#[from] std::io::Error),
    #[error("safety store JSON error: {0}")] Json(#[from] serde_json::Error),
    #[error("safety store is already open by another process")] AlreadyOpen,
    #[error("safety store encountered a persistence failure; reopen before use")] Poisoned,
    #[error("validator ID must not be empty")] EmptyValidatorId,
    #[error("validator set hash must not be empty")] EmptyValidatorSetHash,
    #[error("safety record belongs to a different chain")] WrongChain,
    #[error("safety record belongs to a different validator")] WrongValidator,
    #[error("validator set changed without a committed height transition")] ValidatorSetChanged,
    #[error("unsupported safety record version: {0}")] UnsupportedVersion(u16),
    #[error("safety record checksum does not match")] ChecksumMismatch,
    #[error("persisted safety state is inconsistent")] InvalidState,
    #[error("vote height does not match the current safety height")] UnexpectedHeight,
    #[error("vote round regressed")] RoundRegression,
    #[error("round advancement requires a verified round-change certificate")] RoundAdvanceRequiresCertificate,
    #[error("validator already persisted a conflicting vote in this phase and round")] DoubleVotePrevented,
    #[error("vote conflicts with the persisted lock")] LockedBlockConflict,
    #[error("non-nil precommit requires a matching persisted lock")] PrecommitWithoutMatchingLock,
    #[error("certificate evidence is missing")] MissingCertificateEvidence,
    #[error("safety height overflow")] HeightOverflow,
    #[error("safety sequence overflow")] SequenceOverflow,
    #[error("system clock is before Unix epoch")] Clock,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn path() -> PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-safety-{}-{nonce}.json", std::process::id()))
    }

    #[test]
    fn vote_intent_is_durable_and_conflicting_vote_is_rejected_after_restart() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            assert_eq!(store.authorize_vote(1, 0, VotePhase::Prevote, "block-A").unwrap(),
                VoteIntentStatus::PersistedNow);
            assert_eq!(store.sequence(), 1);
        }
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            assert_eq!(store.authorize_vote(1, 0, VotePhase::Prevote, "block-A").unwrap(),
                VoteIntentStatus::AlreadyPersistedIdenticalIntent);
            assert!(matches!(store.authorize_vote(1, 0, VotePhase::Prevote, "block-B"),
                Err(SafetyStoreError::DoubleVotePrevented)));
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn lock_prevents_conflicting_votes_and_requires_lock_for_precommit() {
        let path = path();
        let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
        assert!(matches!(store.authorize_vote(1, 0, VotePhase::Precommit, "block-A"),
            Err(SafetyStoreError::PrecommitWithoutMatchingLock)));
        store.record_verified_lock(1, 0, "block-A", "certificate-digest").unwrap();
        assert!(matches!(store.authorize_vote(1, 0, VotePhase::Prevote, "block-B"),
            Err(SafetyStoreError::LockedBlockConflict)));
        assert_eq!(store.authorize_vote(1, 0, VotePhase::Precommit, "block-A").unwrap(),
            VoteIntentStatus::PersistedNow);
        drop(store);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn lock_is_preserved_across_round_change_and_restart() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            store.record_verified_lock(1, 0, "block-A", "certificate-digest").unwrap();
            store.advance_round_after_verified_certificate(1, 1, "round-change-certificate").unwrap();
            assert!(matches!(store.authorize_vote(1, 1, VotePhase::Prevote, "block-B"),
                Err(SafetyStoreError::LockedBlockConflict)));
        }
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            assert_eq!(store.locked_block_hash(), Some("block-A"));
            assert_eq!(store.round(), 1);
            assert_eq!(store.authorize_vote(1, 1, VotePhase::Prevote, "block-A").unwrap(),
                VoteIntentStatus::PersistedNow);
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn verified_higher_round_certificate_can_replace_lock() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            store.record_verified_lock(1, 0, "block-A", "certificate-round-0").unwrap();
            store.advance_round_after_verified_certificate(1, 1, "round-change-certificate").unwrap();
            store.record_verified_lock(1, 1, "block-B", "certificate-round-1").unwrap();
            assert_eq!(store.locked_block_hash(), Some("block-B"));
            assert_eq!(store.authorize_vote(1, 1, VotePhase::Prevote, "block-B").unwrap(),
                VoteIntentStatus::PersistedNow);
        }
        {
            let store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            assert_eq!(store.locked_block_hash(), Some("block-B"));
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn validator_set_change_requires_height_transition() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            store.advance_height_after_verified_commit(1, "block-A", "commit-proof", "set-B").unwrap();
            assert_eq!(store.height(), 2);
        }
        {
            let store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-B").unwrap();
            assert_eq!(store.height(), 2);
        }
        assert!(matches!(PersistentSafetyStore::open(&path, 71, "validator-1", "set-A"),
            Err(SafetyStoreError::ValidatorSetChanged)));
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn signing_is_gated_by_persisted_intent_and_can_retry_exact_vote_after_signer_failure() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            let failed = store.sign_vote_with_persistence(1, 0, VotePhase::Prevote, "block-A",
                |_vote| Err::<Vec<u8>, _>("signer unavailable"));
            assert!(matches!(failed, Err(VoteSigningError::Signer("signer unavailable"))));
        }
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            let vote = store.sign_vote_with_persistence(1, 0, VotePhase::Prevote, "block-A",
                |_vote| Ok::<Vec<u8>, &str>(b"signature".to_vec())).unwrap();
            assert_eq!(vote.chain_id, 71);
            assert_eq!(vote.validator_id, "validator-1");
            assert_eq!(vote.signature, b"signature".to_vec());
            assert!(matches!(
                store.sign_vote_with_persistence(1, 0, VotePhase::Prevote, "block-B",
                    |_vote| Ok::<Vec<u8>, &str>(b"other".to_vec())),
                Err(VoteSigningError::Safety(SafetyStoreError::DoubleVotePrevented))
            ));
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn modified_safety_record_fails_checksum_validation() {
        let path = path();
        {
            let mut store = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
            store.authorize_vote(1, 0, VotePhase::Prevote, "block-A").unwrap();
        }
        let mut bytes = fs::read(&path).unwrap();
        let position = bytes.windows(7).position(|w| w == b"block-A").unwrap();
        bytes[position + 6] = b'B';
        fs::write(&path, bytes).unwrap();
        assert!(matches!(
            PersistentSafetyStore::open(&path, 71, "validator-1", "set-A"),
            Err(SafetyStoreError::ChecksumMismatch)
        ));
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }

    #[test]
    fn concurrent_process_handle_is_rejected() {
        let path = path();
        let first = PersistentSafetyStore::open(&path, 71, "validator-1", "set-A").unwrap();
        assert!(matches!(PersistentSafetyStore::open(&path, 71, "validator-1", "set-A"),
            Err(SafetyStoreError::AlreadyOpen)));
        drop(first);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("safety.lock"));
    }
}
