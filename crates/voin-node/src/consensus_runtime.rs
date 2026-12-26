//! Persistent orchestration boundary for the development BFT round engine.
//!
//! The runtime orders durable writes before publishing in-memory transitions.
//! It is not a complete network validator service and does not define canonical
//! protocol signing bytes. Verifiers supplied by the embedding node MUST
//! authenticate every consensus-critical field.

use std::collections::BTreeMap;

use thiserror::Error;
use voin_consensus::{
    verify_quorum_certificate, verify_round_change_certificate, BftRoundAction,
    BftRoundEngine, BftRoundStep, BftVoteVerifier, QuorumContext, QuorumCertificate,
    RoundChangeCertificate, RoundChangeContext, RoundChangeVerifier, ValidatorSet,
    VotePhase,
};
use voin_core::{Block, signature::{AccountSignaturePolicy, SignedTransaction}};

use crate::{
    consensus_evidence::{ConsensusEvidenceStore, EvidenceStoreError},
    consensus_safety::{PersistentSafetyStore, SafetyStoreError, VoteSigningError},
    ledger::{NodeLedger, NodeLedgerError},
};

/// Owns the live round engine and all durable stores used for safety decisions.
pub struct PersistentBftRuntime {
    engine: BftRoundEngine,
    safety: PersistentSafetyStore,
    evidence: ConsensusEvidenceStore,
    ledger: NodeLedger,
    validators: ValidatorSet,
}

impl PersistentBftRuntime {
    /// Bind an already-opened set of stores and restore the local lock from its
    /// complete persisted QC. A pending ledger/safety height mismatch must be
    /// repaired with recover_commit_gap before constructing this runtime.
    pub fn new<V: BftVoteVerifier, R: RoundChangeVerifier>(
        mut engine: BftRoundEngine,
        safety: PersistentSafetyStore,
        evidence: ConsensusEvidenceStore,
        ledger: NodeLedger,
        validators: ValidatorSet,
        vote_verifier: &V,
        round_change_verifier: &R,
    ) -> Result<Self, PersistentBftError> {
        if engine.chain_id() != safety.chain_id()
            || engine.height() != safety.height()
            || engine.round() != safety.round()
            || engine.validator_set_hash() != safety.validator_set_hash()
            || ledger.height().checked_add(1) != Some(safety.height())
        {
            return Err(PersistentBftError::StoreContextMismatch);
        }

        if let Some(digest) = safety.locked_certificate_digest() {
            let qc = evidence.prevote_qc(digest)
                .ok_or(PersistentBftError::MissingPersistedLockEvidence)?
                .clone();
            if safety.locked_block_hash() != Some(qc.block_hash.as_str())
                || safety.locked_round() != Some(qc.round)
            {
                return Err(PersistentBftError::PersistedLockMismatch);
            }
            engine.restore_lock_from_certificate(qc, vote_verifier)?;
        } else if safety.locked_block_hash().is_some() {
            return Err(PersistentBftError::MissingPersistedLockEvidence);
        }

        if let Some(digest) = safety.last_round_change_certificate_digest() {
            let certificate = evidence.round_change(digest)
                .ok_or(PersistentBftError::MissingRoundChangeEvidence)?;
            if certificate.target_round != safety.round() {
                return Err(PersistentBftError::PersistedRoundChangeMismatch);
            }
            let expected = RoundChangeContext {
                chain_id: safety.chain_id(),
                height: safety.height(),
                target_round: safety.round(),
                validator_set_hash: safety.validator_set_hash().to_owned(),
            };
            verify_round_change_certificate(
                certificate, &expected, &validators, round_change_verifier, vote_verifier,
            )?;
        }

        Ok(Self { engine, safety, evidence, ledger, validators })
    }

    pub fn engine(&self) -> &BftRoundEngine { &self.engine }
    pub fn ledger(&self) -> &NodeLedger { &self.ledger }
    pub fn safety(&self) -> &PersistentSafetyStore { &self.safety }

