//! Durable evidence archive for consensus certificates.
//!
//! Evidence is stored before the safety-store digest is advanced. The JSON
//! representation here is an internal, versioned persistence format; it is
//! NOT the canonical network encoding or signing format.
//!
//! Callers must cryptographically verify certificates before calling the
//! record_verified_* methods. The checksum detects accidental corruption,
//! not malicious rewriting by an attacker who can replace the whole file.

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_consensus::{QuorumCertificate, RoundChangeCertificate, VotePhase};

const EVIDENCE_VERSION: u16 = 1;
const EVIDENCE_DOMAIN: &[u8] = b"VOIN:INTERNAL-CONSENSUS-EVIDENCE:v1\0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "certificate", rename_all = "snake_case")]
pub enum ConsensusEvidence {
    PrevoteQc(QuorumCertificate),
    RoundChange(RoundChangeCertificate),
    CommitQc(QuorumCertificate),
    NilPrecommitQc(QuorumCertificate),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvidenceRecord {
    digest: String,
    evidence: ConsensusEvidence,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvidencePayload {
    version: u16,
    chain_id: u64,
    records: Vec<EvidenceRecord>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvidenceEnvelope {
    payload: EvidencePayload,
    checksum: String,
}

/// Exclusive-lock, atomic-write archive of the full certificate evidence
/// needed to restore consensus locks and audit commit decisions.
pub struct ConsensusEvidenceStore {
    path: PathBuf,
    _lock_file: File,
    payload: EvidencePayload,
    poisoned: bool,
}

impl ConsensusEvidenceStore {
    pub fn open(path: impl AsRef<Path>, chain_id: u64) -> Result<Self, EvidenceStoreError> {
        let path = path.as_ref().to_path_buf();
        let parent = parent_dir(&path);
        fs::create_dir_all(parent).map_err(EvidenceStoreError::Io)?;
        let lock_path = path.with_extension("evidence.lock");
        let lock_file = OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).open(lock_path).map_err(EvidenceStoreError::Io)?;
        lock_file.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                EvidenceStoreError::AlreadyOpen
            } else { EvidenceStoreError::Io(error) }
        })?;

