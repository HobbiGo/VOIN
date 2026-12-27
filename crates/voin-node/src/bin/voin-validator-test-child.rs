//! Development-only child process for the four-process validator persistence harness.
//! Uses deterministic test signatures only. Never use this binary or verifier in production.

use std::{error::Error, path::PathBuf};

use voin_consensus::{
    verify_quorum_certificate, BftVote, BftVoteVerifier, QuorumContext, QuorumCertificate,
    Validator, ValidatorSet, VotePhase,
};
use voin_core::{Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, PROTOCOL_VERSION};
use voin_node::{
    consensus_evidence::ConsensusEvidenceStore,
    consensus_runtime::PersistentBftRuntime,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
};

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

struct DevelopmentOnlyTestVerifier;
impl BftVoteVerifier for DevelopmentOnlyTestVerifier {
    fn verify(&self, vote: &BftVote) -> bool {
        vote.signature == test_signature_for(&vote.validator_id)
            && (1..=4).any(|n| vote.validator_id == format!("validator-{n}"))
    }
}

fn validator_set() -> Result<ValidatorSet, Box<dyn Error>> {
    Ok(ValidatorSet::new((1..=4).map(|n| Validator {
        id: format!("validator-{n}"),
        voting_power: 1,
    }).collect())?)
}

fn build_block() -> Result<Block, Box<dyn Error>> {
    let execution = ExecutionConfig::new(ChainConfig::new(CHAIN_ID), 2, 1_000);
    let state = StateMachine::from_genesis(
        execution,
        vec![("alice".to_owned(), 100), ("bob".to_owned(), 10)],
    )?;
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
    block.header.transactions_root = block.transactions_root()?;
    Ok(block)
}

fn read_arg(args: &[String], name: &str) -> Result<String, Box<dyn Error>> {
    let index = args.iter().position(|arg| arg == name)
        .ok_or_else(|| format!("missing required argument {name}"))?;
    Ok(args.get(index + 1).ok_or_else(|| format!("missing value for {name}"))?.clone())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let validator_id = read_arg(&args, "--validator-id")?;
    if !(1..=4).any(|n| validator_id == format!("validator-{n}")) {
        return Err("validator identity is outside the fixed development set".into());
    }
    let data_dir = PathBuf::from(read_arg(&args, "--data-dir")?);
    let qc_json = read_arg(&args, "--qc-json")?;
    let qc: QuorumCertificate = serde_json::from_str(&qc_json)?;
    std::fs::create_dir_all(&data_dir)?;

    let block = build_block()?;
    let block_hash = block.hash()?;
    if qc.block_hash != block_hash {
        return Err("parent supplied a QC for a different block".into());
    }

    let execution = ExecutionConfig::new(ChainConfig::new(CHAIN_ID), 2, 1_000);
    let allocations = vec![("alice".to_owned(), 100), ("bob".to_owned(), 10)];
    let ledger_path = data_dir.join("blocks.jsonl");
    let safety_path = data_dir.join("safety.json");
    let evidence_path = data_dir.join("evidence.json");

    let mut ledger = NodeLedger::open(
        &ledger_path, execution.clone(), allocations.clone(), GENESIS_HASH, 1,
    )?;
    let mut safety = PersistentSafetyStore::open(
        &safety_path, CHAIN_ID, validator_id.clone(), VALIDATOR_SET_HASH,
    )?;
    let mut evidence = ConsensusEvidenceStore::open(&evidence_path, CHAIN_ID)?;

    // Development harness models a previously delivered QC. Every child process
    // verifies the full certificate context and quorum BEFORE any durable commit write.
    let validators = validator_set()?;
    let context = QuorumContext {
        chain_id: CHAIN_ID,
        height: 1,
        round: 0,
        phase: VotePhase::Precommit,
        validator_set_hash: VALIDATOR_SET_HASH.to_owned(),
    };
    verify_quorum_certificate(&qc, &context, &validators, &DevelopmentOnlyTestVerifier)?;
    ledger.append_block(block)?;
    evidence.record_verified_commit_qc(qc.clone())?;
    let recovered = PersistentBftRuntime::recover_commit_gap(
        &mut safety, &evidence, &ledger, &validators, VALIDATOR_SET_HASH,
        &DevelopmentOnlyTestVerifier,
    )?;
    if recovered.as_deref() != Some(block_hash.as_str()) {
        return Err("validator did not recover the expected committed block".into());
    }
    ledger.checkpoint()?;

    let state_root = ledger.state().state_root();
    let commit_digest = safety.last_commit_certificate_digest()
        .ok_or("missing durable commit certificate digest")?.to_owned();
    if safety.height() != 2 || safety.last_committed_block_hash() != Some(block_hash.as_str()) {
        return Err("durable safety state does not match the committed block".into());
    }

    drop(ledger);
    drop(safety);
    drop(evidence);

    // Reopen all independent stores before emitting a commit proof.
    let reopened_ledger = NodeLedger::open(
        &ledger_path, execution, allocations, GENESIS_HASH, 1,
    )?;
    let reopened_safety = PersistentSafetyStore::open(
        &safety_path, CHAIN_ID, validator_id.clone(), VALIDATOR_SET_HASH,
    )?;
    let reopened_evidence = ConsensusEvidenceStore::open(&evidence_path, CHAIN_ID)?;
    if reopened_ledger.height() != 1
        || reopened_ledger.last_hash() != block_hash
        || reopened_ledger.state().state_root() != state_root
        || reopened_safety.height() != 2
        || reopened_safety.last_committed_block_hash() != Some(block_hash.as_str())
        || reopened_safety.last_commit_certificate_digest() != Some(commit_digest.as_str())
        || reopened_evidence.find_commit_qc(1, &block_hash).is_none()
    {
        return Err("reopened validator stores failed commit consistency checks".into());
    }

    println!("{}", serde_json::json!({
        "validator_id": validator_id,
        "height": reopened_safety.height() - 1,
        "safety_height": reopened_safety.height(),
        "block_hash": reopened_ledger.last_hash(),
        "state_root": reopened_ledger.state().state_root(),
        "commit_certificate_digest": commit_digest,
        "checkpoint_reopened": true
    }));
    Ok(())
}
