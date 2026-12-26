//! Persistent BFT consensus coordinator.
//!
//! This component drives proposal -> prevote -> prevote QC -> precommit ->
//! precommit QC -> durable block commit. It is transport-independent; the
//! validator daemon is responsible for authenticated peer sessions and
//! broadcasting the returned messages.

use std::{collections::BTreeMap, sync::Arc};

use thiserror::Error;
use voin_consensus::{
    verify_quorum_certificate, BftVote, BftVoteAccumulator, BftVoteDecision, BftRoundStep,
    ConsensusError, ProposalBlockVerifier, QuorumContext, select_weighted_proposer,
    BftProposal, QuorumCertificate, RoundChange, RoundChangeCertificate, ValidatorSet, VotePhase,
};
use voin_core::{Block, signature::{AccountSignaturePolicy, SignedTransaction}};
use crate::{
    consensus_runtime::{PersistentBftError, PersistentBftRuntime},
    p2p::{AuthenticatedPeerSession, ConsensusWireMessage, P2pConsensusContext, P2pMessageVerifiers},
    validator_keys::{ProviderBackedConsensusCrypto, ValidatorKeyError, ValidatorKeyProvider},
    round_change_intent::{sign_round_change_persistently, PersistentRoundChangeIntentStore, RoundChangeIntentError},
};

pub struct CommitPayload {
    pub block: Block,
    pub signed_transactions: Vec<SignedTransaction>,
    pub signature_policies: BTreeMap<String, AccountSignaturePolicy>,
    pub next_validator_set_hash: String,
}

/// Resolves a block certified by a precommit QC into the exact execution
/// payload. Implementations must not trust a block merely because a QC exists;
/// NodeLedger performs authenticated transaction verification during commit.
pub trait CommitPayloadResolver: Send + Sync {
    fn resolve(&self, block_hash: &str) -> Result<CommitPayload, String>;
}

pub struct PersistentConsensusDriver<K, B, C>
where
    K: ValidatorKeyProvider,
    B: ProposalBlockVerifier + Send + Sync + 'static,
    C: CommitPayloadResolver + 'static,
{
    runtime: PersistentBftRuntime,
    crypto: ProviderBackedConsensusCrypto<K>,
    block_verifier: B,
    commit_resolver: C,
    validators: ValidatorSet,
    parent_hash: String,
    prevote_accumulator: BftVoteAccumulator,
    precommit_accumulator: BftVoteAccumulator,
    committed: bool,
    applied_prevote_qc: Option<(u64, u32, String)>,
    pending_prevote_qc: Option<QuorumCertificate>,
    round_changes: BTreeMap<(u32, String), RoundChange>,
    round_change_intent: Option<PersistentRoundChangeIntentStore>,
}

