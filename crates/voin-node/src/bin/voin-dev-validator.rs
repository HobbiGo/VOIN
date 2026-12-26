//! Explicitly development-only consensus-enabled validator bootstrap.
//!
//! This binary uses deterministic disposable ECDSA test keys and a one-empty-block
//! fixture. It is not a production validator, key custody implementation, or
//! authorization to operate a public/private value-bearing network.

use std::{collections::BTreeMap, env, fs, process::ExitCode, sync::Arc};

use k256::ecdsa::SigningKey;
use voin_consensus::{select_weighted_proposer, BftRoundEngine, ProposalBlockVerifier, ValidatorSet};
use voin_core::{
    Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, PROTOCOL_VERSION,
};
use voin_node::{
    consensus_driver::{CommitPayload, CommitPayloadResolver, PersistentConsensusDriver},
    consensus_evidence::ConsensusEvidenceStore,
    consensus_runtime::PersistentBftRuntime,
    consensus_safety::PersistentSafetyStore,
    ledger::NodeLedger,
    round_change_intent::PersistentRoundChangeIntentStore,
    software_key_store::{InMemorySoftwareValidatorKeyProvider, ValidatorPublicKey},
    validator_config::ValidatorRuntimeConfig,
    validator_daemon::ValidatorDaemon,
    validator_keys::{ProviderBackedConsensusCrypto, ValidatorSignatureAlgorithm},
};

const DEVNET_DOMAIN: &str = "VOIN-FOUR-PROCESS-DEVNET-ONLY";

struct FixtureBlockVerifier {
    chain_id: u64,
    parent_hash: String,
    expected_state_root: String,
}

impl ProposalBlockVerifier for FixtureBlockVerifier {
    fn verify_block(&self, proposal: &voin_consensus::BftProposal) -> bool {
        let Ok(block) = serde_json::from_slice::<Block>(&proposal.block_data) else { return false; };
        block.header.chain_id == self.chain_id
            && block.header.height == 1
            && block.header.parent_hash == self.parent_hash
            && block.header.proposer == proposal.proposer_id
            && proposal.parent_hash == self.parent_hash
            && block.header.state_root == self.expected_state_root
            && block.transactions.is_empty()
            && block.transactions_root().is_ok_and(|root| root == block.header.transactions_root)
            && block.hash().is_ok_and(|hash| hash == proposal.block_hash)
            && proposal.block_hash == block.hash().unwrap_or_default()
    }
}

struct FixtureCommitResolver {
    block: Block,
    validator_set_hash: String,
}

impl CommitPayloadResolver for FixtureCommitResolver {
    fn resolve(&self, block_hash: &str) -> Result<CommitPayload, String> {
        let actual = self.block.hash().map_err(|error| error.to_string())?;
        if actual != block_hash {
            return Err("requested block hash does not match deterministic devnet fixture".into());
        }
        Ok(CommitPayload {
            block: self.block.clone(),
            signed_transactions: Vec::new(),
            signature_policies: BTreeMap::new(),
            next_validator_set_hash: self.validator_set_hash.clone(),
        })
    }
}

struct DevnetKeyMaterial {
    registry: BTreeMap<String, ValidatorPublicKey>,
    local_secret: [u8; 32],
}