    /// Validate a proposal and publish only the engine's next in-memory step.
    /// The corresponding vote must still pass through sign_vote(), which
    /// persists anti-equivocation intent before invoking the key provider.
    pub fn decide_prevote<P, B, V>(
        &mut self,
        proposal: Option<&voin_consensus::BftProposal>,
        parent_hash: &str,
        proposal_verifier: &P,
        block_verifier: &B,
        vote_verifier: &V,
    ) -> Result<BftRoundAction, PersistentBftError>
    where
        P: voin_consensus::BftProposalVerifier,
        B: voin_consensus::ProposalBlockVerifier,
        V: BftVoteVerifier,
    {
        let mut candidate = self.engine.clone();
        let action = candidate.decide_prevote(
            proposal, parent_hash, proposal_verifier, block_verifier, vote_verifier,
        )?;
        self.engine = candidate;
        Ok(action)
    }

    /// Persist exact vote intent before invoking the signer. The safety store
    /// rejects phase/round conflicts and requires a lock for non-nil precommit.
    pub fn sign_vote<E, F>(
        &mut self,
        phase: VotePhase,
        block_hash: &str,
        signer: F,
    ) -> Result<voin_consensus::BftVote, PersistentBftError>
    where
        F: FnOnce(&voin_consensus::BftVote) -> Result<Vec<u8>, E>,
        E: std::fmt::Display,
    {
        let expected_step = match phase {
            VotePhase::Prevote => BftRoundStep::Prevote,
            VotePhase::Precommit => BftRoundStep::Precommit,
        };
        if self.engine.step() != expected_step {
            return Err(PersistentBftError::WrongEngineStep);
        }
        self.safety.sign_vote_with_persistence(
            self.engine.height(), self.engine.round(), phase, block_hash, signer,
        ).map_err(map_vote_signing_error)
    }

    /// Verify on a cloned engine, durably archive the QC, persist the lock,
    /// and only then publish the candidate engine state.
    pub fn record_prevote_qc<V: BftVoteVerifier>(
        &mut self,
        qc: QuorumCertificate,
        verifier: &V,
    ) -> Result<BftRoundAction, PersistentBftError> {
        let mut candidate = self.engine.clone();
        let action = candidate.record_prevote_qc(qc.clone(), verifier)?;
        if !qc.block_hash.is_empty() {
            let digest = self.evidence.record_verified_prevote_qc(qc.clone())?;
            self.safety.record_verified_lock(
                qc.height, qc.round, &qc.block_hash, &digest,
            )?;
        }
        self.engine = candidate;
        Ok(action)
    }

    /// Verify round-change quorum and attached QCs, archive complete evidence,
    /// persist any newly selected lock, persist the new round, then publish.
    pub fn advance_round<R: RoundChangeVerifier, V: BftVoteVerifier>(
        &mut self,
        certificate: &RoundChangeCertificate,
        round_change_verifier: &R,
        vote_verifier: &V,
    ) -> Result<BftRoundAction, PersistentBftError> {
        let expected = RoundChangeContext {
            chain_id: self.safety.chain_id(),
            height: self.safety.height(),
            target_round: certificate.target_round,
            validator_set_hash: self.safety.validator_set_hash().to_owned(),
        };
        let highest = verify_round_change_certificate(
            certificate, &expected, &self.validators, round_change_verifier, vote_verifier,
        )?;
        let mut candidate = self.engine.clone();
        let action = candidate.advance_round(certificate, round_change_verifier, vote_verifier)?;
        let round_change_digest = self.evidence.record_verified_round_change(certificate.clone())?;

        if let Some(qc) = highest {
            if !qc.block_hash.is_empty() {
                let should_update = match self.safety.locked_round() {
                    None => true,
                    Some(round) => qc.round > round,
                };
                if should_update {
                    let lock_digest = self.evidence.record_verified_prevote_qc(qc.clone())?;
                    self.safety.record_verified_lock(
                        qc.height, qc.round, &qc.block_hash, &lock_digest,
                    )?;
                }
            }
        }

        self.safety.advance_round_after_verified_certificate(
            certificate.height, certificate.target_round, &round_change_digest,
        )?;
        self.engine = candidate;
        Ok(action)
    }

