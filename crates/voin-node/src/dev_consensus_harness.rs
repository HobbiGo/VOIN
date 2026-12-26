//! Development-only deterministic proposal fixture and one-shot proposer scheduler.
//!
//! Compiled only with the explicit dev-consensus-harness Cargo feature.
//! Its fixed account key is public test material and MUST NEVER be used for production.

use std::{collections::BTreeMap, sync::{Arc, RwLock}};
use k256::ecdsa::{signature::Signer, Signature, SigningKey};
use voin_consensus::{select_weighted_proposer, BftProposal, ProposalBlockVerifier, ValidatorSet};
use voin_core::{
    signature::{apply_authenticated_block, AccountSignaturePolicy, SignatureAlgorithm, SignatureEntry,
        SignedTransaction, transaction_signing_bytes, SIGNING_VERSION_V1},
    Block, BlockHeader, ChainConfig, ExecutionConfig, StateMachine, Transaction, PROTOCOL_VERSION,
};
use crate::consensus_driver::{CommitPayload, CommitPayloadResolver};

const FIXTURE_SECRET: [u8; 32] = [7u8; 32];

#[derive(Clone)]
pub struct DevCommitPayloadResolver {
    entries: Arc<RwLock<BTreeMap<String, CommitPayload>>>,
}

impl DevCommitPayloadResolver {
    pub fn new() -> Self { Self { entries: Arc::new(RwLock::new(BTreeMap::new())) } }

    fn insert(&self, hash: String, payload: CommitPayload) -> Result<(), String> {
        let mut entries = self.entries.write().map_err(|_| "resolver lock poisoned".to_owned())?;
        if let Some(existing) = entries.get(&hash) {
            // Every isolated validator pre-registers the same deterministic
            // commit payload before networking starts. Re-registration by the
            // selected proposer is therefore expected and must be idempotent,
            // but only when every execution-critical payload field matches.
            let existing_block = serde_json::to_vec(&existing.block).map_err(|e| e.to_string())?;
            let incoming_block = serde_json::to_vec(&payload.block).map_err(|e| e.to_string())?;
            let existing_transactions = serde_json::to_vec(&existing.signed_transactions)
                .map_err(|e| e.to_string())?;
            let incoming_transactions = serde_json::to_vec(&payload.signed_transactions)
                .map_err(|e| e.to_string())?;
            let existing_policies = serde_json::to_vec(&existing.signature_policies)
                .map_err(|e| e.to_string())?;
            let incoming_policies = serde_json::to_vec(&payload.signature_policies)
                .map_err(|e| e.to_string())?;
            if existing_block != incoming_block
                || existing_transactions != incoming_transactions
                || existing_policies != incoming_policies
                || existing.next_validator_set_hash != payload.next_validator_set_hash
            {
                return Err("conflicting deterministic commit payload for the same block hash".into());
            }
            return Ok(());
        }
        entries.insert(hash, payload);
        Ok(())
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.entries.read().map(|entries| entries.contains_key(hash)).unwrap_or(false)
    }
}

impl Default for DevCommitPayloadResolver {
    fn default() -> Self { Self::new() }
}

impl CommitPayloadResolver for DevCommitPayloadResolver {
    fn resolve(&self, block_hash: &str) -> Result<CommitPayload, String> {
        let entries = self.entries.read().map_err(|_| "resolver lock poisoned".to_owned())?;
        let payload = entries.get(block_hash).ok_or_else(|| "unknown development commit payload".to_owned())?;
        if payload.block.hash().map_err(|e| e.to_string())? != block_hash {
            return Err("development payload block hash mismatch".into());
        }
        Ok(CommitPayload {
            block: payload.block.clone(),
            signed_transactions: payload.signed_transactions.clone(),
            signature_policies: payload.signature_policies.clone(),
            next_validator_set_hash: payload.next_validator_set_hash.clone(),
        })
    }
}

#[derive(Clone)]
pub struct DevFixtureConfig {
    pub chain_id: u64,
    pub fee_per_transaction: u64,
    pub max_supply: u64,
    pub genesis_allocations: Vec<(String, u64)>,
    pub parent_timestamp_ms: u64,
    pub next_validator_set_hash: String,
}

#[derive(Clone)]
pub struct DevConsensusFixture {
    config: DevFixtureConfig,
    signing_key: SigningKey,
    account: String,
    recipient: String,
}

pub struct PreparedDevProposal {
    pub block_hash: String,
    pub block_data: Vec<u8>,
    pub proposer_id: String,
}