impl<K, B, C> PersistentConsensusDriver<K, B, C>
where
    K: ValidatorKeyProvider,
    B: ProposalBlockVerifier + Send + Sync + 'static,
    C: CommitPayloadResolver + 'static,
{
    pub fn new(
        runtime: PersistentBftRuntime,
        provider: Arc<K>,
        block_verifier: B,
        commit_resolver: C,
        validators: ValidatorSet,
        parent_hash: String,
    ) -> Result<Self, ConsensusDriverError> {
        let crypto = ProviderBackedConsensusCrypto::new(provider)?;
        let engine = runtime.engine();
        if engine.chain_id() != runtime.safety().chain_id()
            || engine.validator_set_hash() != runtime.safety().validator_set_hash()
            || parent_hash.trim().is_empty()
        {
            return Err(ConsensusDriverError::ContextMismatch);
        }
        let prevote_accumulator = BftVoteAccumulator::new(
            engine.chain_id(), engine.height(), engine.round(), VotePhase::Prevote,
            engine.validator_set_hash(), validators.clone(),
        )?;
        let precommit_accumulator = BftVoteAccumulator::new(
            engine.chain_id(), engine.height(), engine.round(), VotePhase::Precommit,
            engine.validator_set_hash(), validators.clone(),
        )?;
        Ok(Self {
            runtime, crypto, block_verifier, commit_resolver, validators, parent_hash,
            prevote_accumulator, precommit_accumulator, committed: false,
            applied_prevote_qc: None,
            pending_prevote_qc: None,
            round_changes: BTreeMap::new(),
            round_change_intent: None,
        })
    }

    pub fn runtime(&self) -> &PersistentBftRuntime { &self.runtime }
    pub fn is_committed(&self) -> bool { self.committed }
    pub fn validator_set(&self) -> &ValidatorSet { &self.validators }
    pub fn parent_hash(&self) -> &str { &self.parent_hash }

    /// Attach a dedicated durable store for local round-change signing intents.
    /// The store is separate from the legacy safety-record schema to avoid an
    /// unsafe in-place record migration.
    pub fn attach_round_change_intent_store(&mut self, store: PersistentRoundChangeIntentStore) {
        self.round_change_intent = Some(store);
    }

    /// Persist-before-sign a local round-change and return it for broadcast.
    /// A scheduler may call this after its protocol timeout has been reached.
    pub fn sign_local_round_change(
        &mut self,
        target_round: u32,
        highest_prevote_qc: Option<QuorumCertificate>,
    ) -> Result<ConsensusWireMessage, ConsensusDriverError> {
        self.ensure_active()?;
        let engine = self.runtime.engine();
        if target_round <= engine.round() {
            return Err(ConsensusDriverError::InvalidLocalRoundChange);
        }
        let message = RoundChange {
            chain_id: engine.chain_id(),
            height: engine.height(),
            target_round,
            validator_set_hash: engine.validator_set_hash().to_owned(),
            validator_id: self.crypto.provider().local_validator_id().to_owned(),
            highest_prevote_qc,
            signature: Vec::new(),
        };
        let store = self.round_change_intent.as_mut()
            .ok_or(ConsensusDriverError::RoundChangeIntentStoreNotConfigured)?;
        let signed = sign_round_change_persistently(store, self.crypto.provider(), message)?;
        Ok(ConsensusWireMessage::RoundChange(signed))
    }

    /// Build and sign a proposal when this validator is the deterministic
    /// proposer for the current height and round.
    pub fn propose_block(
        &mut self,
        block_hash: String,
        block_data: Vec<u8>,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        self.ensure_active()?;
        let (chain_id, height, round, set_hash) = {
            let engine = self.runtime.engine();
            (engine.chain_id(), engine.height(), engine.round(), engine.validator_set_hash().to_owned())
        };
        let proposer_id = select_weighted_proposer(
            &self.validators, chain_id, height, round, &set_hash, &self.parent_hash,
        )?;
        if proposer_id != self.crypto.provider().local_validator_id() {
            return Err(ConsensusDriverError::NotSelectedProposer);
        }
        let proposal = BftProposal {
            chain_id, height, round, validator_set_hash: set_hash,
            proposer_id, parent_hash: self.parent_hash.clone(),
            block_hash, block_data, valid_round_certificate: None, signature: Vec::new(),
        };
        let signed = self.crypto.sign_proposal(proposal)?;
        let mut messages = vec![ConsensusWireMessage::Proposal(signed.clone())];
        messages.extend(self.handle_proposal(&signed)?);
        Ok(messages)
    }

    /// Accept a proposal, run lock-aware engine validation, persist local vote
    /// intent, sign the prevote, and return it for peer broadcast.
    pub fn handle_proposal(
        &mut self,
        proposal: &voin_consensus::BftProposal,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        self.ensure_active()?;
        if self.pending_prevote_qc.as_ref()
            .is_some_and(|qc| qc.block_hash != proposal.block_hash)
        {
            return Err(ConsensusDriverError::ConflictingPendingPrevoteQc);
        }
        let action = self.runtime.decide_prevote(
            Some(proposal), &self.parent_hash, &self.crypto, &self.block_verifier, &self.crypto,
        )?;
        let block_hash = match action {
            voin_consensus::BftRoundAction::Prevote(hash) => hash,
            voin_consensus::BftRoundAction::PrevoteNil => String::new(),
            _ => return Err(ConsensusDriverError::UnexpectedRoundAction),
        };
        let vote = self.sign_local_vote(VotePhase::Prevote, &block_hash)?;
        let mut messages = vec![ConsensusWireMessage::Vote(vote.clone())];
        self.record_local_vote(vote, &mut messages)?;
        if let Some(qc) = self.pending_prevote_qc.take() {
            messages.extend(self.handle_qc(qc)?);
        }
        Ok(messages)
    }

    /// Accept an authenticated vote. A prevote quorum is durably recorded as
    /// a lock before the local precommit is signed. A precommit quorum commits
    /// the resolved block through PersistentBftRuntime and NodeLedger.
    pub fn handle_vote(
        &mut self,
        vote: BftVote,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        self.ensure_active()?;
        let phase = vote.phase;
        let decision = match phase {
            VotePhase::Prevote => self.prevote_accumulator.record_vote(vote, &self.crypto)?,
            VotePhase::Precommit => self.precommit_accumulator.record_vote(vote, &self.crypto)?,
        };
        match decision {
            BftVoteDecision::Pending => Ok(Vec::new()),
            BftVoteDecision::QuorumReached(qc) => {
                let mut messages = vec![ConsensusWireMessage::QuorumCertificate(qc.clone())];
                messages.extend(self.handle_qc(qc)?);
                Ok(messages)
            },
        }
    }

    /// Accept a QC from a peer. Runtime methods re-verify it before any
    /// persistent lock or ledger transition is applied.
    pub fn handle_qc(
        &mut self,
        qc: QuorumCertificate,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        if self.committed {
            return Ok(Vec::new());
        }
        match qc.phase {
            VotePhase::Prevote => {
                if self.runtime.engine().step() == BftRoundStep::Propose {
                    let engine = self.runtime.engine();
                    if qc.block_hash.is_empty()
                        || qc.chain_id != engine.chain_id()
                        || qc.height != engine.height()
                        || qc.round != engine.round()
                        || qc.validator_set_hash != engine.validator_set_hash()
                    {
                        return Err(ConsensusDriverError::ConflictingPendingPrevoteQc);
                    }
                    let context = QuorumContext {
                        chain_id: engine.chain_id(),
                        height: engine.height(),
                        round: engine.round(),
                        phase: VotePhase::Prevote,
                        validator_set_hash: engine.validator_set_hash().to_owned(),
                    };
                    verify_quorum_certificate(&qc, &context, &self.validators, &self.crypto)?;
                    if let Some(pending) = &self.pending_prevote_qc {
                        if pending.block_hash != qc.block_hash {
                            return Err(ConsensusDriverError::ConflictingPendingPrevoteQc);
                        }
                        return Ok(Vec::new());
                    }
                    self.pending_prevote_qc = Some(qc);
                    return Ok(Vec::new());
                }
                let qc_identity = (qc.height, qc.round, qc.block_hash.clone());
                if self.applied_prevote_qc.as_ref() == Some(&qc_identity) {
                    return Ok(Vec::new());
                }
                self.runtime.record_prevote_qc(qc.clone(), &self.crypto)?;
                self.applied_prevote_qc = Some(qc_identity);
                let local_vote = self.sign_local_vote(VotePhase::Precommit, &qc.block_hash)?;
                self.precommit_accumulator = BftVoteAccumulator::new(
                    self.runtime.engine().chain_id(),
                    self.runtime.engine().height(),
                    self.runtime.engine().round(),
                    VotePhase::Precommit,
                    self.runtime.engine().validator_set_hash(),
                    self.validators.clone(),
                )?;
                let mut messages = vec![ConsensusWireMessage::Vote(local_vote.clone())];
                self.record_local_vote(local_vote, &mut messages)?;
                Ok(messages)
            }
            VotePhase::Precommit if qc.block_hash.is_empty() => {
                self.runtime.record_nil_precommit_qc(qc.clone(), &self.crypto)?;
                Ok(Vec::new())
            }
            VotePhase::Precommit => {
                let payload = self.commit_resolver.resolve(&qc.block_hash)
                    .map_err(ConsensusDriverError::CommitPayload)?;
                self.runtime.commit_block(
                    payload.block,
                    &payload.signed_transactions,
                    &payload.signature_policies,
                    qc.clone(),
                    &payload.next_validator_set_hash,
                    &self.crypto,
                )?;
                self.committed = true;
                Ok(vec![ConsensusWireMessage::QuorumCertificate(qc)])
            }
        }
    }


    pub fn handle_round_change(
        &mut self,
        message: RoundChange,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        self.ensure_active()?;
        let engine = self.runtime.engine();
        if message.chain_id != engine.chain_id()
            || message.height != engine.height()
            || message.target_round <= engine.round()
            || message.validator_set_hash != engine.validator_set_hash()
            || self.validators.voting_power(&message.validator_id).is_none()
            || !voin_consensus::RoundChangeVerifier::verify(&self.crypto, &message)
        {
            return Err(ConsensusDriverError::InvalidRoundChange);
        }
        let target_round = message.target_round;
        let key = (target_round, message.validator_id.clone());
        if self.round_changes.contains_key(&key) {
            return Err(ConsensusDriverError::DuplicateRoundChange);
        }
        self.round_changes.insert(key, message);
        let round_messages = round_changes_for_target(&self.round_changes, target_round);
        let mut power = 0u128;
        for change in &round_messages {
            power = power.checked_add(
                self.validators.voting_power(&change.validator_id).unwrap_or(0) as u128
            ).ok_or(ConsensusDriverError::VotingPowerOverflow)?;
        }
        if !self.validators.has_quorum(power) {
            return Ok(Vec::new());
        }
        let first = round_messages.first().ok_or(ConsensusDriverError::InvalidRoundChange)?;
        let certificate = RoundChangeCertificate {
            chain_id: first.chain_id,
            height: first.height,
            target_round,
            validator_set_hash: first.validator_set_hash.clone(),
            messages: round_messages,
        };
        self.runtime.advance_round(&certificate, &self.crypto, &self.crypto)?;
        self.round_changes.clear();
        self.reset_vote_accumulators()?;
        Ok(vec![ConsensusWireMessage::RoundChangeCertificate(certificate)])
    }

    pub fn handle_round_change_certificate(
        &mut self,
        certificate: RoundChangeCertificate,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        self.ensure_active()?;
        self.runtime.advance_round(&certificate, &self.crypto, &self.crypto)?;
        self.round_changes.clear();
        self.reset_vote_accumulators()?;
        Ok(Vec::new())
    }

    /// Validate a sequenced P2P frame from an mTLS-pinned peer.
    pub fn receive_authenticated_frame(
        &mut self,
        session: &mut AuthenticatedPeerSession,
        bytes: &[u8],
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        let engine = self.runtime.engine();
        let context = P2pConsensusContext {
            chain_id: engine.chain_id(),
            height: engine.height(),
            round: engine.round(),
            validator_set_hash: engine.validator_set_hash().to_owned(),
            parent_hash: self.parent_hash.clone(),
        };
        let verifiers = P2pMessageVerifiers {
            proposal: &self.crypto,
            block: &self.block_verifier,
            vote: &self.crypto,
            round_change: &self.crypto,
        };
        let frame = session.receive_frame(bytes, &context, &self.validators, &verifiers)?;
        self.handle_message(frame.message)
    }

    pub fn local_validator_id(&self) -> &str {
        self.crypto.provider().local_validator_id()
    }

    pub fn handle_message(
        &mut self,
        message: ConsensusWireMessage,
    ) -> Result<Vec<ConsensusWireMessage>, ConsensusDriverError> {
        // This development driver is single-height. Once the commit is durable,
        // delayed duplicate traffic for that height is harmlessly ignored.
        if self.committed {
            return Ok(Vec::new());
        }
        match message {
            ConsensusWireMessage::Proposal(proposal) => self.handle_proposal(&proposal),
            ConsensusWireMessage::Vote(vote) => self.handle_vote(vote),
            ConsensusWireMessage::QuorumCertificate(qc) => self.handle_qc(qc),
            ConsensusWireMessage::RoundChange(change) => self.handle_round_change(change),
            ConsensusWireMessage::RoundChangeCertificate(certificate) =>
                self.handle_round_change_certificate(certificate),
        }
    }

    fn reset_vote_accumulators(&mut self) -> Result<(), ConsensusDriverError> {
        let engine = self.runtime.engine();
        self.prevote_accumulator = BftVoteAccumulator::new(
            engine.chain_id(), engine.height(), engine.round(), VotePhase::Prevote,
            engine.validator_set_hash(), self.validators.clone(),
        )?;
        self.precommit_accumulator = BftVoteAccumulator::new(
            engine.chain_id(), engine.height(), engine.round(), VotePhase::Precommit,
            engine.validator_set_hash(), self.validators.clone(),
        )?;
        Ok(())
    }

    fn sign_local_vote(
        &mut self,
        phase: VotePhase,
        block_hash: &str,
    ) -> Result<BftVote, ConsensusDriverError> {
        let provider = Arc::clone(&self.crypto.provider_arc());
        let algorithm = provider.local_algorithm();
        let vote = self.runtime.sign_vote(phase, block_hash, |unsigned| {
            let bytes = voin_consensus::signing::vote_signing_bytes(unsigned)
                .map_err(|error| error.to_string())?;
            provider.sign_local(algorithm, &bytes).map_err(|error| error.to_string())
        })?;
        if vote.signature.is_empty() { return Err(ConsensusDriverError::EmptySignature); }
        Ok(vote)
    }

    fn record_local_vote(
        &mut self,
        vote: BftVote,
        messages: &mut Vec<ConsensusWireMessage>,
    ) -> Result<(), ConsensusDriverError> {
        let decision = match vote.phase {
            VotePhase::Prevote => self.prevote_accumulator.record_vote(vote, &self.crypto)?,
            VotePhase::Precommit => self.precommit_accumulator.record_vote(vote, &self.crypto)?,
        };
        if let BftVoteDecision::QuorumReached(qc) = decision {
            let follow_up = self.handle_qc(qc)?;
            messages.extend(follow_up);
        }
        Ok(())
    }

    fn ensure_active(&self) -> Result<(), ConsensusDriverError> {
        if self.committed { Err(ConsensusDriverError::HeightCommitted) } else { Ok(()) }
    }
}