    /// Persist a verified nil-precommit QC and move the engine to its
    /// round-change waiting step. A nil QC never advances block height.
    pub fn record_nil_precommit_qc<V: BftVoteVerifier>(
        &mut self,
        qc: QuorumCertificate,
        verifier: &V,
    ) -> Result<BftRoundAction, PersistentBftError> {
        if qc.phase != VotePhase::Precommit || !qc.block_hash.is_empty() {
            return Err(PersistentBftError::ExpectedNilPrecommitQc);
        }
        let mut candidate = self.engine.clone();
        let action = candidate.record_precommit_qc(qc.clone(), verifier)?;
        self.evidence.record_verified_nil_precommit_qc(qc)?;
        self.engine = candidate;
        Ok(action)
    }

    /// Verify a precommit QC, archive it, append the authenticated block and
    /// state to NodeLedger, then advance the persistent safety height. If the
    /// process dies after ledger append, recover_commit_gap completes the
    /// safety-store transition from the archived certificate on restart.
    pub fn commit_block<V: BftVoteVerifier>(
        &mut self,
        block: Block,
        signed_transactions: &[SignedTransaction],
        policies: &BTreeMap<String, AccountSignaturePolicy>,
        qc: QuorumCertificate,
        next_validator_set_hash: &str,
        verifier: &V,
    ) -> Result<BftRoundAction, PersistentBftError> {
        let mut candidate = self.engine.clone();
        let action = candidate.record_precommit_qc(qc.clone(), verifier)?;
        if qc.block_hash.is_empty() {
            self.engine = candidate;
            return Ok(action);
        }

        let digest = self.evidence.record_verified_commit_qc(qc.clone())?;
        self.ledger.append_committed_authenticated_block(
            block, &qc, signed_transactions, policies,
        )?;
        self.safety.advance_height_after_verified_commit(
            qc.height, &qc.block_hash, &digest, next_validator_set_hash,
        )?;
        self.engine = candidate;
        Ok(action)
    }

    /// Complete the one recoverable cross-store crash window: the full block
    /// and state were fsynced to NodeLedger, but safety height was not advanced.
    /// Call before constructing a new BFT engine after restart.
    pub fn recover_commit_gap<V: BftVoteVerifier>(
        safety: &mut PersistentSafetyStore,
        evidence: &ConsensusEvidenceStore,
        ledger: &NodeLedger,
        validators: &ValidatorSet,
        next_validator_set_hash: &str,
        verifier: &V,
    ) -> Result<Option<String>, PersistentBftError> {
        if ledger.height().checked_add(1) == Some(safety.height()) {
            return Ok(None);
        }
        if ledger.height() != safety.height() {
            return Err(PersistentBftError::UnrecoverableHeightGap);
        }
        let block = ledger.blocks().last().ok_or(PersistentBftError::UnrecoverableHeightGap)?;
        let block_hash = ledger.last_hash().to_owned();
        let (digest, qc) = evidence.find_commit_qc(block.header.height, &block_hash)
            .ok_or(PersistentBftError::MissingCommitEvidence)?;
        let context = QuorumContext {
            chain_id: safety.chain_id(),
            height: safety.height(),
            round: qc.round,
            phase: VotePhase::Precommit,
            validator_set_hash: safety.validator_set_hash().to_owned(),
        };
        verify_quorum_certificate(qc, &context, validators, verifier)?;
        if qc.block_hash != block_hash || qc.height != block.header.height {
            return Err(PersistentBftError::PersistedCommitMismatch);
        }
        safety.advance_height_after_verified_commit(
            qc.height, &block_hash, digest, next_validator_set_hash,
        )?;
        Ok(Some(block_hash))
    }
}

