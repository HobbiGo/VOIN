//! Deterministic weighted-voting state machine for VOIN.
//! This is a protocol building block, not a complete production BFT protocol.
//! Callers must provide audited signature verification before votes are accepted.

pub mod signing;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Validator { pub id: String, pub voting_power: u64 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatorSet { validators: BTreeMap<String, u64>, total_power: u128 }

impl ValidatorSet {
    pub fn new(items: Vec<Validator>) -> Result<Self, ConsensusError> {
        if items.is_empty() { return Err(ConsensusError::EmptyValidatorSet); }
        let mut validators = BTreeMap::new();
        let mut total_power = 0u128;
        for item in items {
            if item.id.trim().is_empty() { return Err(ConsensusError::EmptyValidatorId); }
            if item.voting_power == 0 { return Err(ConsensusError::ZeroVotingPower); }
            if validators.insert(item.id, item.voting_power).is_some() {
                return Err(ConsensusError::DuplicateValidator);
            }
            total_power = total_power.checked_add(item.voting_power as u128)
                .ok_or(ConsensusError::VotingPowerOverflow)?;
        }
        Ok(Self { validators, total_power })
    }
    pub fn total_power(&self) -> u128 { self.total_power }
    pub fn voting_power(&self, id: &str) -> Option<u64> { self.validators.get(id).copied() }
    /// Weighted quorum is at least two thirds of total voting power.
    pub fn has_quorum(&self, power: u128) -> bool {
        // ceil(2 * total_power / 3), expressed without multiplication so the
        // comparison remains correct even at the u128 boundary.
        let required_power = self.total_power - (self.total_power / 3);
        power >= required_power
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VotePhase { Prevote, Precommit }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vote {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub phase: VotePhase,
    pub validator_id: String,
    /// Empty string is a nil vote and does not contribute to a block quorum.
    pub block_hash: String,
    pub signature: Vec<u8>,
}

pub trait VoteVerifier { fn verify(&self, vote: &Vote) -> bool; }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundDecision { Pending, PrevoteQuorum(String), Committed(String) }

pub struct ConsensusRound {
    chain_id: u64,
    height: u64,
    round: u32,
    validators: ValidatorSet,
    votes: BTreeMap<(VotePhase, String), String>,
}

impl ConsensusRound {
    pub fn new(chain_id: u64, height: u64, round: u32, validators: ValidatorSet)
        -> Result<Self, ConsensusError>
    {
        if height == 0 { return Err(ConsensusError::InvalidHeight); }
        Ok(Self { chain_id, height, round, validators, votes: BTreeMap::new() })
    }

    /// Only accepts votes authenticated by the supplied verifier. Production
    /// verification must bind chain, height, round, phase and block hash.
    pub fn record_vote<V: VoteVerifier>(&mut self, vote: Vote, verifier: &V)
        -> Result<RoundDecision, ConsensusError>
    {
        if vote.chain_id != self.chain_id { return Err(ConsensusError::WrongChain); }
        if vote.height != self.height || vote.round != self.round {
            return Err(ConsensusError::WrongRound);
        }
        if !self.validators.validators.contains_key(&vote.validator_id) {
            return Err(ConsensusError::UnknownValidator);
        }
        if !verifier.verify(&vote) { return Err(ConsensusError::InvalidSignature); }
        let key = (vote.phase, vote.validator_id.clone());
        if self.votes.contains_key(&key) { return Err(ConsensusError::DuplicateOrEquivocatingVote); }
        self.votes.insert(key, vote.block_hash);
        Ok(self.decision())
    }

    pub fn decision(&self) -> RoundDecision {
        for phase in [VotePhase::Precommit, VotePhase::Prevote] {
            let mut powers: BTreeMap<&str, u128> = BTreeMap::new();
            for ((vote_phase, validator_id), hash) in &self.votes {
                if *vote_phase == phase && !hash.is_empty() {
                    if let Some(power) = self.validators.voting_power(validator_id) {
                        *powers.entry(hash).or_default() += power as u128;
                    }
                }
            }
            for (hash, power) in powers {
                if self.validators.has_quorum(power) {
                    return if phase == VotePhase::Precommit {
                        RoundDecision::Committed(hash.to_owned())
                    } else { RoundDecision::PrevoteQuorum(hash.to_owned()) };
                }
            }
        }
        RoundDecision::Pending
    }
    pub fn height(&self) -> u64 { self.height }
    pub fn round(&self) -> u32 { self.round }
}


/// Provisional deterministic weighted proposer candidate for RFC 0002 review.
/// Selection uses committed context supplied by the caller; this is not frozen.
pub fn select_weighted_proposer(
    validators: &ValidatorSet, chain_id: u64, height: u64, round: u32,
    validator_set_hash: &str, parent_hash: &str,
) -> Result<String, ConsensusError> {
    if height == 0 { return Err(ConsensusError::InvalidHeight); }
    if validator_set_hash.trim().is_empty() || parent_hash.trim().is_empty() {
        return Err(ConsensusError::MissingProposerSeed);
    }
    let total = validators.total_power;
    let rejection_threshold = total.wrapping_neg() % total;
    for counter in 0u64.. {
        let mut hasher = Sha256::new();
        hasher.update(b"VOIN:BFT:PROPOSER-CANDIDATE:v1\0");
        hasher.update(chain_id.to_be_bytes());
        hasher.update(height.to_be_bytes());
        hasher.update(round.to_be_bytes());
        hasher.update((validator_set_hash.len() as u32).to_be_bytes());
        hasher.update(validator_set_hash.as_bytes());
        hasher.update((parent_hash.len() as u32).to_be_bytes());
        hasher.update(parent_hash.as_bytes());
        hasher.update(counter.to_be_bytes());
        let digest = hasher.finalize();
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        let sample = u128::from_be_bytes(bytes);
        if sample < rejection_threshold { continue; }
        let mut slot = sample % total;
        for (id, power) in &validators.validators {
            let weight = *power as u128;
            if slot < weight { return Ok(id.clone()); }
            slot -= weight;
        }
        return Err(ConsensusError::ProposerSelectionInvariant);
    }
    unreachable!("u64 counter space exhausted")
}
/// Versioned-design-stage vote envelope that binds the active validator-set hash.
/// Canonical signing bytes remain subject to the protocol RFC freeze.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BftVote {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub phase: VotePhase,
    pub validator_set_hash: String,
    pub validator_id: String,
    /// Empty string is the explicit nil vote.
    pub block_hash: String,
    pub signature: Vec<u8>,
}

/// Logical BFT proposal envelope. Canonical signing bytes remain open under RFC 0001.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BftProposal {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub validator_set_hash: String,
    pub proposer_id: String,
    pub parent_hash: String,
    pub block_hash: String,
    pub block_data: Vec<u8>,
    pub valid_round_certificate: Option<QuorumCertificate>,
    pub signature: Vec<u8>,
}

pub trait BftProposalVerifier {
    /// Must authenticate every proposal field, including any valid-round proof.
    fn verify(&self, proposal: &BftProposal) -> bool;
}

pub trait ProposalBlockVerifier {
    /// Must parse and deterministically validate the supplied block data and hash.
    fn verify_block(&self, proposal: &BftProposal) -> bool;
}

/// Consensus context required to validate a proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalContext {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub validator_set_hash: String,
    pub parent_hash: String,
}

