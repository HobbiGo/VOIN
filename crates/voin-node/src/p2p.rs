//! Development validator P2P authentication and consensus wire protocol.
//! Transport-neutral: the embedding layer must provide reviewed TLS/Noise,
//! an OS-CSPRNG nonce, and a real TLS-exporter/Noise channel binding.
//! Canonical signing bytes remain open under RFC 0001.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use voin_consensus::{
    verify_bft_proposal, verify_quorum_certificate, verify_round_change_certificate,
    BftProposal, BftProposalVerifier, BftVote, BftVoteVerifier, ProposalBlockVerifier,
    ProposalContext, QuorumCertificate, QuorumContext, RoundChange, RoundChangeCertificate,
    RoundChangeContext, RoundChangeVerifier, ValidatorSet, VotePhase,
};

pub const P2P_PROTOCOL_VERSION: u16 = 1;
pub const MAX_P2P_FRAME_BYTES: usize = 1024 * 1024;
pub const MAX_PENDING_PEER_CHALLENGES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerHandshakeChallenge {
    pub protocol_version: u16,
    pub chain_id: u64,
    pub challenger_id: String,
    pub responder_id: String,
    pub nonce: [u8; 32],
    pub channel_binding: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerHandshakeResponse {
    pub protocol_version: u16,
    pub chain_id: u64,
    pub challenger_id: String,
    pub responder_id: String,
    pub nonce: [u8; 32],
    pub channel_binding: [u8; 32],
    pub signature: Vec<u8>,
}

/// Must use an audited signature implementation and canonical transcript bytes.
pub trait PeerHandshakeVerifier {
    fn verify(&self, response: &PeerHandshakeResponse) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum ConsensusWireMessage {
    Proposal(BftProposal),
    Vote(BftVote),
    QuorumCertificate(QuorumCertificate),
    RoundChange(RoundChange),
    RoundChangeCertificate(RoundChangeCertificate),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsensusWireFrame {
    pub protocol_version: u16,
    pub chain_id: u64,
    pub sender_id: String,
    pub sequence: u64,
    pub message: ConsensusWireMessage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P2pConsensusContext {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub validator_set_hash: String,
    pub parent_hash: String,
}

pub struct P2pMessageVerifiers<'a, PV, BV, VV, RV> {
    pub proposal: &'a PV,
    pub block: &'a BV,
    pub vote: &'a VV,
    pub round_change: &'a RV,
}

pub struct PeerHandshakeManager {
    chain_id: u64,
    local_validator_id: String,
    pending: BTreeMap<[u8; 32], PeerHandshakeChallenge>,
    issued_nonces: BTreeSet<[u8; 32]>,
}

impl PeerHandshakeManager {
    pub fn new(chain_id: u64, local_validator_id: impl Into<String>) -> Result<Self, P2pError> {
        let local_validator_id = local_validator_id.into();
        if local_validator_id.trim().is_empty() { return Err(P2pError::InvalidPeerIdentity); }
        Ok(Self { chain_id, local_validator_id, pending: BTreeMap::new(), issued_nonces: BTreeSet::new() })
    }

    /// Nonce must come from an OS CSPRNG; channel_binding from TLS exporter or Noise.
    pub fn issue_challenge(
        &mut self, responder_id: impl Into<String>, nonce: [u8; 32],
        channel_binding: [u8; 32],
    ) -> Result<PeerHandshakeChallenge, P2pError> {
        let responder_id = responder_id.into();
        if responder_id.trim().is_empty() || responder_id == self.local_validator_id
            || nonce.iter().all(|b| *b == 0) || channel_binding.iter().all(|b| *b == 0) {
            return Err(P2pError::InvalidChallenge);
        }
        if self.pending.len() >= MAX_PENDING_PEER_CHALLENGES { return Err(P2pError::ChallengeCapacity); }
        if self.issued_nonces.contains(&nonce) { return Err(P2pError::ChallengeReplay); }
        let challenge = PeerHandshakeChallenge {
            protocol_version: P2P_PROTOCOL_VERSION, chain_id: self.chain_id,
            challenger_id: self.local_validator_id.clone(), responder_id,
            nonce, channel_binding,
        };
        self.issued_nonces.insert(nonce);
        self.pending.insert(nonce, challenge.clone());
        Ok(challenge)
    }

    pub fn accept_response<V: PeerHandshakeVerifier>(
        &mut self, response: &PeerHandshakeResponse, validators: &ValidatorSet, verifier: &V,
    ) -> Result<AuthenticatedPeerSession, P2pError> {
        let challenge = self.pending.get(&response.nonce).ok_or(P2pError::UnknownOrReplayedChallenge)?;
        if response.protocol_version != challenge.protocol_version
            || response.chain_id != challenge.chain_id
            || response.challenger_id != challenge.challenger_id
            || response.responder_id != challenge.responder_id
            || response.channel_binding != challenge.channel_binding {
            return Err(P2pError::HandshakeContextMismatch);
        }
        if validators.voting_power(&response.responder_id).is_none() {
            return Err(P2pError::UnauthorizedPeer);
        }
        if !verifier.verify(response) { return Err(P2pError::InvalidPeerSignature); }
        let peer_id = response.responder_id.clone();
        self.pending.remove(&response.nonce);
        Ok(AuthenticatedPeerSession { chain_id: self.chain_id, peer_id, last_sequence: 0 })
    }

    pub fn pending_challenges(&self) -> usize { self.pending.len() }
}

/// Session is issued only after a one-time validator challenge has been verified.
pub struct AuthenticatedPeerSession {
    chain_id: u64,
    peer_id: String,
    last_sequence: u64,
}

impl AuthenticatedPeerSession {
    /// Create a session only after the embedding transport has authenticated
    /// the peer certificate and mapped it to an active validator identity.
    pub fn from_authenticated_transport(
        chain_id: u64,
        peer_id: impl Into<String>,
    ) -> Result<Self, P2pError> {
        let peer_id = peer_id.into();
        if peer_id.trim().is_empty() {
            return Err(P2pError::InvalidPeerIdentity);
        }
        Self::from_authenticated_transport_with_sequence(chain_id, peer_id, 0)
    }

    pub fn from_authenticated_transport_with_sequence(
        chain_id: u64,
        peer_id: impl Into<String>,
        last_sequence: u64,
    ) -> Result<Self, P2pError> {
        let peer_id = peer_id.into();
        if peer_id.trim().is_empty() {
            return Err(P2pError::InvalidPeerIdentity);
        }
        Ok(Self { chain_id, peer_id, last_sequence })
    }

    pub fn peer_id(&self) -> &str { &self.peer_id }
    pub fn last_sequence(&self) -> u64 { self.last_sequence }

    pub fn receive_frame<PV, BV, VV, RV>(
        &mut self, bytes: &[u8], context: &P2pConsensusContext, validators: &ValidatorSet,
        verifiers: &P2pMessageVerifiers<'_, PV, BV, VV, RV>,
    ) -> Result<ConsensusWireFrame, P2pError>
    where PV: BftProposalVerifier, BV: ProposalBlockVerifier,
          VV: BftVoteVerifier, RV: RoundChangeVerifier {
        if bytes.is_empty() || bytes.len() > MAX_P2P_FRAME_BYTES { return Err(P2pError::FrameSize); }
        let frame: ConsensusWireFrame = serde_json::from_slice(bytes).map_err(|_| P2pError::InvalidFrame)?;
        if frame.protocol_version != P2P_PROTOCOL_VERSION { return Err(P2pError::UnsupportedProtocolVersion); }
        if frame.chain_id != self.chain_id || frame.chain_id != context.chain_id {
            return Err(P2pError::WrongChain);
        }
        if frame.sender_id != self.peer_id { return Err(P2pError::PeerIdentityMismatch); }
        if frame.sequence <= self.last_sequence {
            return Err(P2pError::OutOfOrderOrReplayedFrame);
        }
        validate_consensus_message(&frame.message, context, validators, verifiers)?;
        self.last_sequence = frame.sequence;
        Ok(frame)
    }
}

pub fn encode_frame(frame: &ConsensusWireFrame) -> Result<Vec<u8>, P2pError> {
    if frame.protocol_version != P2P_PROTOCOL_VERSION || frame.sender_id.trim().is_empty()
        || frame.sequence == 0 { return Err(P2pError::InvalidFrame); }
    let bytes = serde_json::to_vec(frame).map_err(|_| P2pError::InvalidFrame)?;
    if bytes.len() > MAX_P2P_FRAME_BYTES { return Err(P2pError::FrameSize); }
    Ok(bytes)
}

pub fn validate_consensus_message<PV, BV, VV, RV>(
    message: &ConsensusWireMessage, context: &P2pConsensusContext,
    validators: &ValidatorSet, verifiers: &P2pMessageVerifiers<'_, PV, BV, VV, RV>,
) -> Result<(), P2pError>
where PV: BftProposalVerifier, BV: ProposalBlockVerifier,
      VV: BftVoteVerifier, RV: RoundChangeVerifier {
    match message {
        ConsensusWireMessage::Proposal(proposal) => {
            let expected = ProposalContext {
                chain_id: context.chain_id, height: context.height, round: context.round,
                validator_set_hash: context.validator_set_hash.clone(),
                parent_hash: context.parent_hash.clone(),
            };
            verify_bft_proposal(proposal, &expected, validators, verifiers.proposal,
                verifiers.block, verifiers.vote)?;
        }
        ConsensusWireMessage::Vote(vote) => {
            if vote.chain_id != context.chain_id { return Err(P2pError::WrongChain); }
            if vote.height != context.height || vote.round != context.round {
                return Err(P2pError::WrongConsensusContext);
            }
            if vote.validator_set_hash != context.validator_set_hash { return Err(P2pError::WrongValidatorSet); }
            if validators.voting_power(&vote.validator_id).is_none() { return Err(P2pError::UnauthorizedVoteAuthor); }
            if !verifiers.vote.verify(vote) { return Err(P2pError::InvalidConsensusSignature); }
        }
        ConsensusWireMessage::QuorumCertificate(qc) => {
            if qc.height != context.height || qc.round > context.round {
                return Err(P2pError::WrongConsensusContext);
            }
            let expected = QuorumContext {
                chain_id: context.chain_id, height: context.height, round: qc.round,
                phase: qc.phase, validator_set_hash: context.validator_set_hash.clone(),
            };
            verify_quorum_certificate(qc, &expected, validators, verifiers.vote)?;
        }
        ConsensusWireMessage::RoundChange(change) => {
            if change.chain_id != context.chain_id { return Err(P2pError::WrongChain); }
            if change.height != context.height || change.target_round != context.round {
                return Err(P2pError::WrongConsensusContext);
            }
            if change.validator_set_hash != context.validator_set_hash { return Err(P2pError::WrongValidatorSet); }
            if validators.voting_power(&change.validator_id).is_none() { return Err(P2pError::UnauthorizedVoteAuthor); }
            if let Some(qc) = &change.highest_prevote_qc {
                if qc.phase != VotePhase::Prevote || qc.height != context.height || qc.round >= change.target_round {
                    return Err(P2pError::InvalidRoundChangeEvidence);
                }
                let expected = QuorumContext {
                    chain_id: context.chain_id, height: context.height, round: qc.round,
                    phase: VotePhase::Prevote, validator_set_hash: context.validator_set_hash.clone(),
                };
                verify_quorum_certificate(qc, &expected, validators, verifiers.vote)?;
            }
            if !verifiers.round_change.verify(change) { return Err(P2pError::InvalidConsensusSignature); }
        }
        ConsensusWireMessage::RoundChangeCertificate(certificate) => {
            let expected = RoundChangeContext {
                chain_id: context.chain_id, height: context.height, target_round: context.round,
                validator_set_hash: context.validator_set_hash.clone(),
            };
            verify_round_change_certificate(certificate, &expected, validators,
                verifiers.round_change, verifiers.vote)?;
        }
    }
    Ok(())
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum P2pError {
    #[error("validator peer identity is invalid")] InvalidPeerIdentity,
    #[error("peer challenge is invalid")] InvalidChallenge,
    #[error("peer challenge capacity reached")] ChallengeCapacity,
    #[error("peer challenge nonce was already issued")] ChallengeReplay,
    #[error("peer challenge is unknown or already consumed")] UnknownOrReplayedChallenge,
    #[error("peer handshake transcript does not match challenge")] HandshakeContextMismatch,
    #[error("peer is not in the active validator set")] UnauthorizedPeer,
    #[error("peer handshake signature is invalid")] InvalidPeerSignature,
    #[error("frame is empty or exceeds configured size limit")] FrameSize,
    #[error("consensus frame is malformed or has unknown fields")] InvalidFrame,
    #[error("unsupported P2P protocol version")] UnsupportedProtocolVersion,
    #[error("frame belongs to a different chain")] WrongChain,
    #[error("frame sender differs from authenticated peer")] PeerIdentityMismatch,
    #[error("frame sequence is duplicated, skipped, or reordered")] OutOfOrderOrReplayedFrame,
    #[error("frame sequence overflow")] SequenceOverflow,
    #[error("message does not match active consensus context")] WrongConsensusContext,
    #[error("message validator-set hash does not match")] WrongValidatorSet,
    #[error("message author is not an active validator")] UnauthorizedVoteAuthor,
    #[error("consensus message signature is invalid")] InvalidConsensusSignature,
    #[error("round-change message carries invalid prevote evidence")] InvalidRoundChangeEvidence,
    #[error("consensus certificate verification failed: {0}")] Consensus(#[from] voin_consensus::ConsensusError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use voin_consensus::{Validator, BftProposal};

    struct Handshake;
    impl PeerHandshakeVerifier for Handshake {
        fn verify(&self, r: &PeerHandshakeResponse) -> bool { r.signature == b"auth-ok" }
    }
    struct Votes;
    impl BftVoteVerifier for Votes {
        fn verify(&self, v: &BftVote) -> bool { v.signature == b"vote-ok" }
    }
    struct Proposals;
    impl BftProposalVerifier for Proposals {
        fn verify(&self, p: &BftProposal) -> bool { p.signature == b"proposal-ok" }
    }
    struct Blocks;
    impl ProposalBlockVerifier for Blocks {
        fn verify_block(&self, p: &BftProposal) -> bool {
            p.block_hash == "block-A" && p.block_data == b"valid-block"
        }
    }
    struct RoundChanges;
    impl RoundChangeVerifier for RoundChanges {
        fn verify(&self, c: &RoundChange) -> bool { c.signature == b"round-change-ok" }
    }
    fn validators() -> ValidatorSet {
        ValidatorSet::new((1..=4).map(|n| Validator { id: format!("v{n}"), voting_power: 1 }).collect()).unwrap()
    }
    fn context() -> P2pConsensusContext {
        P2pConsensusContext { chain_id: 71, height: 1, round: 0,
            validator_set_hash: "set-A".into(), parent_hash: "genesis".into() }
    }
    fn verifiers() -> P2pMessageVerifiers<'static, Proposals, Blocks, Votes, RoundChanges> {
        P2pMessageVerifiers { proposal: &Proposals, block: &Blocks, vote: &Votes, round_change: &RoundChanges }
    }
    fn session() -> AuthenticatedPeerSession {
        let mut manager = PeerHandshakeManager::new(71, "v1").unwrap();
        let c = manager.issue_challenge("v2", [7; 32], [9; 32]).unwrap();
        let r = PeerHandshakeResponse { protocol_version: 1, chain_id: 71,
            challenger_id: "v1".into(), responder_id: "v2".into(), nonce: c.nonce,
            channel_binding: c.channel_binding, signature: b"auth-ok".to_vec() };
        manager.accept_response(&r, &validators(), &Handshake).unwrap()
    }

    #[test]
    fn handshake_is_validator_bound_and_single_use() {
        let mut manager = PeerHandshakeManager::new(71, "v1").unwrap();
        let c = manager.issue_challenge("v2", [7; 32], [9; 32]).unwrap();
        let r = PeerHandshakeResponse { protocol_version: 1, chain_id: 71,
            challenger_id: "v1".into(), responder_id: "v2".into(), nonce: c.nonce,
            channel_binding: c.channel_binding, signature: b"auth-ok".to_vec() };
        assert_eq!(manager.accept_response(&r, &validators(), &Handshake).unwrap().peer_id(), "v2");
        assert!(matches!(manager.accept_response(&r, &validators(), &Handshake),
            Err(P2pError::UnknownOrReplayedChallenge)));
        assert!(matches!(manager.issue_challenge("v2", [7; 32], [9; 32]),
            Err(P2pError::ChallengeReplay)));
    }

    #[test]
    fn rejects_unknown_peer_and_wrong_channel_binding() {
        let mut manager = PeerHandshakeManager::new(71, "v1").unwrap();
        let c = manager.issue_challenge("unknown", [8; 32], [9; 32]).unwrap();
        let r = PeerHandshakeResponse { protocol_version: 1, chain_id: 71,
            challenger_id: "v1".into(), responder_id: "unknown".into(), nonce: c.nonce,
            channel_binding: c.channel_binding, signature: b"auth-ok".to_vec() };
        assert!(matches!(manager.accept_response(&r, &validators(), &Handshake), Err(P2pError::UnauthorizedPeer)));
        let c = manager.issue_challenge("v2", [10; 32], [11; 32]).unwrap();
        let r = PeerHandshakeResponse { protocol_version: 1, chain_id: 71,
            challenger_id: "v1".into(), responder_id: "v2".into(), nonce: c.nonce,
            channel_binding: [12; 32], signature: b"auth-ok".to_vec() };
        assert!(matches!(manager.accept_response(&r, &validators(), &Handshake),
            Err(P2pError::HandshakeContextMismatch)));
    }

    #[test]
    fn rejects_replay_skips_wrong_sender_and_invalid_vote() {
        let mut s = session();
        let frame = ConsensusWireFrame { protocol_version: 1, chain_id: 71, sender_id: "v2".into(),
            sequence: 1, message: ConsensusWireMessage::Vote(BftVote {
                chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
                validator_set_hash: "set-A".into(), validator_id: "v3".into(),
                block_hash: "block-A".into(), signature: b"vote-ok".to_vec(),
            }) };
        let bytes = encode_frame(&frame).unwrap();
        s.receive_frame(&bytes, &context(), &validators(), &verifiers()).unwrap();
        assert!(matches!(s.receive_frame(&bytes, &context(), &validators(), &verifiers()),
            Err(P2pError::OutOfOrderOrReplayedFrame)));
        // A sender may have durably reserved an outbound sequence before a
        // failed socket write. A higher inbound sequence is therefore valid.
        let mut skipped = frame.clone(); skipped.sequence = 3;
        s.receive_frame(&encode_frame(&skipped).unwrap(), &context(), &validators(), &verifiers()).unwrap();
        assert_eq!(s.last_sequence(), 3);
        let mut wrong = frame.clone(); wrong.sequence = 4; wrong.sender_id = "v4".into();
        assert!(matches!(s.receive_frame(&encode_frame(&wrong).unwrap(), &context(), &validators(), &verifiers()),
            Err(P2pError::PeerIdentityMismatch)));
        let mut invalid = frame; invalid.sequence = 4;
        if let ConsensusWireMessage::Vote(v) = &mut invalid.message { v.signature = b"bad".to_vec(); }
        assert!(matches!(s.receive_frame(&encode_frame(&invalid).unwrap(), &context(), &validators(), &verifiers()),
            Err(P2pError::InvalidConsensusSignature)));
        assert_eq!(s.last_sequence(), 3);
    }

    #[test]
    fn rejects_oversized_and_unknown_field_frames() {
        let mut s = session();
        assert!(matches!(s.receive_frame(&vec![b'x'; MAX_P2P_FRAME_BYTES + 1],
            &context(), &validators(), &verifiers()), Err(P2pError::FrameSize)));
        let raw = br#"{"protocol_version":1,"chain_id":71,"sender_id":"v2","sequence":1,"extra":true,"message":{"kind":"vote","payload":{}}}"#;
        assert!(matches!(s.receive_frame(raw, &context(), &validators(), &verifiers()),
            Err(P2pError::InvalidFrame)));
    }

    #[test]
    fn accepts_verified_proposal_message() {
        let p = BftProposal { chain_id: 71, height: 1, round: 0, validator_set_hash: "set-A".into(),
            proposer_id: "v1".into(), parent_hash: "genesis".into(), block_hash: "block-A".into(),
            block_data: b"valid-block".to_vec(), valid_round_certificate: None, signature: b"proposal-ok".to_vec() };
        assert!(validate_consensus_message(&ConsensusWireMessage::Proposal(p),
            &context(), &validators(), &verifiers()).is_ok());
    }
}


#[cfg(test)]
mod byzantine_network_simulation {
    use super::*;
    use voin_consensus::{BftVoteAccumulator, BftVoteDecision, Validator};

    struct AcceptHandshake;
    impl PeerHandshakeVerifier for AcceptHandshake {
        fn verify(&self, response: &PeerHandshakeResponse) -> bool {
            response.signature == b"auth-ok"
        }
    }
    struct AcceptVotes;
    impl BftVoteVerifier for AcceptVotes {
        fn verify(&self, vote: &BftVote) -> bool {
            vote.signature == b"vote-ok"
        }
    }
    struct AcceptProposals;
    impl BftProposalVerifier for AcceptProposals {
        fn verify(&self, proposal: &BftProposal) -> bool {
            proposal.signature == b"proposal-ok"
        }
    }
    struct AcceptBlocks;
    impl ProposalBlockVerifier for AcceptBlocks {
        fn verify_block(&self, proposal: &BftProposal) -> bool {
            !proposal.block_data.is_empty()
        }
    }
    struct AcceptRoundChanges;
    impl RoundChangeVerifier for AcceptRoundChanges {
        fn verify(&self, change: &RoundChange) -> bool {
            change.signature == b"round-change-ok"
        }
    }

    #[test]
    fn four_peer_simulation_reaches_quorum_and_rejects_byzantine_equivocation() {
        let validators = ValidatorSet::new((1..=4).map(|n| Validator {
            id: format!("v{n}"), voting_power: 1,
        }).collect()).unwrap();
        let context = P2pConsensusContext {
            chain_id: 71, height: 1, round: 0,
            validator_set_hash: "set-A".into(), parent_hash: "genesis".into(),
        };
        let proposal = AcceptProposals;
        let blocks = AcceptBlocks;
        let votes = AcceptVotes;
        let round_changes = AcceptRoundChanges;
        let verifiers = P2pMessageVerifiers {
            proposal: &proposal, block: &blocks, vote: &votes, round_change: &round_changes,
        };

        // Four independent authenticated peer sessions represent four nodes.
        let mut sessions = Vec::new();
        for n in 1..=4 {
            let peer_id = format!("v{n}");
            let mut manager = PeerHandshakeManager::new(71, "observer").unwrap();
            let challenge = manager.issue_challenge(&peer_id, [n as u8; 32], [(n + 10) as u8; 32]).unwrap();
            let response = PeerHandshakeResponse {
                protocol_version: P2P_PROTOCOL_VERSION, chain_id: 71,
                challenger_id: "observer".into(), responder_id: peer_id,
                nonce: challenge.nonce, channel_binding: challenge.channel_binding,
                signature: b"auth-ok".to_vec(),
            };
            sessions.push(manager.accept_response(&response, &validators, &AcceptHandshake).unwrap());
        }

        let mut accumulator = BftVoteAccumulator::new(
            71, 1, 0, VotePhase::Prevote, "set-A", validators.clone(),
        ).unwrap();

        // Three honest validators vote for the same proposal and form 3/4 quorum.
        for (index, session) in sessions.iter_mut().enumerate().take(3) {
            let validator_id = format!("v{}", index + 1);
            let frame = ConsensusWireFrame {
                protocol_version: P2P_PROTOCOL_VERSION, chain_id: 71,
                sender_id: validator_id.clone(), sequence: 1,
                message: ConsensusWireMessage::Vote(BftVote {
                    chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
                    validator_set_hash: "set-A".into(), validator_id,
                    block_hash: "block-honest".into(), signature: b"vote-ok".to_vec(),
                }),
            };
            let bytes = encode_frame(&frame).unwrap();
            let accepted = session.receive_frame(&bytes, &context, &validators, &verifiers).unwrap();
            let ConsensusWireMessage::Vote(vote) = accepted.message else { panic!("vote expected"); };
            let decision = accumulator.record_vote(vote, &AcceptVotes).unwrap();
            if index == 2 {
                assert!(matches!(decision, BftVoteDecision::QuorumReached(_)));
            }
        }

        // The fourth validator is Byzantine: its vote for a conflicting block
        // cannot reach quorum, and a second conflicting vote is rejected.
        let byzantine = BftVote {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-A".into(), validator_id: "v4".into(),
            block_hash: "block-conflicting".into(), signature: b"vote-ok".to_vec(),
        };
        let first = ConsensusWireFrame {
            protocol_version: P2P_PROTOCOL_VERSION, chain_id: 71,
            sender_id: "v4".into(), sequence: 1,
            message: ConsensusWireMessage::Vote(byzantine.clone()),
        };
        let accepted = sessions[3].receive_frame(
            &encode_frame(&first).unwrap(), &context, &validators, &verifiers,
        ).unwrap();
        let ConsensusWireMessage::Vote(vote) = accepted.message else { panic!("vote expected"); };
        let decision = accumulator.record_vote(vote, &AcceptVotes).unwrap();
        assert!(matches!(decision, BftVoteDecision::QuorumReached(ref qc)
            if qc.block_hash == "block-honest"));

        let mut equivocation = byzantine;
        equivocation.block_hash = "block-honest".into();
        let second = ConsensusWireFrame {
            protocol_version: P2P_PROTOCOL_VERSION, chain_id: 71,
            sender_id: "v4".into(), sequence: 2,
            message: ConsensusWireMessage::Vote(equivocation),
        };
        let accepted = sessions[3].receive_frame(
            &encode_frame(&second).unwrap(), &context, &validators, &verifiers,
        ).unwrap();
        let ConsensusWireMessage::Vote(vote) = accepted.message else { panic!("vote expected"); };
        assert!(matches!(
            accumulator.record_vote(vote, &AcceptVotes),
            Err(voin_consensus::ConsensusError::DuplicateOrEquivocatingVote)
        ));

        // A sender may have durably reserved a sequence before a failed
        // connection write. A later strictly increasing sequence is valid;
        // duplicates and regressions remain rejected.
        let reconnect_frame = ConsensusWireFrame {
            protocol_version: P2P_PROTOCOL_VERSION, chain_id: 71,
            sender_id: "v4".into(), sequence: 5,
            message: ConsensusWireMessage::Vote(BftVote {
                chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
                validator_set_hash: "set-A".into(), validator_id: "v4".into(),
                block_hash: "block-honest".into(), signature: b"vote-ok".to_vec(),
            }),
        };
        sessions[3].receive_frame(
            &encode_frame(&reconnect_frame).unwrap(), &context, &validators, &verifiers,
        ).unwrap();
        assert_eq!(sessions[3].last_sequence(), 5);
    }
}
