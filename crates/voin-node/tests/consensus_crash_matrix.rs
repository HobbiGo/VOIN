//! Crash-boundary matrix for the ordered evidence -> block/state -> safety-height commit path.

use std::{collections::BTreeMap, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

use voin_consensus::{BftVote, BftVoteVerifier, QuorumCertificate, Validator, ValidatorSet, VotePhase};
use voin_core::{Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, Transaction, PROTOCOL_VERSION};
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

fn path(label: &str) -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("voin-crash-matrix-{label}-{}-{nonce}", std::process::id()))
}
fn validators() -> ValidatorSet {
    ValidatorSet::new((1..=4).map(|n| Validator { id: format!("v{n}"), voting_power: 1 }).collect()).unwrap()
}
fn commit_qc(hash: &str) -> QuorumCertificate {
    QuorumCertificate {
        chain_id: 71, height: 1, round: 0, phase: VotePhase::Precommit,
        validator_set_hash: "set-A".into(), block_hash: hash.into(),
        votes: (1..=3).map(|n| BftVote {
            chain_id: 71, height: 1, round: 0, phase: VotePhase::Precommit,
            validator_set_hash: "set-A".into(), validator_id: format!("v{n}"),
            block_hash: hash.into(), signature: b"valid".to_vec(),
        }).collect(),
    }
}
fn build_block(execution: &ExecutionConfig, allocations: &[(String, u64)], genesis: &str) -> (Block, String) {
    let mut expected = StateMachine::from_genesis(execution.clone(), allocations.to_vec()).unwrap();
    let tx = Transaction {
        chain_id: 71, sender: "alice".into(), recipient: "bob".into(),
        amount: 25, fee: 2, nonce: 1, data: BTreeMap::new(),
    };
    let transition = expected.apply_block(std::slice::from_ref(&tx), None).unwrap();
    let mut block = Block {
        header: BlockHeader {
            chain_id: 71, protocol_version: PROTOCOL_VERSION, height: 1,
            parent_hash: genesis.into(), timestamp_ms: 10, proposer: "v1".into(),
            transactions_root: String::new(), state_root: transition.state_root,
        },
        transactions: vec![tx],
    };
    block.header.transactions_root = block.transactions_root().unwrap();
    let hash = block.hash().unwrap();
    (block, hash)
}

#[test]
fn recovery_is_safe_before_block_append_idempotent_after_commit_and_durable_after_restart() {
    let genesis = "0000000000000000000000000000000000000000000000000000000000000000";
    let execution = ExecutionConfig::new(ChainConfig::new(71), 2, 1_000);
    let allocations = vec![("alice".to_owned(), 100), ("bob".to_owned(), 10)];
    let (block, block_hash) = build_block(&execution, &allocations, genesis);
    let qc = commit_qc(&block_hash);
    let safety_path = path("safety");
    let evidence_path = path("evidence");
    let ledger_path = path("ledger.jsonl");

    let mut safety = PersistentSafetyStore::open(&safety_path, 71, "v1", "set-A").unwrap();
    let mut evidence = ConsensusEvidenceStore::open(&evidence_path, 71).unwrap();
    let mut ledger = NodeLedger::open(
        &ledger_path, execution.clone(), allocations.clone(), genesis, 1,
    ).unwrap();

    // Crash point A: evidence is durable, but no block/state has been appended.
    evidence.record_verified_commit_qc(qc.clone()).unwrap();
    assert_eq!(
        PersistentBftRuntime::recover_commit_gap(
            &mut safety, &evidence, &ledger, &validators(), "set-A", &AcceptVotes,
        ).unwrap(),
        None,
    );
    assert_eq!(safety.height(), 1);
    assert_eq!(ledger.height(), 0);

    // Crash point B: block/state and QC are durable, safety height is not yet advanced.
    ledger.append_block(block).unwrap();
    let recovered = PersistentBftRuntime::recover_commit_gap(
        &mut safety, &evidence, &ledger, &validators(), "set-A", &AcceptVotes,
    ).unwrap();
    assert_eq!(recovered.as_deref(), Some(block_hash.as_str()));
    assert_eq!(safety.height(), 2);
    assert_eq!(ledger.height(), 1);
    assert_eq!(ledger.last_hash(), block_hash);
    let committed_root = ledger.state().state_root();
    // Snapshot checkpoint is an additional durable boundary after the commit.
    ledger.checkpoint().unwrap();

    // Crash point C: safety transition already persisted. Recovery is idempotent.
    assert_eq!(
        PersistentBftRuntime::recover_commit_gap(
            &mut safety, &evidence, &ledger, &validators(), "set-A", &AcceptVotes,
        ).unwrap(),
        None,
    );

    drop(ledger);
    drop(evidence);
    drop(safety);

    // A fresh process reopens all stores and observes the same committed state.
    let mut safety = PersistentSafetyStore::open(&safety_path, 71, "v1", "set-A").unwrap();
    let evidence = ConsensusEvidenceStore::open(&evidence_path, 71).unwrap();
    let ledger = NodeLedger::open(&ledger_path, execution, allocations, genesis, 1).unwrap();
    assert_eq!(safety.height(), 2);
    assert_eq!(ledger.height(), 1);
    assert_eq!(ledger.last_hash(), block_hash);
    assert_eq!(ledger.state().state_root(), committed_root);
    assert_eq!(
        PersistentBftRuntime::recover_commit_gap(
            &mut safety, &evidence, &ledger, &validators(), "set-A", &AcceptVotes,
        ).unwrap(),
        None,
    );

    drop(ledger);
    drop(evidence);
    drop(safety);
    for file in [&safety_path, &evidence_path, &ledger_path] {
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_file(file.with_extension("lock"));
    }
    let _ = std::fs::remove_file(ledger_path.with_extension("snapshot.json"));
}