fn test_key_registry(
    validators: &ValidatorSet,
) -> Result<DevnetKeyMaterial, Box<dyn std::error::Error>> {
    let mut registry = BTreeMap::new();
    let mut local_secret = None;
    for index in 1u8..=4 {
        let validator_id = format!("validator-{index}");
        if validators.voting_power(&validator_id).is_none() {
            continue;
        }
        let secret = [index; 32];
        let key = SigningKey::from_slice(&secret)?;
        registry.insert(validator_id.clone(), ValidatorPublicKey {
            algorithm: ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1,
            bytes: key.verifying_key().to_encoded_point(true).as_bytes().to_vec(),
        });
        if validator_id == std::env::var("VOIN_DEV_VALIDATOR_ID").unwrap_or_default() {
            local_secret = Some(secret);
        }
    }
    Ok(DevnetKeyMaterial {
        registry,
        local_secret: local_secret.ok_or("local validator ID is not one of validator-1..validator-4")?,
    })
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        return Err("usage: voin-dev-validator <validator.toml>; set VOIN_DEV_VALIDATOR_ID to validator-1..validator-4".into());
    }
    let config_text = fs::read_to_string(&args[1])?;
    let config = ValidatorRuntimeConfig::parse_toml(&config_text)?;
    if config.chain_id != 71001 || config.validator_set_hash != "voin-four-node-devnet-v1" {
        return Err("this binary only accepts the disposable four-process devnet fixture identity".into());
    }
    let local_id = env::var("VOIN_DEV_VALIDATOR_ID")?;
    if local_id != config.validator_id {
        return Err("VOIN_DEV_VALIDATOR_ID must match validator.toml validator_id".into());
    }
    fs::create_dir_all(&config.data_dir)?;
    let validators = config.validator_set()?;
    let key_material = test_key_registry(&validators)?;
    let provider = Arc::new(InMemorySoftwareValidatorKeyProvider::new(
        local_id.clone(),
        ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1,
        Some(&key_material.local_secret),
        None,
        key_material.registry,
    )?);
    let crypto = ProviderBackedConsensusCrypto::new(Arc::clone(&provider))?;

    let execution = ExecutionConfig::new(
        ChainConfig::new(config.chain_id),
        config.fee_per_transaction,
        config.max_supply,
    );
    let allocations = config.allocation_pairs();
    let genesis_state = StateMachine::from_genesis(execution.clone(), allocations.clone())?;
    let state_root = genesis_state.state_root();
    let parent_hash = config.genesis_hash.clone();

    let selected_proposer = select_weighted_proposer(
        &validators, config.chain_id, 1, 0, &config.validator_set_hash, &parent_hash,
    )?;
    let mut block = Block {
        header: BlockHeader {
            chain_id: config.chain_id,
            protocol_version: PROTOCOL_VERSION,
            height: 1,
            parent_hash: parent_hash.clone(),
            timestamp_ms: config.genesis_timestamp_ms.saturating_add(1),
            proposer: selected_proposer.clone(),
            transactions_root: String::new(),
            state_root: state_root.clone(),
        },
        transactions: Vec::new(),
    };
    block.header.transactions_root = block.transactions_root()?;
    let block_hash = block.hash()?;
    let block_data = serde_json::to_vec(&block)?;

    let safety = PersistentSafetyStore::open(
        config.resolve_path(std::path::Path::new("consensus-safety.json")),
        config.chain_id,
        local_id.clone(),
        config.validator_set_hash.clone(),
    )?;
    let evidence = ConsensusEvidenceStore::open(
        config.resolve_path(std::path::Path::new("consensus-evidence.json")),
        config.chain_id,
    )?;
    let ledger = NodeLedger::open(
        config.resolve_path(std::path::Path::new("blocks.jsonl")),
        execution,
        allocations,
        config.genesis_hash.clone(),
        config.genesis_timestamp_ms,
    )?;
    let engine = BftRoundEngine::new(
        config.chain_id, safety.height(), safety.round(),
        config.validator_set_hash.clone(), validators.clone(),
    )?;
    let runtime = PersistentBftRuntime::new(
        engine, safety, evidence, ledger, validators.clone(), &crypto, &crypto,
    )?;

    let verifier = FixtureBlockVerifier {
        chain_id: config.chain_id,
        parent_hash: parent_hash.clone(),
        expected_state_root: state_root,
    };
    let resolver = FixtureCommitResolver {
        block,
        validator_set_hash: config.validator_set_hash.clone(),
    };
    let mut driver = PersistentConsensusDriver::new(
        runtime, provider, verifier, resolver, validators.clone(), parent_hash,
    )?;
    driver.attach_round_change_intent_store(PersistentRoundChangeIntentStore::open(
        config.resolve_path(std::path::Path::new("round-change-intent.json")),
    )?);
    let initial_proposal = if selected_proposer == local_id {
        Some((block_hash, block_data))
    } else {
        None
    };

    println!(
        "devnet_validator_bootstrap domain={} validator_id={} proposer={} data_dir={} initial_height=0",
        DEVNET_DOMAIN, local_id, selected_proposer, config.data_dir.display(),
    );
    ValidatorDaemon::run_with_consensus_starting(
        config,
        Arc::new(tokio::sync::Mutex::new(driver)),
        initial_proposal,
    ).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("voin-dev-validator: {error}");
            ExitCode::FAILURE
        }
    }
}
