use voin_consensus::{ConsensusRound, RoundDecision, Validator, ValidatorSet, Vote, VotePhase, VoteVerifier};

struct LocalVerifier;
impl VoteVerifier for LocalVerifier {
    fn verify(&self, vote: &Vote) -> bool { vote.signature == b"local-test-only".to_vec() }
}

#[test]
fn four_node_local_testnet_reaches_weighted_commit_quorum() {
    let set = ValidatorSet::new((1..=4).map(|n| Validator {
        id: format!("validator-{n}"), voting_power: 1
    }).collect()).unwrap();
    let mut round = ConsensusRound::new(71, 1, 0, set).unwrap();
    for n in 1..=3 {
        let vote = Vote {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Precommit,
            validator_id: format!("validator-{n}"), block_hash: "local-block-1".into(),
            signature: b"local-test-only".to_vec(),
        };
        round.record_vote(vote, &LocalVerifier).unwrap();
    }
    assert_eq!(round.decision(), RoundDecision::Committed("local-block-1".into()));
}
