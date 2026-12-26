//! Multi-node crash-recovery simulation for independent validator storage domains.

use std::{collections::BTreeMap, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

use voin_consensus::{
    BftVote, BftVoteVerifier, QuorumCertificate, Validator, ValidatorSet, VotePhase,
};
use voin_core::{
    Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, Transaction, PROTOCOL_VERSION,
};
use voin_node::{
    consensus_evidence::ConsensusEvidenceStore,
    consensus_runtime::PersistentBftRuntime,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
};

struct AcceptVotes;
impl BftVoteVerifier for AcceptVotes {
    fn verify(&self, vote: &BftVote) -> bool { vote.signature == b"valid" }
}

fn unique_path(label: &str) -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("voin-multi-node-{label}-{}-{nonce}", std::process::id()))
}

fn validator_set() -> ValidatorSet {
    ValidatorSet::new((1..=4).map(|n| Validator {
        id: format!("v{n}"), voting_power: 1,
    }).collect()).unwrap()
}

fn commit_qc(block_hash: &str) -> QuorumCertificate {
    QuorumCertificate {
        chain_id: 71, height: 1, round: 0, phase: VotePhase::Precommit,
        validator_set_hash: "set-A".into(), block_hash: block_hash.into(),
        votes: (1..=3).map(|n| BftVote {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Precommit,
            validator_set_hash: "set-A".into(), validator_id: format!("v{n}"),
            block_hash: block_hash.into(), signature: b"valid".to_vec(),
        }).collect(),
    }
}

#[test]
fn two_independent_validator_nodes_recover_same_commit_after_crash_gap() {
    let genesis_hash = "0000000000000000000000000000000000000000000000000000000000000000";
    let execution = ExecutionConfig::new(ChainConfig::new(71), 2, 1_000);
    let allocations = vec![("alice".to_owned(), 100), ("bob".to_owned(), 10)];

    let mut expected = StateMachine::from_genesis(execution.clone(), allocations.clone()).unwrap();
    let tx = Transaction {
        chain_id: 71, sender: "alice".into(), recipient: "bob".into(),
        amount: 25, fee: 2, nonce: 1, data: BTreeMap::new(),
    };
    let transition = expected.apply_block(std::slice::from_ref(&tx), None).unwrap();
    let mut block = Block {
        header: BlockHeader {
            chain_id: 71, protocol_version: PROTOCOL_VERSION, height: 1,
            parent_hash: genesis_hash.into(), timestamp_ms: 10, proposer: "v1".into(),
            transactions_root: String::new(), state_root: transition.state_root,
        },
        transactions: vec![tx],
    };
    block.header.transactions_root = block.transactions_root().unwrap();
    let block_hash = block.hash().unwrap();
    let qc = commit_qc(&block_hash);
    let validators = validator_set();

    // Each node has independent durable safety, evidence, and ledger files.
    let mut safety_a = PersistentSafetyStore::open(&unique_path("safety-a"), 71, "v1", "set-A").unwrap();
    let evidence_a_path = unique_path("evidence-a");
    let mut evidence_a = ConsensusEvidenceStore::open(&evidence_a_path, 71).unwrap();
    let ledger_a_path = unique_path("ledger-a.jsonl");
    let mut ledger_a = NodeLedger::open(
        &ledger_a_path, execution.clone(), allocations.clone(), genesis_hash, 1,
    ).unwrap();

    let mut safety_b = PersistentSafetyStore::open(&unique_path("safety-b"), 71, "v2", "set-A").unwrap();
    let evidence_b_path = unique_path("evidence-b");
    let mut evidence_b = ConsensusEvidenceStore::open(&evidence_b_path, 71).unwrap();
    let ledger_b_path = unique_path("ledger-b.jsonl");
    let mut ledger_b = NodeLedger::open(
        &ledger_b_path, execution, allocations, genesis_hash, 1,
    ).unwrap();

    // Simulate both nodes fsyncing the block/state and QC, then crashing before
    // the separate safety-store height transition.
    ledger_a.append_block(block.clone()).unwrap();
    evidence_a.record_verified_commit_qc(qc.clone()).unwrap();
    ledger_b.append_block(block).unwrap();
    evidence_b.record_verified_commit_qc(qc).unwrap();

    let recovered_a = PersistentBftRuntime::recover_commit_gap(
        &mut safety_a, &evidence_a, &ledger_a, &validators, "set-A", &AcceptVotes,
    ).unwrap();
    let recovered_b = PersistentBftRuntime::recover_commit_gap(
        &mut safety_b, &evidence_b, &ledger_b, &validators, "set-A", &AcceptVotes,
    ).unwrap();

    assert_eq!(recovered_a.as_deref(), Some(block_hash.as_str()));
    assert_eq!(recovered_b.as_deref(), Some(block_hash.as_str()));
    assert_eq!(safety_a.height(), 2);
    assert_eq!(safety_b.height(), 2);
    assert_eq!(ledger_a.last_hash(), ledger_b.last_hash());
    assert_eq!(safety_a.last_committed_block_hash(), safety_b.last_committed_block_hash());
    assert_eq!(safety_a.last_commit_certificate_digest(), safety_b.last_commit_certificate_digest());

    drop(ledger_a);
    drop(ledger_b);
    drop(evidence_a);
    drop(evidence_b);
    drop(safety_a);
    drop(safety_b);
    let _ = std::fs::remove_file(evidence_a_path);
    let _ = std::fs::remove_file(evidence_b_path);
    let _ = std::fs::remove_file(ledger_a_path);
    let _ = std::fs::remove_file(ledger_b_path);
}