fn map_vote_signing_error<E: std::fmt::Display>(
    error: VoteSigningError<E>,
) -> PersistentBftError {
    match error {
        VoteSigningError::Safety(error) => PersistentBftError::Safety(error),
        VoteSigningError::Signer(error) => PersistentBftError::Signer(error.to_string()),
        VoteSigningError::EmptySignature => PersistentBftError::EmptySignature,
    }
}

#[derive(Debug, Error)]
pub enum PersistentBftError {
    #[error("consensus engine and durable stores have different chain/height/round context")]
    StoreContextMismatch,
    #[error("persisted lock certificate is missing from the evidence archive")]
    MissingPersistedLockEvidence,
    #[error("persisted lock metadata does not match its certificate")]
    PersistedLockMismatch,
    #[error("persisted round-change certificate is missing")]
    MissingRoundChangeEvidence,
    #[error("persisted round-change evidence does not match the durable round")]
    PersistedRoundChangeMismatch,
    #[error("persisted commit certificate is missing")]
    MissingCommitEvidence,
    #[error("persisted commit certificate does not match the durable block")]
    PersistedCommitMismatch,
    #[error("ledger/safety height gap cannot be recovered automatically")]
    UnrecoverableHeightGap,
    #[error("vote requested in an incompatible BFT engine step")]
    WrongEngineStep,
    #[error("expected a nil precommit quorum certificate")]
    ExpectedNilPrecommitQc,
    #[error("signer returned an empty signature")]
    EmptySignature,
    #[error("signer failed: {0}")]
    Signer(String),
    #[error("consensus verification failed: {0}")]
    Consensus(#[from] voin_consensus::ConsensusError),
    #[error("safety persistence failed: {0}")]
    Safety(#[from] SafetyStoreError),
    #[error("evidence persistence failed: {0}")]
    Evidence(#[from] EvidenceStoreError),
    #[error("node ledger failed: {0}")]
    Ledger(#[from] NodeLedgerError),
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};
    use voin_consensus::{BftVote, Validator, VotePhase};
    use voin_core::{BlockHeader, ChainConfig, ExecutionConfig, StateMachine, Transaction, PROTOCOL_VERSION};

    struct TestVerifier;
    impl BftVoteVerifier for TestVerifier {
        fn verify(&self, vote: &BftVote) -> bool { vote.signature == b"valid" }
    }
    struct TestRoundChangeVerifier;
    impl RoundChangeVerifier for TestRoundChangeVerifier {
        fn verify(&self, _message: &voin_consensus::RoundChange) -> bool { true }
    }

    fn unique_path(label: &str) -> PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-runtime-{label}-{}-{nonce}", std::process::id()))
    }
    fn validators() -> ValidatorSet {
        ValidatorSet::new((1..=4).map(|n| Validator { id: format!("v{n}"), voting_power: 1 }).collect()).unwrap()
    }
    fn commit_qc(height: u64, block_hash: &str) -> QuorumCertificate {
        QuorumCertificate {
            chain_id: 71, height, round: 0, phase: VotePhase::Precommit,
            validator_set_hash: "set-A".into(), block_hash: block_hash.into(),
            votes: (1..=3).map(|n| BftVote {
                chain_id: 71, height, round: 0, phase: VotePhase::Precommit,
                validator_set_hash: "set-A".into(), validator_id: format!("v{n}"),
                block_hash: block_hash.into(), signature: b"valid".to_vec(),
            }).collect(),
        }
    }
    fn remove_store_files(path: &PathBuf, suffix: &str) {
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path.with_extension(suffix));
    }

    #[test]
    fn restart_restores_lock_only_from_reverified_persisted_qc() {
        let safety_path = unique_path("safety");
        let evidence_path = unique_path("evidence");
        let ledger_path = unique_path("ledger.jsonl");
        let mut safety = PersistentSafetyStore::open(&safety_path, 71, "v1", "set-A").unwrap();
        let mut evidence = ConsensusEvidenceStore::open(&evidence_path, 71).unwrap();
        let qc = QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(),
            votes: (1..=3).map(|n| BftVote {
                chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
                validator_set_hash: "set-A".into(), validator_id: format!("v{n}"),
                block_hash: "block-A".into(), signature: b"valid".to_vec(),
            }).collect(),
        };
        let digest = evidence.record_verified_prevote_qc(qc).unwrap();
        safety.record_verified_lock(1, 0, "block-A", &digest).unwrap();
        drop(safety);
        drop(evidence);

        let safety = PersistentSafetyStore::open(&safety_path, 71, "v1", "set-A").unwrap();
        let evidence = ConsensusEvidenceStore::open(&evidence_path, 71).unwrap();
        let ledger = NodeLedger::open(
            &ledger_path, ExecutionConfig::new(ChainConfig::new(71), 2, 1_000),
            vec![("alice".into(), 100), ("bob".into(), 10)],
            "0000000000000000000000000000000000000000000000000000000000000000", 1,
        ).unwrap();
        let engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        let runtime = PersistentBftRuntime::new(
            engine, safety, evidence, ledger, validators(), &TestVerifier, &TestRoundChangeVerifier,
        ).unwrap();
        assert_eq!(runtime.engine().locked_block(), Some("block-A"));
        drop(runtime);

        remove_store_files(&safety_path, "safety.lock");
        remove_store_files(&evidence_path, "evidence.lock");
        let _ = std::fs::remove_file(&ledger_path);
        let _ = std::fs::remove_file(ledger_path.with_extension("snapshot.json"));
    }

