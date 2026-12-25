//! Coordinates deterministic state execution with the append-only block log.
//!
//! A candidate state is executed on a clone and checked against the block's
//! state root before the block is persisted. On startup, every stored block is
//! re-executed from genesis and its state root is checked again. This provides
//! deterministic replay, not a production-grade database or crash-atomic
//! multi-file state store.

use std::path::Path;

use thiserror::Error;
use voin_core::signature::{apply_authenticated_block, AccountSignaturePolicy, AuthenticatedExecutionError, SignedTransaction};
use voin_core::{Block, ExecutionConfig, StateError, StateMachine};
use std::collections::BTreeMap;

use crate::block_store::{BlockStore, BlockStoreError};

pub struct NodeLedger {
    blocks: BlockStore,
    state: StateMachine,
}

impl NodeLedger {
    pub fn open(
        path: impl AsRef<Path>,
        execution: ExecutionConfig,
        allocations: impl IntoIterator<Item = (String, u64)>,
        genesis_hash: impl Into<String>,
        genesis_timestamp_ms: u64,
    ) -> Result<Self, NodeLedgerError> {
        let chain = execution.chain.clone();
        let mut state = StateMachine::from_genesis(execution, allocations)?;
        let blocks = BlockStore::open(path, chain, genesis_hash, genesis_timestamp_ms)?;
        for block in blocks.blocks() {
            state.apply_block(&block.transactions, Some(&block.header.state_root))?;
        }
        Ok(Self { blocks, state })
    }

    /// Development-only unsigned append path. Network-facing paths must use append_authenticated_block.
    pub fn append_block(&mut self, block: Block) -> Result<String, NodeLedgerError> {
        let mut candidate_state = self.state.clone();
        candidate_state.apply_block(&block.transactions, Some(&block.header.state_root))?;
        let hash = self.blocks.append(block)?;
        self.state = candidate_state;
        Ok(hash)
    }

    /// Verifies each signed transaction against the sender's authorized policy before state execution and persistence.
    pub fn append_authenticated_block(
        &mut self,
        block: Block,
        signed_transactions: &[SignedTransaction],
        policies: &BTreeMap<String, AccountSignaturePolicy>,
    ) -> Result<String, NodeLedgerError> {
        if signed_transactions.len() != block.transactions.len()
            || signed_transactions.iter().zip(&block.transactions).any(|(signed, tx)| signed.transaction != *tx)
        {
            return Err(NodeLedgerError::SignatureTransactionMismatch);
        }
        let mut candidate_state = self.state.clone();
        apply_authenticated_block(&mut candidate_state, signed_transactions, policies, Some(&block.header.state_root))?;
        let hash = self.blocks.append(block)?;
        self.state = candidate_state;
        Ok(hash)
    }

    pub fn state(&self) -> &StateMachine { &self.state }
    pub fn height(&self) -> u64 { self.blocks.height() }
    pub fn last_hash(&self) -> &str { self.blocks.last_hash() }
    pub fn blocks(&self) -> &[Block] { self.blocks.blocks() }
}

#[derive(Debug, Error)]
pub enum NodeLedgerError {
    #[error("block storage error: {0}")]
    BlockStore(#[from] BlockStoreError),
    #[error("state execution error: {0}")]
    State(#[from] StateError),
    #[error("authenticated execution failed: {0}")]
    Authenticated(#[from] AuthenticatedExecutionError),
    #[error("signed transaction list does not exactly match block transactions")]
    SignatureTransactionMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::time::{SystemTime, UNIX_EPOCH};
    use voin_core::{BlockHeader, ChainConfig, Transaction, PROTOCOL_VERSION};

    fn path() -> std::path::PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-node-ledger-{}-{nonce}.jsonl", std::process::id()))
    }
    fn execution() -> ExecutionConfig { ExecutionConfig::new(ChainConfig::new(71), 2, 1_000) }
    fn allocations() -> Vec<(String, u64)> {
        vec![("alice".into(), 100), ("bob".into(), 10)]
    }
    fn transfer() -> Transaction {
        Transaction { chain_id: 71, sender: "alice".into(), recipient: "bob".into(), amount: 25, fee: 2,
            nonce: 1, data: BTreeMap::new() }
    }
    fn block(parent: &str, state_root: &str) -> Block {
        let mut block = Block { header: BlockHeader { chain_id: 71,
            protocol_version: PROTOCOL_VERSION, height: 1, parent_hash: parent.into(),
            timestamp_ms: 10, proposer: "validator-1".into(), transactions_root: String::new(),
            state_root: state_root.into() }, transactions: vec![transfer()] };
        block.header.transactions_root = block.transactions_root().unwrap();
        block
    }

    #[test]
    fn block_state_root_is_checked_and_state_replays_after_restart() {
        let path = path();
        let genesis = StateMachine::from_genesis(execution(), allocations()).unwrap();
        let mut expected = genesis.clone();
        let transition = expected.apply_block(&[transfer()], None).unwrap();
        let candidate = block("0000000000000000000000000000000000000000000000000000000000000000", &transition.state_root);
        let expected_hash = candidate.hash().unwrap();
        {
            let mut ledger = NodeLedger::open(&path, execution(), allocations(), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            assert_eq!(ledger.append_block(candidate).unwrap(), expected_hash);
            assert_eq!(ledger.state().state_root(), transition.state_root);
        }
        {
            let ledger = NodeLedger::open(&path, execution(), allocations(), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            assert_eq!(ledger.height(), 1);
            assert_eq!(ledger.last_hash(), expected_hash);
            assert_eq!(ledger.state().account("alice").balance, 73);
            assert_eq!(ledger.state().account("alice").nonce, 1);
            assert_eq!(ledger.state().account("bob").balance, 35);
            assert_eq!(ledger.state().state_root(), transition.state_root);
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn wrong_state_root_does_not_append_or_change_state() {
        let path = path();
        let mut ledger = NodeLedger::open(&path, execution(), allocations(), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
        let before = ledger.state().state_root();
        let result = ledger.append_block(block("0000000000000000000000000000000000000000000000000000000000000000", "incorrect-root"));
        assert!(matches!(result, Err(NodeLedgerError::State(StateError::StateRootMismatch))));
        assert_eq!(ledger.height(), 0);
        assert_eq!(ledger.state().state_root(), before);
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }
}