        let payload = match read_payload(&path)? {
            Some(payload) if payload.chain_id == chain_id => payload,
            Some(_) => return Err(EvidenceStoreError::WrongChain),
            None => EvidencePayload { version: EVIDENCE_VERSION, chain_id, records: Vec::new() },
        };
        validate_payload(&payload)?;
        Ok(Self { path, _lock_file: lock_file, payload, poisoned: false })
    }

    pub fn path(&self) -> &Path { &self.path }

    /// Store a previously verified prevote QC before its digest is committed
    /// to PersistentSafetyStore. The full QC remains available after restart.
    pub fn record_verified_prevote_qc(
        &mut self, qc: QuorumCertificate,
    ) -> Result<String, EvidenceStoreError> {
        if qc.phase != VotePhase::Prevote || qc.block_hash.is_empty() {
            return Err(EvidenceStoreError::WrongCertificateKind);
        }
        self.insert(ConsensusEvidence::PrevoteQc(qc))
    }

    /// Store a previously verified round-change certificate, including every
    /// signed message and any embedded highest prevote QC.
    pub fn record_verified_round_change(
        &mut self, certificate: RoundChangeCertificate,
    ) -> Result<String, EvidenceStoreError> {
        self.insert(ConsensusEvidence::RoundChange(certificate))
    }

    /// Store a verified nil-precommit QC that triggers a round-change request.
    pub fn record_verified_nil_precommit_qc(
        &mut self, qc: QuorumCertificate,
    ) -> Result<String, EvidenceStoreError> {
        if qc.phase != VotePhase::Precommit || !qc.block_hash.is_empty() {
            return Err(EvidenceStoreError::WrongCertificateKind);
        }
        self.insert(ConsensusEvidence::NilPrecommitQc(qc))
    }

    /// Store a previously verified non-nil precommit QC before advancing the
    /// block ledger and safety height.
    pub fn record_verified_commit_qc(
        &mut self, qc: QuorumCertificate,
    ) -> Result<String, EvidenceStoreError> {
        if qc.phase != VotePhase::Precommit || qc.block_hash.is_empty() {
            return Err(EvidenceStoreError::WrongCertificateKind);
        }
        self.insert(ConsensusEvidence::CommitQc(qc))
    }

    pub fn get(&self, digest: &str) -> Option<&ConsensusEvidence> {
        self.payload.records.iter().find(|record| record.digest == digest)
            .map(|record| &record.evidence)
    }

    pub fn prevote_qc(&self, digest: &str) -> Option<&QuorumCertificate> {
        match self.get(digest) {
            Some(ConsensusEvidence::PrevoteQc(qc)) => Some(qc),
            _ => None,
        }
    }

    pub fn round_change(&self, digest: &str) -> Option<&RoundChangeCertificate> {
        match self.get(digest) {
            Some(ConsensusEvidence::RoundChange(certificate)) => Some(certificate),
            _ => None,
        }
    }

    pub fn commit_qc(&self, digest: &str) -> Option<&QuorumCertificate> {
        match self.get(digest) {
            Some(ConsensusEvidence::CommitQc(qc)) => Some(qc),
            _ => None,
        }
    }

    /// Locate a durable commit QC by its consensus coordinates and block hash.
    pub fn find_commit_qc(&self, height: u64, block_hash: &str) -> Option<(&str, &QuorumCertificate)> {
        self.payload.records.iter().find_map(|record| match &record.evidence {
            ConsensusEvidence::CommitQc(qc) if qc.height == height && qc.block_hash == block_hash =>
                Some((record.digest.as_str(), qc)),
            _ => None,
        })
    }
    fn insert(&mut self, evidence: ConsensusEvidence) -> Result<String, EvidenceStoreError> {
        if self.poisoned { return Err(EvidenceStoreError::Poisoned); }
        let digest = evidence_digest(&evidence)?;
        if let Some(existing) = self.payload.records.iter().find(|record| record.digest == digest) {
            if existing.evidence == evidence { return Ok(digest); }
            return Err(EvidenceStoreError::DigestCollision);
        }
        self.payload.records.push(EvidenceRecord { digest: digest.clone(), evidence });
        self.payload.records.sort_by(|a, b| a.digest.cmp(&b.digest));
        if let Err(error) = self.persist() {
            self.poisoned = true;
            return Err(error);
        }
        Ok(digest)
    }

    fn persist(&mut self) -> Result<(), EvidenceStoreError> {
        validate_payload(&self.payload)?;
        let canonical = serde_json::to_vec(&self.payload).map_err(EvidenceStoreError::Json)?;
        let envelope = EvidenceEnvelope {
            payload: self.payload.clone(),
            checksum: hex::encode(Sha256::digest(&canonical)),
        };
        let mut bytes = serde_json::to_vec(&envelope).map_err(EvidenceStoreError::Json)?;
        bytes.push(b'\n');
        let parent = parent_dir(&self.path);
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|_| EvidenceStoreError::Clock)?.as_nanos();
        let temp_path = self.path.with_extension(format!("evidence.tmp.{}.{}", std::process::id(), nonce));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp_path)
            .map_err(EvidenceStoreError::Io)?;
        if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(EvidenceStoreError::Io(error));
        }
        drop(file);
        if let Err(error) = fs::rename(&temp_path, &self.path) {
            let _ = fs::remove_file(&temp_path);
            return Err(EvidenceStoreError::Io(error));
        }
        File::open(parent).and_then(|directory| directory.sync_all()).map_err(EvidenceStoreError::Io)?;
        Ok(())
    }
}

fn canonical_evidence(evidence: &ConsensusEvidence) -> Result<Vec<u8>, EvidenceStoreError> {
    let mut normalized = evidence.clone();
    match &mut normalized {
        ConsensusEvidence::PrevoteQc(qc) | ConsensusEvidence::CommitQc(qc) | ConsensusEvidence::NilPrecommitQc(qc) => {
            qc.votes.sort_by(|a, b| a.validator_id.cmp(&b.validator_id));
        }
        ConsensusEvidence::RoundChange(certificate) => {
            certificate.messages.sort_by(|a, b| a.validator_id.cmp(&b.validator_id));
            for message in &mut certificate.messages {
                if let Some(qc) = &mut message.highest_prevote_qc {
                    qc.votes.sort_by(|a, b| a.validator_id.cmp(&b.validator_id));
                }
            }
        }
    }
    serde_json::to_vec(&normalized).map_err(EvidenceStoreError::Json)
}

fn evidence_digest(evidence: &ConsensusEvidence) -> Result<String, EvidenceStoreError> {
    let bytes = canonical_evidence(evidence)?;
    let mut hasher = Sha256::new();
    hasher.update(EVIDENCE_DOMAIN);
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
    Ok(hex::encode(hasher.finalize()))
}

fn parent_dir(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn read_payload(path: &Path) -> Result<Option<EvidencePayload>, EvidenceStoreError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(EvidenceStoreError::Io(error)),
    };
    let envelope: EvidenceEnvelope = serde_json::from_slice(&bytes).map_err(EvidenceStoreError::Json)?;
    if envelope.payload.version != EVIDENCE_VERSION {
        return Err(EvidenceStoreError::UnsupportedVersion(envelope.payload.version));
    }
    let canonical = serde_json::to_vec(&envelope.payload).map_err(EvidenceStoreError::Json)?;
    if hex::encode(Sha256::digest(&canonical)) != envelope.checksum {
        return Err(EvidenceStoreError::ChecksumMismatch);
    }
    Ok(Some(envelope.payload))
}