fn round_changes_for_target(
    changes: &BTreeMap<(u32, String), RoundChange>,
    target_round: u32,
) -> Vec<RoundChange> {
    changes.iter()
        .filter(|((round, _), _)| *round == target_round)
        .map(|(_, message)| message.clone())
        .collect()
}

#[cfg(test)]
mod round_change_target_tests {
    use super::*;

    fn change(target_round: u32, validator_id: &str) -> RoundChange {
        RoundChange {
            chain_id: 71001,
            height: 9,
            target_round,
            validator_set_hash: "set-hash".into(),
            validator_id: validator_id.into(),
            highest_prevote_qc: None,
            signature: vec![1],
        }
    }

    #[test]
    fn round_change_messages_from_different_targets_never_share_an_accumulator() {
        let changes = BTreeMap::from([
            ((2, "v1".to_owned()), change(2, "v1")),
            ((2, "v2".to_owned()), change(2, "v2")),
            ((3, "v3".to_owned()), change(3, "v3")),
            ((3, "v4".to_owned()), change(3, "v4")),
        ]);

        let round_two = round_changes_for_target(&changes, 2);
        let round_three = round_changes_for_target(&changes, 3);

        assert_eq!(round_two.len(), 2);
        assert!(round_two.iter().all(|message| message.target_round == 2));
        assert_eq!(round_three.len(), 2);
        assert!(round_three.iter().all(|message| message.target_round == 3));
        assert!(round_changes_for_target(&changes, 4).is_empty());
    }
}

