//! Parent harness: launches four independent child validator processes.
//! All signatures and validator identities are development-only test fixtures.

use std::{path::PathBuf, process::{Command, Stdio}, time::{SystemTime, UNIX_EPOCH}};

use voin_consensus::{BftVote, QuorumCertificate, VotePhase};
use voin_core::{Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, PROTOCOL_VERSION};

const CHAIN_ID: u64 = 71;
const VALIDATOR_SET_HASH: &str = "voin-dev-four-process-set-v1";
const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
fn test_signature_for(validator_id: &str) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"VOIN:DEV-ONLY-TEST-SIGNATURE:v1\\0");
    hash.update(b"public-test-fixture-key:");
    hash.update(validator_id.as_bytes());
    hash.finalize().to_vec()
}

fn build_block() -> Block {
    let state = StateMachine::from_genesis(
        ExecutionConfig::new(ChainConfig::new(CHAIN_ID), 2, 1_000),
        vec![("alice".to_owned(), 100), ("bob".to_owned(), 10)],
    ).unwrap();
    let mut block = Block {
        header: BlockHeader {
            chain_id: CHAIN_ID,
            protocol_version: PROTOCOL_VERSION,
            height: 1,
            parent_hash: GENESIS_HASH.to_owned(),
            timestamp_ms: 2,
            proposer: "validator-1".to_owned(),
            transactions_root: String::new(),
            state_root: state.state_root(),
        },
        transactions: Vec::new(),
    };
    block.header.transactions_root = block.transactions_root().unwrap();
    block
}

fn commit_qc(block_hash: &str) -> QuorumCertificate {
    QuorumCertificate {
        chain_id: CHAIN_ID,
        height: 1,
        round: 0,
        phase: VotePhase::Precommit,
        validator_set_hash: VALIDATOR_SET_HASH.to_owned(),
        block_hash: block_hash.to_owned(),
        votes: (1..=3).map(|n| BftVote {
            chain_id: CHAIN_ID,
            height: 1,
            round: 0,
            phase: VotePhase::Precommit,
            validator_set_hash: VALIDATOR_SET_HASH.to_owned(),
            validator_id: format!("validator-{n}"),
            block_hash: block_hash.to_owned(),
            signature: test_signature_for(&format!("validator-{n}")),
        }).collect(),
    }
}

fn unique_root() -> PathBuf {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("voin-four-process-harness-{}-{nonce}", std::process::id()))
}

#[test]
fn four_independent_processes_persist_and_reopen_the_same_commit() {
    let root = unique_root();
    std::fs::create_dir_all(&root).unwrap();
    let block = build_block();
    let block_hash = block.hash().unwrap();
    let qc_json = serde_json::to_string(&commit_qc(&block_hash)).unwrap();
    let child = env!("CARGO_BIN_EXE_voin-validator-test-child");
    // Spawn every validator before waiting so four OS processes overlap in time.
    let mut children = Vec::new();
    for n in 1..=4 {
        let validator_id = format!("validator-{n}");
        let data_dir = root.join(&validator_id);
        let child_process = Command::new(child)
            .arg("--validator-id").arg(&validator_id)
            .arg("--data-dir").arg(&data_dir)
            .arg("--qc-json").arg(&qc_json)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("failed to spawn {validator_id}: {error}"));
        children.push((validator_id, child_process));
    }

    let mut proofs = Vec::new();
    for (validator_id, child_process) in children {
        let output = child_process.wait_with_output()
            .unwrap_or_else(|error| panic!("failed waiting for {validator_id}: {error}"));
        assert!(
            output.status.success(),
            "{validator_id} failed. stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        let proof: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{validator_id} emitted invalid proof JSON: {error}"));
        assert_eq!(proof["validator_id"], validator_id);
        assert_eq!(proof["height"], 1);
        assert_eq!(proof["safety_height"], 2);
        assert_eq!(proof["block_hash"], block_hash);
        assert_eq!(proof["checkpoint_reopened"], true);
        proofs.push(proof);
    }

    assert_eq!(proofs.len(), 4);
    let expected_state_root = proofs[0]["state_root"].clone();
    let expected_commit_digest = proofs[0]["commit_certificate_digest"].clone();
    for proof in &proofs {
        assert_eq!(proof["block_hash"], block_hash);
        assert_eq!(proof["state_root"], expected_state_root);
        assert_eq!(proof["commit_certificate_digest"], expected_commit_digest);
    }
    let distinct_ids: std::collections::BTreeSet<_> = proofs.iter()
        .map(|proof| proof["validator_id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(distinct_ids.len(), 4, "each process must have a unique validator identity");

    std::fs::remove_dir_all(root).unwrap();
}