fn validate_payload(payload: &EvidencePayload) -> Result<(), EvidenceStoreError> {
    if payload.version != EVIDENCE_VERSION {
        return Err(EvidenceStoreError::UnsupportedVersion(payload.version));
    }
    let mut seen = std::collections::BTreeSet::new();
    for record in &payload.records {
        if !seen.insert(record.digest.clone()) || evidence_digest(&record.evidence)? != record.digest {
            return Err(EvidenceStoreError::InvalidEvidenceRecord);
        }
        match &record.evidence {
            ConsensusEvidence::PrevoteQc(qc)
                if qc.chain_id != payload.chain_id || qc.phase != VotePhase::Prevote || qc.block_hash.is_empty() =>
                return Err(EvidenceStoreError::InvalidEvidenceRecord),
            ConsensusEvidence::CommitQc(qc)
                if qc.chain_id != payload.chain_id || qc.phase != VotePhase::Precommit || qc.block_hash.is_empty() =>
                return Err(EvidenceStoreError::InvalidEvidenceRecord),
            ConsensusEvidence::NilPrecommitQc(qc)
                if qc.chain_id != payload.chain_id || qc.phase != VotePhase::Precommit || !qc.block_hash.is_empty() =>
                return Err(EvidenceStoreError::InvalidEvidenceRecord),
            ConsensusEvidence::RoundChange(certificate)
                if certificate.chain_id != payload.chain_id =>
                return Err(EvidenceStoreError::InvalidEvidenceRecord),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum EvidenceStoreError {
    #[error("consensus evidence I/O error: {0}")] Io(#[from] std::io::Error),
    #[error("consensus evidence JSON error: {0}")] Json(#[from] serde_json::Error),
    #[error("evidence store is already open by another process")] AlreadyOpen,
    #[error("evidence store is poisoned after a persistence failure; reopen it")] Poisoned,
    #[error("evidence belongs to another chain")] WrongChain,
    #[error("unsupported evidence-store version: {0}")] UnsupportedVersion(u16),
    #[error("evidence-store checksum mismatch")] ChecksumMismatch,
    #[error("certificate type or phase is not valid for this evidence slot")] WrongCertificateKind,
    #[error("evidence digest collision")] DigestCollision,
    #[error("persisted evidence record is invalid or duplicated")] InvalidEvidenceRecord,
    #[error("system clock is before Unix epoch")] Clock,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn path() -> PathBuf {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-evidence-{}-{n}.json", std::process::id()))
    }

    fn qc(phase: VotePhase) -> QuorumCertificate {
        QuorumCertificate {
            chain_id: 71, height: 3, round: 2, phase,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(),
            votes: vec![],
        }
    }

    #[test]
    fn prevote_and_commit_evidence_survive_restart() {
        let path = path();
        let prevote_digest;
        let commit_digest;
        {
            let mut store = ConsensusEvidenceStore::open(&path, 71).unwrap();
            prevote_digest = store.record_verified_prevote_qc(qc(VotePhase::Prevote)).unwrap();
            commit_digest = store.record_verified_commit_qc(qc(VotePhase::Precommit)).unwrap();
        }
        {
            let store = ConsensusEvidenceStore::open(&path, 71).unwrap();
            assert_eq!(store.prevote_qc(&prevote_digest).unwrap().block_hash, "block-A");
            assert_eq!(store.commit_qc(&commit_digest).unwrap().block_hash, "block-A");
        }
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(path.with_extension("evidence.lock"));
    }

    #[test]
    fn evidence_digest_is_independent_of_vote_order() {
        let mut a = qc(VotePhase::Prevote);
        a.votes = vec![
            voin_consensus::BftVote { chain_id: 71, height: 3, round: 2, phase: VotePhase::Prevote,
                validator_set_hash: "set-A".into(), validator_id: "v2".into(), block_hash: "block-A".into(), signature: vec![2] },
            voin_consensus::BftVote { chain_id: 71, height: 3, round: 2, phase: VotePhase::Prevote,
                validator_set_hash: "set-A".into(), validator_id: "v1".into(), block_hash: "block-A".into(), signature: vec![1] },
        ];
        let mut b = a.clone();
        b.votes.reverse();
        assert_eq!(
            evidence_digest(&ConsensusEvidence::PrevoteQc(a)).unwrap(),
            evidence_digest(&ConsensusEvidence::PrevoteQc(b)).unwrap()
        );
    }
}