impl DevConsensusFixture {
    pub fn new(config: DevFixtureConfig) -> Result<Self, String> {
        if config.chain_id == 0 || config.next_validator_set_hash.trim().is_empty() {
            return Err("invalid development fixture chain context".into());
        }
        Ok(Self {
            config,
            signing_key: SigningKey::from_bytes((&FIXTURE_SECRET).into())
                .map_err(|e| format!("invalid fixture signing key: {e}"))?,
            account: "dev-fixture-alice".into(),
            recipient: "dev-fixture-bob".into(),
        })
    }

    pub fn account_id(&self) -> &str { &self.account }

    /// Build the same signed transfer and canonical block on every isolated process.
    pub fn prepare(
        &self,
        height: u64,
        _round: u32,
        validator_set_hash: &str,
        parent_hash: &str,
        proposer_id: &str,
        resolver: &DevCommitPayloadResolver,
    ) -> Result<PreparedDevProposal, String> {
        if height == 0 || validator_set_hash.trim().is_empty()
            || parent_hash.trim().is_empty() || proposer_id.trim().is_empty() {
            return Err("incomplete proposal context".into());
        }
        let execution = ExecutionConfig::new(
            ChainConfig::new(self.config.chain_id),
            self.config.fee_per_transaction,
            self.config.max_supply,
        );
        let mut state = StateMachine::from_genesis(execution, self.config.genesis_allocations.clone())
            .map_err(|e| e.to_string())?;
        let tx = Transaction {
            chain_id: self.config.chain_id,
            sender: self.account.clone(),
            recipient: self.recipient.clone(),
            amount: 7,
            fee: self.config.fee_per_transaction,
            nonce: 1,
            data: BTreeMap::from([("fixture".into(), "four-process-bft-v1".into())]),
        };
        let message = transaction_signing_bytes(&tx).map_err(|e| e.to_string())?;
        let signature: Signature = self.signing_key.sign(&message);
        let public_key = self.signing_key.verifying_key().to_encoded_point(true).as_bytes().to_vec();
        let signed_tx = SignedTransaction {
            transaction: tx.clone(),
            signatures: vec![SignatureEntry {
                version: SIGNING_VERSION_V1,
                algorithm: SignatureAlgorithm::EcdsaSecp256k1Sha256V1,
                public_key: public_key.clone(),
                signature: signature.to_bytes().to_vec(),
            }],
        };
        let policies = BTreeMap::from([(
            self.account.clone(),
            AccountSignaturePolicy::LegacyEcdsa { public_key },
        )]);
        let transition = apply_authenticated_block(
            &mut state, std::slice::from_ref(&signed_tx), &policies, None,
        ).map_err(|e| e.to_string())?;
        let mut block = Block {
            header: BlockHeader {
                chain_id: self.config.chain_id,
                protocol_version: PROTOCOL_VERSION,
                height,
                parent_hash: parent_hash.to_owned(),
                timestamp_ms: self.config.parent_timestamp_ms.saturating_add(1),
                proposer: proposer_id.to_owned(),
                transactions_root: String::new(),
                state_root: transition.state_root,
            },
            transactions: vec![tx],
        };
        block.header.transactions_root = block.transactions_root().map_err(|e| e.to_string())?;
        let block_hash = block.hash().map_err(|e| e.to_string())?;
        let block_data = serde_json::to_vec(&block).map_err(|e| e.to_string())?;
        resolver.insert(block_hash.clone(), CommitPayload {
            block,
            signed_transactions: vec![signed_tx],
            signature_policies: policies,
            next_validator_set_hash: self.config.next_validator_set_hash.clone(),
        })?;
        Ok(PreparedDevProposal { block_hash, block_data, proposer_id: proposer_id.to_owned() })
    }

    pub fn verifier(&self) -> DevProposalBlockVerifier {
        DevProposalBlockVerifier {
            chain_id: self.config.chain_id,
            fee_per_transaction: self.config.fee_per_transaction,
            max_supply: self.config.max_supply,
            genesis_allocations: self.config.genesis_allocations.clone(),
            parent_timestamp_ms: self.config.parent_timestamp_ms,
        }
    }
}

pub struct DevProposalBlockVerifier {
    chain_id: u64,
    fee_per_transaction: u64,
    max_supply: u64,
    genesis_allocations: Vec<(String, u64)>,
    parent_timestamp_ms: u64,
}