#[derive(Debug, Error)]
pub enum ConsensusDriverError {
    #[error(transparent)]
    Consensus(#[from] ConsensusError),
    #[error(transparent)]
    Persistent(#[from] PersistentBftError),
    #[error(transparent)]
    KeyProvider(#[from] ValidatorKeyError),
    #[error("validator consensus runtime context does not match the driver configuration")]
    ContextMismatch,
    #[error("BFT round engine returned an unexpected action for the current phase")]
    UnexpectedRoundAction,
    #[error("local validator is not the selected proposer for this height and round")]
    NotSelectedProposer,
    #[error("validator key provider returned an empty signature")]
    EmptySignature,
    #[error("commit payload resolver failed: {0}")]
    CommitPayload(String),
    #[error("this validator has already committed the current height")]
    HeightCommitted,
    #[error(transparent)]
    P2p(#[from] crate::p2p::P2pError),
    #[error("round-change message failed context or signature validation")]
    InvalidRoundChange,
    #[error("validator sent more than one round-change message for the same target round")]
    DuplicateRoundChange,
    #[error("a buffered prevote QC conflicts with the subsequently received proposal")]
    ConflictingPendingPrevoteQc,
    #[error("round-change quorum power overflow")]
    VotingPowerOverflow,
    #[error(transparent)]
    RoundChangeIntent(#[from] RoundChangeIntentError),
    #[error("persistent local round-change intent store is not configured")]
    RoundChangeIntentStoreNotConfigured,
    #[error("local round-change target must be greater than the current round")]
    InvalidLocalRoundChange,
}
