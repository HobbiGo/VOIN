//! Deterministic network-schedule simulation for validator partitions and delayed delivery.
//! This is an in-process protocol simulation, not a live socket/transport test.

use voin_consensus::{
    BftVote, BftVoteAccumulator, BftVoteDecision, BftVoteVerifier, Validator, ValidatorSet, VotePhase,
};
use voin_node::p2p::{
    encode_frame, AuthenticatedPeerSession, ConsensusWireFrame, ConsensusWireMessage,
    P2pConsensusContext, P2pMessageVerifiers, PeerHandshakeManager, PeerHandshakeResponse,
    PeerHandshakeVerifier, PeerHandshakeChallenge,
};
use voin_consensus::{BftProposal, BftProposalVerifier, ProposalBlockVerifier, RoundChange, RoundChangeVerifier};

struct AcceptHandshake;
impl PeerHandshakeVerifier for AcceptHandshake {
    fn verify(&self, response: &PeerHandshakeResponse) -> bool { response.signature == b"valid" }
}
struct AcceptVotes;
impl BftVoteVerifier for AcceptVotes {
    fn verify(&self, vote: &BftVote) -> bool { vote.signature == b"valid" }
}
struct AcceptProposals;
impl BftProposalVerifier for AcceptProposals {
    fn verify(&self, proposal: &BftProposal) -> bool { proposal.signature == b"valid" }
}
struct AcceptBlocks;
impl ProposalBlockVerifier for AcceptBlocks {
    fn verify_block(&self, _proposal: &BftProposal) -> bool { true }
}
struct AcceptRoundChanges;
impl RoundChangeVerifier for AcceptRoundChanges {
    fn verify(&self, change: &RoundChange) -> bool { change.signature == b"valid" }
}

fn validators() -> ValidatorSet {
    ValidatorSet::new((1..=4).map(|n| Validator {
        id: format!("v{n}"), voting_power: 1,
    }).collect()).unwrap()
}

fn peer_session(peer_id: &str) -> AuthenticatedPeerSession {
    let mut manager = PeerHandshakeManager::new(71, "v4").unwrap();
    let nonce_byte = peer_id.as_bytes()[1];
    let challenge: PeerHandshakeChallenge = manager
        .issue_challenge(peer_id, [nonce_byte; 32], [9; 32]).unwrap();
    let response = PeerHandshakeResponse {
        protocol_version: challenge.protocol_version,
        chain_id: challenge.chain_id,
        challenger_id: challenge.challenger_id.clone(),
        responder_id: challenge.responder_id.clone(),
        nonce: challenge.nonce,
        channel_binding: challenge.channel_binding,
        signature: b"valid".to_vec(),
    };
    manager.accept_response(&response, &validators(), &AcceptHandshake).unwrap()
}

fn context() -> P2pConsensusContext {
    P2pConsensusContext {
        chain_id: 71, height: 1, round: 0,
        validator_set_hash: "set-A".into(), parent_hash: "genesis".into(),
    }
}

fn vote(validator_id: &str, block_hash: &str) -> BftVote {
    BftVote {
        chain_id: 71, height: 1, round: 0, phase: VotePhase::Prevote,
        validator_set_hash: "set-A".into(), validator_id: validator_id.into(),
        block_hash: block_hash.into(), signature: b"valid".to_vec(),
    }
}

fn frame(sender_id: &str, sequence: u64, vote: BftVote) -> Vec<u8> {
    encode_frame(&ConsensusWireFrame {
        protocol_version: 1, chain_id: 71, sender_id: sender_id.into(), sequence,
        message: ConsensusWireMessage::Vote(vote),
    }).unwrap()
}

#[test]
fn partition_delayed_delivery_and_byzantine_equivocation_do_not_break_quorum() {
    let validators = validators();
    let ctx = context();
    let verifiers = P2pMessageVerifiers {
        proposal: &AcceptProposals,
        block: &AcceptBlocks,
        vote: &AcceptVotes,
        round_change: &AcceptRoundChanges,
    };
    let mut sessions = [
        peer_session("v1"), peer_session("v2"), peer_session("v3"),
    ];
    let mut accumulator = BftVoteAccumulator::new(
        71, 1, 0, VotePhase::Prevote, "set-A", validators.clone(),
    ).unwrap();

    // A network partition delays v3. Only v1 and v2 can currently be delivered.
    let delayed_v3 = frame("v3", 1, vote("v3", "block-honest"));
    for (index, peer) in ["v1", "v2"].iter().enumerate() {
        let bytes = frame(peer, 1, vote(peer, "block-honest"));
        let received = sessions[index]
            .receive_frame(&bytes, &ctx, &validators, &verifiers).unwrap();
        let ConsensusWireMessage::Vote(received_vote) = received.message else { panic!("expected vote"); };
        assert_eq!(accumulator.record_vote(received_vote, &AcceptVotes).unwrap(), BftVoteDecision::Pending);
    }

    // The third honest vote arrives after the partition heals and reaches quorum.
    let received = sessions[2]
        .receive_frame(&delayed_v3, &ctx, &validators, &verifiers).unwrap();
    let ConsensusWireMessage::Vote(received_vote) = received.message else { panic!("expected vote"); };
    let decision = accumulator.record_vote(received_vote, &AcceptVotes).unwrap();
    let BftVoteDecision::QuorumReached(qc) = decision else { panic!("expected quorum"); };
    assert_eq!(qc.block_hash, "block-honest");
    assert_eq!(qc.votes.len(), 3);

    // Replayed network frames are rejected before reaching consensus aggregation.
    assert!(sessions[0]
        .receive_frame(&frame("v1", 1, vote("v1", "block-honest")), &ctx, &validators, &verifiers)
        .is_err());

    // A Byzantine peer can send a later, conflicting vote, but cannot count twice.
    let conflicting = sessions[2]
        .receive_frame(&frame("v3", 2, vote("v3", "block-conflict")), &ctx, &validators, &verifiers)
        .unwrap();
    let ConsensusWireMessage::Vote(conflicting_vote) = conflicting.message else { panic!("expected vote"); };
    assert!(accumulator.record_vote(conflicting_vote, &AcceptVotes).is_err());
}