    #[test]
    fn crash_after_ledger_append_recovers_safety_height_from_commit_qc() {
        let safety_path = unique_path("recovery-safety");
        let evidence_path = unique_path("recovery-evidence");
        let ledger_path = unique_path("recovery-ledger.jsonl");
        let genesis_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        let execution = ExecutionConfig::new(ChainConfig::new(71), 2, 1_000);
        let allocations = vec![("alice".into(), 100), ("bob".into(), 10)];
        let mut expected = StateMachine::from_genesis(execution.clone(), allocations.clone()).unwrap();
        let tx = Transaction {
            chain_id: 71, sender: "alice".into(), recipient: "bob".into(),
            amount: 25, fee: 2, nonce: 1, data: BTreeMap::new(),
        };
        let transition = expected.apply_block(std::slice::from_ref(&tx), None).unwrap();
        let mut block = Block {
            header: BlockHeader {
                chain_id: 71, protocol_version: PROTOCOL_VERSION, height: 1,
                parent_hash: genesis_hash.into(), timestamp_ms: 10,
                proposer: "v1".into(), transactions_root: String::new(),
                state_root: transition.state_root,
            },
            transactions: vec![tx],
        };
        block.header.transactions_root = block.transactions_root().unwrap();
        let block_hash = block.hash().unwrap();

        let mut ledger = NodeLedger::open(&ledger_path, execution, allocations, genesis_hash, 1).unwrap();
        ledger.append_block(block).unwrap(); // Simulates durable ledger append before safety-height update.
        let mut safety = PersistentSafetyStore::open(&safety_path, 71, "v1", "set-A").unwrap();
        let mut evidence = ConsensusEvidenceStore::open(&evidence_path, 71).unwrap();
        let qc = commit_qc(1, &block_hash);
        evidence.record_verified_commit_qc(qc).unwrap();

        let recovered = PersistentBftRuntime::recover_commit_gap(
            &mut safety, &evidence, &ledger, &validators(), "set-A", &TestVerifier,
        ).unwrap();
        assert_eq!(recovered.as_deref(), Some(block_hash.as_str()));
        assert_eq!(safety.height(), 2);
        assert_eq!(safety.last_committed_block_hash(), Some(block_hash.as_str()));

        drop(evidence);
        drop(safety);
        drop(ledger);
        remove_store_files(&safety_path, "safety.lock");
        remove_store_files(&evidence_path, "evidence.lock");
        let _ = std::fs::remove_file(&ledger_path);
    }
}
