//! VOIN validator host preflight executable.
//!
//! The executable currently provides strict configuration and durable-store
//! preflight. Consensus serving is intentionally disabled until reviewed
//! validator signing, canonical protocol encodings, and peer identity mapping
//! are integrated.

use std::{env, fs, path::PathBuf, process::ExitCode};

use voin_core::{ChainConfig, ExecutionConfig};
use voin_node::{
    consensus_evidence::ConsensusEvidenceStore,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
    validator_config::ValidatorRuntimeConfig,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("voin-validator: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 || args[1] != "--check-config" {
        return Err("usage: voin-validator --check-config <validator.toml>".into());
    }

    let config_path = PathBuf::from(&args[2]);
    let input = fs::read_to_string(&config_path)?;
    let config = ValidatorRuntimeConfig::parse_toml(&input)?;
    let validator_set = config.validator_set()?;
    fs::create_dir_all(&config.data_dir)?;

    let safety_path = config.resolve_path(std::path::Path::new("consensus-safety.json"));
    let evidence_path = config.resolve_path(std::path::Path::new("consensus-evidence.json"));
    let ledger_path = config.resolve_path(std::path::Path::new("blocks.jsonl"));

    let safety = PersistentSafetyStore::open(
        &safety_path, config.chain_id, config.validator_id.clone(),
        config.validator_set_hash.clone(),
    )?;
    let evidence = ConsensusEvidenceStore::open(&evidence_path, config.chain_id)?;
    let execution = ExecutionConfig::new(
        ChainConfig::new(config.chain_id),
        config.fee_per_transaction,
        config.max_supply,
    );
    let ledger = NodeLedger::open(
        &ledger_path,
        execution,
        config.allocation_pairs(),
        config.genesis_hash.clone(),
        config.genesis_timestamp_ms,
    )?;

    if ledger.height().checked_add(1) != Some(safety.height()) {
        return Err("ledger and persistent safety height do not agree; fail-closed recovery required".into());
    }
    if validator_set.voting_power(&config.validator_id).is_none() {
        return Err("local validator is not in the configured validator set".into());
    }

    println!("VOIN validator configuration and durable stores passed preflight.");
    println!("chain_id={}", config.chain_id);
    println!("validator_id={}", config.validator_id);
    println!("validator_count={}", config.validators.len());
    println!("ledger_height={}", ledger.height());
    println!("safety_height={}", safety.height());
    println!("evidence_store=opened");
    println!("consensus_service=DISABLED (development preflight only)");
    println!("tls_transport=library-ready; application identity binding is not yet activated");
    drop(ledger);
    drop(evidence);
    drop(safety);
    Ok(())
}