/// Verify proposer authorization, block validity, signature, and optional valid-round proof.
pub fn verify_bft_proposal<P, B, V>(
    proposal: &BftProposal, expected: &ProposalContext, validators: &ValidatorSet,
    proposal_verifier: &P, block_verifier: &B, vote_verifier: &V,
) -> Result<(), ConsensusError>
where P: BftProposalVerifier, B: ProposalBlockVerifier, V: BftVoteVerifier {
    if proposal.chain_id != expected.chain_id { return Err(ConsensusError::WrongChain); }
    if proposal.height != expected.height || proposal.round != expected.round {
        return Err(ConsensusError::WrongRoundOrPhase);
    }
    if proposal.validator_set_hash != expected.validator_set_hash { return Err(ConsensusError::WrongValidatorSet); }
    if proposal.parent_hash != expected.parent_hash { return Err(ConsensusError::WrongProposalParent); }
    if proposal.block_hash.trim().is_empty() || proposal.proposer_id.trim().is_empty() {
        return Err(ConsensusError::InvalidProposal);
    }
    let selected = select_weighted_proposer(validators, expected.chain_id, expected.height, expected.round,
        &expected.validator_set_hash, &expected.parent_hash)?;
    if proposal.proposer_id != selected { return Err(ConsensusError::UnauthorizedProposer); }
    if !block_verifier.verify_block(proposal) { return Err(ConsensusError::InvalidProposalBlock); }
    if let Some(qc) = &proposal.valid_round_certificate {
        if qc.phase != VotePhase::Prevote || qc.round >= expected.round || qc.block_hash != proposal.block_hash {
            return Err(ConsensusError::InvalidValidRoundProof);
        }
        let context = QuorumContext { chain_id: expected.chain_id, height: expected.height, round: qc.round,
            phase: VotePhase::Prevote, validator_set_hash: expected.validator_set_hash.clone() };
        verify_quorum_certificate(qc, &context, validators, vote_verifier)
            .map_err(|_| ConsensusError::InvalidValidRoundProof)?;
    }
    if !proposal_verifier.verify(proposal) { return Err(ConsensusError::InvalidProposalSignature); }
    Ok(())
}

/// A quorum certificate contains one authenticated vote per validator,
/// ordered by validator ID for deterministic in-memory representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuorumCertificate {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub phase: VotePhase,
    pub validator_set_hash: String,
    pub block_hash: String,
    pub votes: Vec<BftVote>,
}