impl ProposalBlockVerifier for DevProposalBlockVerifier {
    fn verify_block(&self, proposal: &BftProposal) -> bool {
        let Ok(block) = serde_json::from_slice::<Block>(&proposal.block_data) else { return false; };
        if block.hash().ok().as_deref() != Some(proposal.block_hash.as_str())
            || block.header.proposer != proposal.proposer_id
            || block.header.parent_hash != proposal.parent_hash
            || block.header.height != proposal.height
            || block.validate_basic(
                &ChainConfig::new(self.chain_id),
                proposal.height,
                &proposal.parent_hash,
                self.parent_timestamp_ms,
            ).is_err()
        { return false; }
        let mut state = match StateMachine::from_genesis(
            ExecutionConfig::new(ChainConfig::new(self.chain_id), self.fee_per_transaction, self.max_supply),
            self.genesis_allocations.clone(),
        ) {
            Ok(state) => state,
            Err(_) => return false,
        };
        state.apply_block(&block.transactions, Some(&block.header.state_root)).is_ok()
    }
}

pub struct DevSchedulerContext<'a> {
    pub chain_id: u64,
    pub height: u64,
    pub round: u32,
    pub validator_set_hash: &'a str,
    pub parent_hash: &'a str,
    pub local_validator_id: &'a str,
}

/// Returns a proposal only on the deterministic selected-proposer process.
pub fn schedule_initial_proposal(
    fixture: &DevConsensusFixture,
    validators: &ValidatorSet,
    context: DevSchedulerContext<'_>,
    resolver: &DevCommitPayloadResolver,
) -> Result<Option<PreparedDevProposal>, String> {
    let selected = select_weighted_proposer(
        validators, context.chain_id, context.height, context.round,
        context.validator_set_hash, context.parent_hash,
    ).map_err(|e| e.to_string())?;
    if selected != context.local_validator_id { return Ok(None); }
    fixture.prepare(
        context.height, context.round, context.validator_set_hash,
        context.parent_hash, &selected, resolver,
    ).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> DevConsensusFixture {
        DevConsensusFixture::new(DevFixtureConfig {
            chain_id: 71001,
            fee_per_transaction: 1,
            max_supply: 1_000,
            genesis_allocations: vec![("dev-fixture-alice".into(), 100)],
            parent_timestamp_ms: 10,
            next_validator_set_hash: "validator-set-next".into(),
        }).unwrap()
    }

    #[test]
    fn independent_fixtures_build_identical_authenticated_payloads() {
        let first = fixture();
        let second = fixture();
        let resolver_a = DevCommitPayloadResolver::new();
        let resolver_b = DevCommitPayloadResolver::new();
        let a = first.prepare(1, 0, "set-v1", "genesis-hash", "validator-1", &resolver_a).unwrap();
        let b = second.prepare(1, 0, "set-v1", "genesis-hash", "validator-1", &resolver_b).unwrap();
        assert_eq!(a.block_hash, b.block_hash);
        assert_eq!(a.block_data, b.block_data);
        let payload = resolver_a.resolve(&a.block_hash).unwrap();
        assert_eq!(payload.signed_transactions.len(), 1);
        assert_eq!(payload.block.header.state_root, serde_json::from_slice::<Block>(&a.block_data).unwrap().header.state_root);
    }

    #[test]
    fn identical_fixture_payload_can_be_registered_by_each_isolated_validator() {
        let first = fixture();
        let second = fixture();
        let resolver = DevCommitPayloadResolver::new();
        let a = first.prepare(1, 0, "set-v1", "genesis-hash", "validator-1", &resolver).unwrap();
        let b = second.prepare(1, 0, "set-v1", "genesis-hash", "validator-1", &resolver).unwrap();
        assert_eq!(a.block_hash, b.block_hash);
        assert_eq!(a.block_data, b.block_data);
        assert!(resolver.contains(&a.block_hash));
    }

    #[test]
    fn verifier_rejects_changed_block_bytes_and_resolver_rejects_unknown_hash() {
        let fixture = fixture();
        let resolver = DevCommitPayloadResolver::new();
        let prepared = fixture.prepare(1, 0, "set-v1", "genesis-hash", "validator-1", &resolver).unwrap();
        let proposal = BftProposal {
            chain_id: 71001, height: 1, round: 0, validator_set_hash: "set-v1".into(),
            proposer_id: "validator-1".into(), parent_hash: "genesis-hash".into(),
            block_hash: prepared.block_hash.clone(), block_data: prepared.block_data.clone(),
            valid_round_certificate: None, signature: vec![],
        };
        assert!(fixture.verifier().verify_block(&proposal));
        let mut tampered = proposal.clone();
        tampered.block_data.push(0);
        assert!(!fixture.verifier().verify_block(&tampered));
        assert!(resolver.resolve("not-registered").is_err());
    }
}