pub trait BftVoteVerifier {
    /// Must verify the signature over every consensus-critical BftVote field.
    fn verify(&self, vote: &BftVote) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BftVoteDecision {
    Pending,
    QuorumReached(QuorumCertificate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumContext {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub phase: VotePhase,
    pub validator_set_hash: String,
}

/// Verifies an externally received quorum certificate against the expected
/// consensus context. The verifier must authenticate every BftVote field.
pub fn verify_quorum_certificate<V: BftVoteVerifier>(
    certificate: &QuorumCertificate,
    expected: &QuorumContext,
    validators: &ValidatorSet,
    verifier: &V,
) -> Result<u128, ConsensusError> {
    if certificate.chain_id != expected.chain_id {
        return Err(ConsensusError::WrongChain);
    }
    if certificate.height != expected.height
        || certificate.round != expected.round
        || certificate.phase != expected.phase
    {
        return Err(ConsensusError::WrongRoundOrPhase);
    }
    if certificate.validator_set_hash != expected.validator_set_hash {
        return Err(ConsensusError::WrongValidatorSet);
    }
    let mut seen = BTreeMap::<String, ()>::new();
    let mut power = 0u128;
    for vote in &certificate.votes {
        if vote.chain_id != certificate.chain_id
            || vote.height != certificate.height
            || vote.round != certificate.round
            || vote.phase != certificate.phase
            || vote.validator_set_hash != certificate.validator_set_hash
            || vote.block_hash != certificate.block_hash
        {
            return Err(ConsensusError::InvalidCertificate);
        }
        if seen.insert(vote.validator_id.clone(), ()).is_some() {
            return Err(ConsensusError::DuplicateOrEquivocatingVote);
        }
        let voting_power = validators.voting_power(&vote.validator_id)
            .ok_or(ConsensusError::UnknownValidator)?;
        if !verifier.verify(vote) {
            return Err(ConsensusError::InvalidSignature);
        }
        power = power.checked_add(voting_power as u128)
            .ok_or(ConsensusError::VotingPowerOverflow)?;
    }
    if !validators.has_quorum(power) {
        return Err(ConsensusError::InsufficientQuorum);
    }
    Ok(power)
}

pub struct BftVoteAccumulator {
    chain_id: u64,
    height: u64,
    round: u32,
    phase: VotePhase,
    validator_set_hash: String,
    validators: ValidatorSet,
    votes: BTreeMap<String, BftVote>,
}

impl BftVoteAccumulator {
    pub fn new(
        chain_id: u64,
        height: u64,
        round: u32,
        phase: VotePhase,
        validator_set_hash: impl Into<String>,
        validators: ValidatorSet,
    ) -> Result<Self, ConsensusError> {
        let validator_set_hash = validator_set_hash.into();
        if height == 0 { return Err(ConsensusError::InvalidHeight); }
        if validator_set_hash.trim().is_empty() { return Err(ConsensusError::EmptyValidatorSetHash); }
        Ok(Self {
            chain_id, height, round, phase, validator_set_hash, validators,
            votes: BTreeMap::new(),
        })
    }

    pub fn record_vote<V: BftVoteVerifier>(
        &mut self,
        vote: BftVote,
        verifier: &V,
    ) -> Result<BftVoteDecision, ConsensusError> {
        if vote.chain_id != self.chain_id { return Err(ConsensusError::WrongChain); }
        if vote.height != self.height || vote.round != self.round || vote.phase != self.phase {
            return Err(ConsensusError::WrongRoundOrPhase);
        }
        if vote.validator_set_hash != self.validator_set_hash {
            return Err(ConsensusError::WrongValidatorSet);
        }
        if !self.validators.validators.contains_key(&vote.validator_id) {
            return Err(ConsensusError::UnknownValidator);
        }
        if !verifier.verify(&vote) { return Err(ConsensusError::InvalidSignature); }
        if self.votes.contains_key(&vote.validator_id) {
            return Err(ConsensusError::DuplicateOrEquivocatingVote);
        }
        self.votes.insert(vote.validator_id.clone(), vote);
        let mut by_block: BTreeMap<String, (u128, Vec<BftVote>)> = BTreeMap::new();
        for (validator_id, stored) in &self.votes {
            if let Some(voting_power) = self.validators.voting_power(validator_id) {
                let entry = by_block.entry(stored.block_hash.clone()).or_default();
                entry.0 = entry.0.checked_add(voting_power as u128)
                    .ok_or(ConsensusError::VotingPowerOverflow)?;
                entry.1.push(stored.clone());
            }
        }
        for (block_hash, (power, votes)) in by_block {
            if self.validators.has_quorum(power) {
                return Ok(BftVoteDecision::QuorumReached(QuorumCertificate {
                    chain_id: self.chain_id,
                    height: self.height,
                    round: self.round,
                    phase: self.phase,
                    validator_set_hash: self.validator_set_hash.clone(),
                    block_hash,
                    votes,
                }));
            }
        }
        Ok(BftVoteDecision::Pending)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundChange {
    pub chain_id: u64,
    pub height: u64,
    pub target_round: u32,
    pub validator_set_hash: String,
    pub validator_id: String,
    pub highest_prevote_qc: Option<QuorumCertificate>,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundChangeCertificate {
    pub chain_id: u64,
    pub height: u64,
    pub target_round: u32,
    pub validator_set_hash: String,
    pub messages: Vec<RoundChange>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundChangeContext {
    pub chain_id: u64,
    pub height: u64,
    pub target_round: u32,
    pub validator_set_hash: String,
}

pub trait RoundChangeVerifier {
    fn verify(&self, message: &RoundChange) -> bool;
}

pub fn verify_round_change_certificate<R: RoundChangeVerifier, V: BftVoteVerifier>(
    certificate: &RoundChangeCertificate, expected: &RoundChangeContext,
    validators: &ValidatorSet, round_change_verifier: &R, vote_verifier: &V,
) -> Result<Option<QuorumCertificate>, ConsensusError> {
    if certificate.chain_id != expected.chain_id || certificate.height != expected.height {
        return Err(ConsensusError::WrongChain);
    }
    if certificate.target_round != expected.target_round || certificate.target_round == 0 {
        return Err(ConsensusError::WrongRound);
    }
    if certificate.validator_set_hash != expected.validator_set_hash {
        return Err(ConsensusError::WrongValidatorSet);
    }
    let mut seen = BTreeMap::<String, ()>::new();
    let mut power = 0u128;
    let mut highest: Option<QuorumCertificate> = None;
    for message in &certificate.messages {
        if message.chain_id != expected.chain_id || message.height != expected.height
            || message.target_round != expected.target_round
            || message.validator_set_hash != expected.validator_set_hash {
            return Err(ConsensusError::InvalidRoundChangeCertificate);
        }
        if seen.insert(message.validator_id.clone(), ()).is_some() {
            return Err(ConsensusError::DuplicateOrEquivocatingVote);
        }
        let voting_power = validators.voting_power(&message.validator_id)
            .ok_or(ConsensusError::UnknownValidator)?;
        if !round_change_verifier.verify(message) { return Err(ConsensusError::InvalidSignature); }
        power = power.checked_add(voting_power as u128).ok_or(ConsensusError::VotingPowerOverflow)?;
        if let Some(qc) = &message.highest_prevote_qc {
            if qc.phase != VotePhase::Prevote || qc.round >= expected.target_round {
                return Err(ConsensusError::InvalidRoundChangeCertificate);
            }
            let context = QuorumContext { chain_id: expected.chain_id, height: expected.height,
                round: qc.round, phase: VotePhase::Prevote,
                validator_set_hash: expected.validator_set_hash.clone() };
            verify_quorum_certificate(qc, &context, validators, vote_verifier)
                .map_err(|_| ConsensusError::InvalidRoundChangeCertificate)?;
            match &highest {
                Some(current) if current.round == qc.round && current.block_hash != qc.block_hash =>
                    return Err(ConsensusError::ConflictingValidRoundCertificates),
                Some(current) if current.round > qc.round => {},
                _ => highest = Some(qc.clone()),
            }
        }
    }
    if !validators.has_quorum(power) { return Err(ConsensusError::InsufficientQuorum); }
    Ok(highest)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BftRoundStep { Propose, Prevote, Precommit, AwaitingRoundChange, Committed }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BftRoundAction {
    Prevote(String),
    PrevoteNil,
    Precommit(String),
    PrecommitNil,
    Commit(String),
    RequestRoundChange(u32),
    RoundAdvanced(u32),
}

/// Explicit round state. Safety-state persistence remains the responsibility of voin-node.
#[derive(Clone)]
pub struct BftRoundEngine {
    chain_id: u64,
    height: u64,
    round: u32,
    validator_set_hash: String,
    validators: ValidatorSet,
    step: BftRoundStep,
    locked: Option<(u32, String, QuorumCertificate)>,
    valid_round: Option<QuorumCertificate>,
    committed: Option<(String, QuorumCertificate)>,
}

impl BftRoundEngine {
    pub fn new(chain_id: u64, height: u64, round: u32, validator_set_hash: String,
        validators: ValidatorSet) -> Result<Self, ConsensusError> {
        if height == 0 { return Err(ConsensusError::InvalidHeight); }
        if validator_set_hash.trim().is_empty() { return Err(ConsensusError::EmptyValidatorSetHash); }
        Ok(Self { chain_id, height, round, validator_set_hash, validators,
            step: BftRoundStep::Propose, locked: None, valid_round: None, committed: None })
    }

    pub fn chain_id(&self) -> u64 { self.chain_id }
    pub fn validator_set_hash(&self) -> &str { &self.validator_set_hash }
    pub fn height(&self) -> u64 { self.height }
    pub fn round(&self) -> u32 { self.round }
    pub fn step(&self) -> BftRoundStep { self.step }
    pub fn locked_block(&self) -> Option<&str> { self.locked.as_ref().map(|(_, hash, _)| hash.as_str()) }
    pub fn valid_round(&self) -> Option<u32> { self.valid_round.as_ref().map(|qc| qc.round) }
    pub fn committed_block(&self) -> Option<&str> { self.committed.as_ref().map(|(hash, _)| hash.as_str()) }


    /// Restores a previously persisted lock only from a fully reverified prevote QC.
    /// This is intended for node restart recovery before accepting new proposals.
    pub fn restore_lock_from_certificate<V: BftVoteVerifier>(
        &mut self, qc: QuorumCertificate, verifier: &V,
    ) -> Result<(), ConsensusError> {
        if self.step != BftRoundStep::Propose || self.committed.is_some()
            || qc.chain_id != self.chain_id || qc.height != self.height
            || qc.validator_set_hash != self.validator_set_hash
            || qc.phase != VotePhase::Prevote || qc.block_hash.is_empty()
            || qc.round > self.round
        { return Err(ConsensusError::InvalidRoundTransition); }
        let context = QuorumContext { chain_id: self.chain_id, height: self.height,
            round: qc.round, phase: VotePhase::Prevote,
            validator_set_hash: self.validator_set_hash.clone() };
        verify_quorum_certificate(&qc, &context, &self.validators, verifier)?;
        if let Some((locked_round, locked_hash, _)) = &self.locked {
            if qc.round < *locked_round || (qc.round == *locked_round && qc.block_hash != *locked_hash) {
                return Err(ConsensusError::LockConflict);
            }
        }
        self.valid_round = Some(qc.clone());
        self.locked = Some((qc.round, qc.block_hash.clone(), qc));
        Ok(())
    }
    /// Selects a safe prevote after validating any supplied proposal.
    /// A locked block is retained unless the proposal carries a verified
    /// prevote QC at a round at least as high as the lock round.
    pub fn decide_prevote<P: BftProposalVerifier, B: ProposalBlockVerifier, V: BftVoteVerifier>(
        &mut self, proposal: Option<&BftProposal>, parent_hash: &str,
        proposal_verifier: &P, block_verifier: &B, vote_verifier: &V,
    ) -> Result<BftRoundAction, ConsensusError> {
        if self.step != BftRoundStep::Propose { return Err(ConsensusError::InvalidRoundTransition); }
        let decision = if let Some(proposal) = proposal {
            let expected = ProposalContext { chain_id: self.chain_id, height: self.height,
                round: self.round, validator_set_hash: self.validator_set_hash.clone(),
                parent_hash: parent_hash.to_owned() };
            verify_bft_proposal(proposal, &expected, &self.validators,
                proposal_verifier, block_verifier, vote_verifier)?;
            match &self.locked {
                Some((locked_round, locked_hash, _)) if proposal.block_hash != *locked_hash => {
                    match &proposal.valid_round_certificate {
                        Some(qc) if qc.round > *locked_round =>
                            BftRoundAction::Prevote(proposal.block_hash.clone()),
                        _ => BftRoundAction::Prevote(locked_hash.clone()),
                    }
                }
                _ => BftRoundAction::Prevote(proposal.block_hash.clone()),
            }
        } else {
            match &self.locked {
                Some((_, locked_hash, _)) => BftRoundAction::Prevote(locked_hash.clone()),
                None => BftRoundAction::PrevoteNil,
            }
        };
        self.step = BftRoundStep::Prevote;
        Ok(decision)
    }

    pub fn record_prevote_qc<V: BftVoteVerifier>(&mut self, qc: QuorumCertificate, verifier: &V)
        -> Result<BftRoundAction, ConsensusError> {
        if self.step != BftRoundStep::Prevote { return Err(ConsensusError::InvalidRoundTransition); }
        let context = QuorumContext { chain_id: self.chain_id, height: self.height, round: self.round,
            phase: VotePhase::Prevote, validator_set_hash: self.validator_set_hash.clone() };
        verify_quorum_certificate(&qc, &context, &self.validators, verifier)?;
        if qc.block_hash.is_empty() {
            self.step = BftRoundStep::Precommit;
            return Ok(BftRoundAction::PrecommitNil);
        }
        if let Some((locked_round, locked_hash, _)) = &self.locked {
            if qc.block_hash != *locked_hash && qc.round <= *locked_round {
                return Err(ConsensusError::LockConflict);
            }
        }
        let block_hash = qc.block_hash.clone();
        self.valid_round = Some(qc.clone());
        self.locked = Some((qc.round, block_hash.clone(), qc));
        self.step = BftRoundStep::Precommit;
        Ok(BftRoundAction::Precommit(block_hash))
    }

    pub fn record_precommit_qc<V: BftVoteVerifier>(&mut self, qc: QuorumCertificate, verifier: &V)
        -> Result<BftRoundAction, ConsensusError> {
        if self.step != BftRoundStep::Precommit { return Err(ConsensusError::InvalidRoundTransition); }
        let context = QuorumContext { chain_id: self.chain_id, height: self.height, round: self.round,
            phase: VotePhase::Precommit, validator_set_hash: self.validator_set_hash.clone() };
        verify_quorum_certificate(&qc, &context, &self.validators, verifier)?;
        if qc.block_hash.is_empty() {
            self.step = BftRoundStep::AwaitingRoundChange;
            return Ok(BftRoundAction::RequestRoundChange(
                self.round.checked_add(1).ok_or(ConsensusError::RoundOverflow)?));
        }
        if let Some((_, locked_hash, _)) = &self.locked {
            if locked_hash != &qc.block_hash {
                return Err(ConsensusError::ConflictingCommitWithLocalLock);
            }
        }
        let block_hash = qc.block_hash.clone();
        self.committed = Some((block_hash.clone(), qc));
        self.step = BftRoundStep::Committed;
        Ok(BftRoundAction::Commit(block_hash))
    }

    /// A local timeout requests a later round but never advances consensus state by itself.
    pub fn on_timeout(&self) -> Result<BftRoundAction, ConsensusError> {
        if self.step == BftRoundStep::Committed { return Err(ConsensusError::AlreadyCommitted); }
        Ok(BftRoundAction::RequestRoundChange(
            self.round.checked_add(1).ok_or(ConsensusError::RoundOverflow)?))
    }

    pub fn advance_round<R: RoundChangeVerifier, V: BftVoteVerifier>(
        &mut self, certificate: &RoundChangeCertificate,
        round_change_verifier: &R, vote_verifier: &V,
    ) -> Result<BftRoundAction, ConsensusError> {
        if self.step == BftRoundStep::Committed { return Err(ConsensusError::AlreadyCommitted); }
        if certificate.target_round <= self.round { return Err(ConsensusError::WrongRound); }
        let expected = RoundChangeContext { chain_id: self.chain_id, height: self.height,
            target_round: certificate.target_round, validator_set_hash: self.validator_set_hash.clone() };
        let highest = verify_round_change_certificate(certificate, &expected, &self.validators,
            round_change_verifier, vote_verifier)?;
        if let Some(qc) = highest {
            if !qc.block_hash.is_empty() {
                match &self.locked {
                    Some((locked_round, _locked_hash, _)) if qc.round < *locked_round => {},
                    Some((locked_round, locked_hash, _))
                        if qc.round == *locked_round && qc.block_hash != *locked_hash =>
                        return Err(ConsensusError::LockConflict),
                    _ => {
                        self.valid_round = Some(qc.clone());
                        self.locked = Some((qc.round, qc.block_hash.clone(), qc));
                    }
                }
            }
        }
        self.round = certificate.target_round;
        self.step = BftRoundStep::Propose;
        Ok(BftRoundAction::RoundAdvanced(self.round))
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConsensusError {
    #[error("validator set is empty")] EmptyValidatorSet,
    #[error("validator id is empty")] EmptyValidatorId,
    #[error("validator voting power must be positive")] ZeroVotingPower,
    #[error("duplicate validator id")] DuplicateValidator,
    #[error("total voting power overflow")] VotingPowerOverflow,
    #[error("height must be positive")] InvalidHeight,
    #[error("vote is for a different chain")] WrongChain,
    #[error("vote is for a different height or round")] WrongRound,
    #[error("BFT vote is for a different round or phase")] WrongRoundOrPhase,
    #[error("BFT vote uses a different validator-set hash")] WrongValidatorSet,
    #[error("validator-set hash is empty")] EmptyValidatorSetHash,
    #[error("proposer selection seed is incomplete")] MissingProposerSeed,
    #[error("weighted proposer selection invariant failed")] ProposerSelectionInvariant,
    #[error("proposal is malformed")] InvalidProposal,
    #[error("proposal parent does not match the expected tip")] WrongProposalParent,
    #[error("proposal was not signed by the selected proposer")] UnauthorizedProposer,
    #[error("proposal block data failed deterministic validation")] InvalidProposalBlock,
    #[error("proposal signature verification failed")] InvalidProposalSignature,
    #[error("proposal valid-round certificate is invalid")] InvalidValidRoundProof,
    #[error("quorum certificate contains inconsistent vote fields")] InvalidCertificate,
    #[error("quorum certificate does not contain enough voting power")] InsufficientQuorum,
    #[error("vote is from an unknown validator")] UnknownValidator,
    #[error("vote signature verification failed")] InvalidSignature,
    #[error("validator already voted in this phase and round")] DuplicateOrEquivocatingVote,
    #[error("invalid round-change certificate")] InvalidRoundChangeCertificate,
    #[error("conflicting valid-round certificates at the same round")] ConflictingValidRoundCertificates,
    #[error("invalid BFT round state transition")] InvalidRoundTransition,
    #[error("round change conflicts with the persisted lock")] LockConflict,
    #[error("verified commit conflicts with the local safety lock")] ConflictingCommitWithLocalLock,
    #[error("consensus height is already committed")] AlreadyCommitted,
    #[error("round counter overflow")] RoundOverflow,
}

#[cfg(test)]
mod tests {
    use super::*;
    struct TestVerifier;
    impl VoteVerifier for TestVerifier { fn verify(&self, v: &Vote) -> bool { v.signature == b"test".to_vec() } }
    fn vote(id: &str, phase: VotePhase) -> Vote {
        Vote { chain_id: 71, height: 1, round: 0, phase, validator_id: id.into(),
            block_hash: "block-A".into(), signature: b"test".to_vec() }
    }
    fn validators() -> ValidatorSet {
        ValidatorSet::new((1..=4).map(|n| Validator { id: format!("v{n}"), voting_power: 1 }).collect()).unwrap()
    }
    struct ProposalTestVerifier;
    impl BftProposalVerifier for ProposalTestVerifier {
        fn verify(&self, p: &BftProposal) -> bool { p.signature == b"proposal-valid".to_vec() }
    }
    impl ProposalBlockVerifier for ProposalTestVerifier {
        fn verify_block(&self, p: &BftProposal) -> bool { p.block_data == b"block-bytes".to_vec() }
    }

    #[test]
    fn proposal_requires_selected_proposer_parent_block_and_signature() {
        let set = validators();
        let proposer = select_weighted_proposer(&set, 71, 1, 0, "set-A", "genesis").unwrap();
        let proposal = BftProposal { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(),
            proposer_id: proposer, parent_hash: "genesis".into(), block_hash: "block-A".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: None, signature: b"proposal-valid".to_vec() };
        assert_eq!(verify_bft_proposal(&proposal, &ProposalContext { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() }, &set,
            &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Ok(()));
        let mut wrong_parent = proposal.clone();
        wrong_parent.parent_hash = "other".into();
        assert_eq!(verify_bft_proposal(&wrong_parent, &ProposalContext { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() }, &set,
            &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Err(ConsensusError::WrongProposalParent));
    }

    #[test]
    fn proposal_rejects_wrong_proposer_and_invalid_block() {
        let set = validators();
        let mut proposal = BftProposal { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(),
            proposer_id: "not-the-proposer".into(), parent_hash: "genesis".into(), block_hash: "block-A".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: None, signature: b"proposal-valid".to_vec() };
        assert_eq!(verify_bft_proposal(&proposal, &ProposalContext { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() }, &set,
            &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Err(ConsensusError::UnauthorizedProposer));
        proposal.proposer_id = select_weighted_proposer(&set, 71, 1, 0, "set-A", "genesis").unwrap();
        proposal.block_data.clear();
        assert_eq!(verify_bft_proposal(&proposal, &ProposalContext { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() }, &set,
            &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Err(ConsensusError::InvalidProposalBlock));
    }

    #[test]
    fn proposal_verifies_lower_round_prevote_certificate() {
        let set = validators();
        let qc = QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(),
            votes: vec![bft_vote("v1", "block-A"), bft_vote("v2", "block-A"), bft_vote("v3", "block-A")],
        };
        let proposer = select_weighted_proposer(&set, 71, 1, 1, "set-A", "genesis").unwrap();
        let proposal = BftProposal { chain_id: 71, height: 1, round: 1, validator_set_hash: "set-A".into(),
            proposer_id: proposer, parent_hash: "genesis".into(), block_hash: "block-A".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: Some(qc), signature: b"proposal-valid".to_vec() };
        let context = ProposalContext { chain_id: 71, height: 1, round: 1, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() };
        assert_eq!(verify_bft_proposal(&proposal, &context, &set, &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Ok(()));
    }

    #[test]
    fn proposal_rejects_insufficient_valid_round_certificate() {
        let set = validators();
        let qc = QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(),
            votes: vec![bft_vote("v1", "block-A"), bft_vote("v2", "block-A")],
        };
        let proposer = select_weighted_proposer(&set, 71, 1, 1, "set-A", "genesis").unwrap();
        let proposal = BftProposal { chain_id: 71, height: 1, round: 1, validator_set_hash: "set-A".into(),
            proposer_id: proposer, parent_hash: "genesis".into(), block_hash: "block-A".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: Some(qc), signature: b"proposal-valid".to_vec() };
        let context = ProposalContext { chain_id: 71, height: 1, round: 1, validator_set_hash: "set-A".into(), parent_hash: "genesis".into() };
        assert_eq!(verify_bft_proposal(&proposal, &context, &set, &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier), Err(ConsensusError::InvalidValidRoundProof));
    }

    struct RoundChangeTestVerifier;
    impl RoundChangeVerifier for RoundChangeTestVerifier {
        fn verify(&self, message: &RoundChange) -> bool { message.signature == b"rc-valid".to_vec() }
    }

    fn qc_for(phase: VotePhase, round: u32, block: &str) -> QuorumCertificate {
        let mut votes = Vec::new();
        for id in ["v1", "v2", "v3"] {
            let mut v = bft_vote(id, block);
            v.phase = phase;
            v.round = round;
            votes.push(v);
        }
        QuorumCertificate { chain_id: 71, height: 1, round, phase,
            validator_set_hash: "set-A".into(), block_hash: block.into(), votes }
    }

    fn round_change(id: &str, target: u32, qc: Option<QuorumCertificate>) -> RoundChange {
        RoundChange { chain_id: 71, height: 1, target_round: target,
            validator_set_hash: "set-A".into(), validator_id: id.into(),
            highest_prevote_qc: qc, signature: b"rc-valid".to_vec() }
    }


    #[test]
    fn prevote_decision_keeps_lock_without_sufficient_valid_round_proof() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, "block-A"), &BftTestVerifier).unwrap();
        let rc = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 1,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 1, None), round_change("v2", 1, None), round_change("v3", 1, None),
            ] };
        engine.advance_round(&rc, &RoundChangeTestVerifier, &BftTestVerifier).unwrap();
        let proposer = select_weighted_proposer(&validators(), 71, 1, 1, "set-A", "genesis").unwrap();
        let proposal = BftProposal { chain_id: 71, height: 1, round: 1, validator_set_hash: "set-A".into(),
            proposer_id: proposer, parent_hash: "genesis".into(), block_hash: "block-B".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: None, signature: b"proposal-valid".to_vec() };
        assert_eq!(engine.decide_prevote(Some(&proposal), "genesis", &ProposalTestVerifier,
            &ProposalTestVerifier, &BftTestVerifier).unwrap(), BftRoundAction::Prevote("block-A".into()));
    }

    #[test]
    fn prevote_decision_unlocks_only_with_verified_higher_valid_round() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, "block-A"), &BftTestVerifier).unwrap();
        let rc = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 2,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 2, None), round_change("v2", 2, None), round_change("v3", 2, None),
            ] };
        engine.advance_round(&rc, &RoundChangeTestVerifier, &BftTestVerifier).unwrap();
        let qc = qc_for(VotePhase::Prevote, 1, "block-B");
        let proposer = select_weighted_proposer(&validators(), 71, 1, 2, "set-A", "genesis").unwrap();
        let proposal = BftProposal { chain_id: 71, height: 1, round: 2, validator_set_hash: "set-A".into(),
            proposer_id: proposer, parent_hash: "genesis".into(), block_hash: "block-B".into(),
            block_data: b"block-bytes".to_vec(), valid_round_certificate: Some(qc), signature: b"proposal-valid".to_vec() };
        assert_eq!(engine.decide_prevote(Some(&proposal), "genesis", &ProposalTestVerifier,
            &ProposalTestVerifier, &BftTestVerifier).unwrap(), BftRoundAction::Prevote("block-B".into()));
    }

    #[test]
    fn prevote_without_proposal_preserves_lock_or_votes_nil() {
        let mut unlocked = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        assert_eq!(unlocked.decide_prevote(None, "genesis", &ProposalTestVerifier,
            &ProposalTestVerifier, &BftTestVerifier).unwrap(), BftRoundAction::PrevoteNil);
        let mut locked = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        locked.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        locked.record_prevote_qc(qc_for(VotePhase::Prevote, 0, "block-A"), &BftTestVerifier).unwrap();
        let rc = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 1,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 1, None), round_change("v2", 1, None), round_change("v3", 1, None),
            ] };
        locked.advance_round(&rc, &RoundChangeTestVerifier, &BftTestVerifier).unwrap();
        assert_eq!(locked.decide_prevote(None, "genesis", &ProposalTestVerifier,
            &ProposalTestVerifier, &BftTestVerifier).unwrap(), BftRoundAction::Prevote("block-A".into()));
    }

    #[test]
    fn round_engine_locks_on_prevote_qc_and_commits_only_matching_precommit_qc() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        assert_eq!(engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, "block-A"), &BftTestVerifier).unwrap(),
            BftRoundAction::Precommit("block-A".into()));
        assert_eq!(engine.locked_block(), Some("block-A"));
        assert_eq!(engine.step(), BftRoundStep::Precommit);
        assert_eq!(engine.record_precommit_qc(qc_for(VotePhase::Precommit, 0, "block-A"), &BftTestVerifier).unwrap(),
            BftRoundAction::Commit("block-A".into()));
        assert_eq!(engine.step(), BftRoundStep::Committed);
        assert_eq!(engine.committed_block(), Some("block-A"));
    }


    #[test]
    fn verified_precommit_qc_commits_even_without_a_local_lock() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, ""), &BftTestVerifier).unwrap();
        assert_eq!(engine.locked_block(), None);
        assert_eq!(engine.record_precommit_qc(qc_for(VotePhase::Precommit, 0, "block-A"), &BftTestVerifier).unwrap(),
            BftRoundAction::Commit("block-A".into()));
        assert_eq!(engine.committed_block(), Some("block-A"));
    }

    #[test]
    fn round_engine_rejects_precommit_without_matching_lock() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, "block-A"), &BftTestVerifier).unwrap();
        assert_eq!(engine.record_precommit_qc(qc_for(VotePhase::Precommit, 0, "block-B"), &BftTestVerifier),
            Err(ConsensusError::ConflictingCommitWithLocalLock));
    }

    #[test]
    fn local_timeout_requests_but_does_not_advance_round() {
        let engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        assert_eq!(engine.on_timeout().unwrap(), BftRoundAction::RequestRoundChange(1));
        assert_eq!(engine.round(), 0);
        assert_eq!(engine.step(), BftRoundStep::Propose);
    }

    #[test]
    fn round_change_quorum_advances_round_and_preserves_existing_lock() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        let prevote = qc_for(VotePhase::Prevote, 0, "block-A");
        engine.record_prevote_qc(prevote.clone(), &BftTestVerifier).unwrap();
        let certificate = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 1,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 1, Some(prevote.clone())),
                round_change("v2", 1, Some(prevote.clone())),
                round_change("v3", 1, Some(prevote)),
            ] };
        assert_eq!(engine.advance_round(&certificate, &RoundChangeTestVerifier, &BftTestVerifier).unwrap(),
            BftRoundAction::RoundAdvanced(1));
        assert_eq!(engine.round(), 1);
        assert_eq!(engine.step(), BftRoundStep::Propose);
        assert_eq!(engine.locked_block(), Some("block-A"));
        assert_eq!(engine.valid_round(), Some(0));
    }


    #[test]
    fn older_round_change_qc_never_regresses_existing_lock() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        let first = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 2,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 2, Some(qc_for(VotePhase::Prevote, 1, "block-A"))),
                round_change("v2", 2, Some(qc_for(VotePhase::Prevote, 1, "block-A"))),
                round_change("v3", 2, Some(qc_for(VotePhase::Prevote, 1, "block-A"))),
            ] };
        engine.advance_round(&first, &RoundChangeTestVerifier, &BftTestVerifier).unwrap();
        assert_eq!(engine.locked_block(), Some("block-A"));
        assert_eq!(engine.valid_round(), Some(1));
        let older = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 3,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 3, Some(qc_for(VotePhase::Prevote, 0, "block-B"))),
                round_change("v2", 3, Some(qc_for(VotePhase::Prevote, 0, "block-B"))),
                round_change("v3", 3, Some(qc_for(VotePhase::Prevote, 0, "block-B"))),
            ] };
        engine.advance_round(&older, &RoundChangeTestVerifier, &BftTestVerifier).unwrap();
        assert_eq!(engine.round(), 3);
        assert_eq!(engine.locked_block(), Some("block-A"));
        assert_eq!(engine.valid_round(), Some(1));
    }

    #[test]
    fn nil_precommit_certificate_requests_round_change_without_commit() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        engine.decide_prevote(None, "genesis", &ProposalTestVerifier, &ProposalTestVerifier, &BftTestVerifier).unwrap();
        engine.record_prevote_qc(qc_for(VotePhase::Prevote, 0, ""), &BftTestVerifier).unwrap();
        let action = engine.record_precommit_qc(qc_for(VotePhase::Precommit, 0, ""), &BftTestVerifier).unwrap();
        assert_eq!(action, BftRoundAction::RequestRoundChange(1));
        assert_eq!(engine.step(), BftRoundStep::AwaitingRoundChange);
        assert_eq!(engine.committed_block(), None);
    }

    #[test]
    fn round_change_requires_quorum_and_authenticated_messages() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        let insufficient = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 1,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 1, None), round_change("v2", 1, None),
            ] };
        assert_eq!(engine.advance_round(&insufficient, &RoundChangeTestVerifier, &BftTestVerifier),
            Err(ConsensusError::InsufficientQuorum));
        let mut forged = round_change("v1", 1, None);
        forged.signature = b"forged".to_vec();
        let invalid = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 1,
            validator_set_hash: "set-A".into(), messages: vec![
                forged, round_change("v2", 1, None), round_change("v3", 1, None),
            ] };
        assert_eq!(engine.advance_round(&invalid, &RoundChangeTestVerifier, &BftTestVerifier),
            Err(ConsensusError::InvalidSignature));
        assert_eq!(engine.round(), 0);
    }

    #[test]
    fn round_change_rejects_conflicting_highest_qcs_at_same_round() {
        let mut engine = BftRoundEngine::new(71, 1, 0, "set-A".into(), validators()).unwrap();
        let certificate = RoundChangeCertificate { chain_id: 71, height: 1, target_round: 2,
            validator_set_hash: "set-A".into(), messages: vec![
                round_change("v1", 2, Some(qc_for(VotePhase::Prevote, 0, "block-A"))),
                round_change("v2", 2, Some(qc_for(VotePhase::Prevote, 0, "block-B"))),
                round_change("v3", 2, None),
            ] };
        assert_eq!(engine.advance_round(&certificate, &RoundChangeTestVerifier, &BftTestVerifier),
            Err(ConsensusError::ConflictingValidRoundCertificates));
        assert_eq!(engine.round(), 0);
    }

    #[test]
    fn proposer_selection_is_deterministic_for_committed_context() {
        let set = validators();
        let first = select_weighted_proposer(&set, 71, 9, 2, "set-hash", "parent-hash").unwrap();
        let second = select_weighted_proposer(&set, 71, 9, 2, "set-hash", "parent-hash").unwrap();
        assert_eq!(first, second);
        assert!(set.voting_power(&first).is_some());
    }

    #[test]
    fn proposer_selection_rejects_incomplete_seed() {
        assert_eq!(select_weighted_proposer(&validators(), 71, 1, 0, "", "parent"),
            Err(ConsensusError::MissingProposerSeed));
    }
    #[test]
    fn quorum_threshold_is_overflow_safe_at_u128_boundary() {
        let set = ValidatorSet {
            validators: BTreeMap::new(),
            total_power: u128::MAX,
        };
        let required = u128::MAX - (u128::MAX / 3);
        assert!(set.has_quorum(required));
        assert!(!set.has_quorum(required - 1));
    }


    struct BftTestVerifier;
    impl BftVoteVerifier for BftTestVerifier {
        fn verify(&self, vote: &BftVote) -> bool { vote.signature == b"valid".to_vec() }
    }

    fn bft_vote(id: &str, hash: &str) -> BftVote {
        BftVote {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), validator_id: id.into(),
            block_hash: hash.into(), signature: b"valid".to_vec(),
        }
    }

    #[test]
    fn bft_vote_quorum_certificate_binds_validator_set_and_block() {
        let mut acc = BftVoteAccumulator::new(71, 1, 0, VotePhase::Prevote, "set-A", validators()).unwrap();
        assert_eq!(acc.record_vote(bft_vote("v1", "block-A"), &BftTestVerifier).unwrap(), BftVoteDecision::Pending);
        assert_eq!(acc.record_vote(bft_vote("v2", "block-A"), &BftTestVerifier).unwrap(), BftVoteDecision::Pending);
        let decision = acc.record_vote(bft_vote("v3", "block-A"), &BftTestVerifier).unwrap();
        match decision {
            BftVoteDecision::QuorumReached(qc) => {
                assert_eq!(qc.validator_set_hash, "set-A");
                assert_eq!(qc.block_hash, "block-A");
                assert_eq!(qc.votes.len(), 3);
            }
            BftVoteDecision::Pending => panic!("expected quorum certificate"),
        }
    }

    #[test]
    fn received_quorum_certificate_is_fully_reverified() {
        let votes = vec![
            bft_vote("v1", "block-A"),
            bft_vote("v2", "block-A"),
            bft_vote("v3", "block-A"),
        ];
        let qc = QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(), votes,
        };
        assert_eq!(verify_quorum_certificate(
            &qc,
            &QuorumContext { chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote, validator_set_hash: "set-A".into() },
            &validators(),
            &BftTestVerifier
        ), Ok(3));
        let mut duplicate = qc.clone();
        duplicate.votes[2] = duplicate.votes[1].clone();
        assert_eq!(verify_quorum_certificate(
            &duplicate,
            &QuorumContext { chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote, validator_set_hash: "set-A".into() },
            &validators(),
            &BftTestVerifier
        ), Err(ConsensusError::DuplicateOrEquivocatingVote));
    }

    #[test]
    fn received_quorum_certificate_rejects_insufficient_power() {
        let qc = QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-A".into(),
            votes: vec![bft_vote("v1", "block-A"), bft_vote("v2", "block-A")],
        };
        assert_eq!(verify_quorum_certificate(
            &qc,
            &QuorumContext { chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote, validator_set_hash: "set-A".into() },
            &validators(),
            &BftTestVerifier
        ), Err(ConsensusError::InsufficientQuorum));
    }

    #[test]
    fn bft_accumulator_counts_quorum_separately_for_each_block() {
        let mut acc = BftVoteAccumulator::new(71, 1, 0, VotePhase::Prevote, "set-A", validators()).unwrap();
        acc.record_vote(bft_vote("v1", "block-A"), &BftTestVerifier).unwrap();
        acc.record_vote(bft_vote("v2", "block-B"), &BftTestVerifier).unwrap();
        acc.record_vote(bft_vote("v3", "block-B"), &BftTestVerifier).unwrap();
        let decision = acc.record_vote(bft_vote("v4", "block-B"), &BftTestVerifier).unwrap();
        assert_eq!(decision, BftVoteDecision::QuorumReached(QuorumCertificate {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), block_hash: "block-B".into(),
            votes: vec![bft_vote("v2", "block-B"), bft_vote("v3", "block-B"), bft_vote("v4", "block-B")],
        }));
    }

    #[test]
    fn bft_vote_accumulator_rejects_wrong_set_and_equivocation() {
        let mut acc = BftVoteAccumulator::new(71, 1, 0, VotePhase::Prevote, "set-A", validators()).unwrap();
        let mut wrong_set = bft_vote("v1", "block-A");
        wrong_set.validator_set_hash = "set-B".into();
        assert_eq!(acc.record_vote(wrong_set, &BftTestVerifier), Err(ConsensusError::WrongValidatorSet));
        acc.record_vote(bft_vote("v1", "block-A"), &BftTestVerifier).unwrap();
        assert_eq!(acc.record_vote(bft_vote("v1", "block-B"), &BftTestVerifier),
            Err(ConsensusError::DuplicateOrEquivocatingVote));
    }
    #[test]
    fn three_of_four_precommits_commit() {
        let mut r = ConsensusRound::new(71, 1, 0, validators()).unwrap();
        for id in ["v1", "v2", "v3"] { r.record_vote(vote(id, VotePhase::Precommit), &TestVerifier).unwrap(); }
        assert_eq!(r.decision(), RoundDecision::Committed("block-A".into()));
    }
    #[test]
    fn two_of_four_is_not_quorum() {
        let mut r = ConsensusRound::new(71, 1, 0, validators()).unwrap();
        for id in ["v1", "v2"] { r.record_vote(vote(id, VotePhase::Precommit), &TestVerifier).unwrap(); }
        assert_eq!(r.decision(), RoundDecision::Pending);
    }
    #[test]
    fn duplicate_vote_is_rejected() {
        let mut r = ConsensusRound::new(71, 1, 0, validators()).unwrap();
        r.record_vote(vote("v1", VotePhase::Prevote), &TestVerifier).unwrap();
        assert_eq!(r.record_vote(vote("v1", VotePhase::Prevote), &TestVerifier),
            Err(ConsensusError::DuplicateOrEquivocatingVote));
    }
    #[test]
    fn invalid_signature_is_rejected() {
        let mut r = ConsensusRound::new(71, 1, 0, validators()).unwrap();
        let mut v = vote("v1", VotePhase::Prevote); v.signature.clear();
        assert_eq!(r.record_vote(v, &TestVerifier), Err(ConsensusError::InvalidSignature));
    }
}
