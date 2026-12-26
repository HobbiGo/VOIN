//! Coordinates deterministic state execution with the append-only block log
//! and optional chain-bound disk checkpoints.
//!
//! A checkpoint is accepted only when its height, block hash and state root
//! match the already validated block history. Blocks after the checkpoint are
//! replayed. The full block log is retained; compaction and bounded replay are
//! deliberately not claimed by this implementation.

use std::{collections::BTreeMap, path::{Path, PathBuf}};

use thiserror::Error;
use voin_core::signature::{apply_authenticated_block, AccountSignaturePolicy, AuthenticatedExecutionError, SignedTransaction};
use voin_core::{Block, ExecutionConfig, StateError, StateMachine};

use crate::{
    block_store::{BlockStore, BlockStoreError},
    snapshot_store::{DiskSnapshotError, DiskSnapshotStore},
};

pub struct NodeLedger {
    blocks: BlockStore,
    state: StateMachine,
    snapshots: DiskSnapshotStore,
}

impl NodeLedger {
    pub fn open(
        path: impl AsRef<Path>,
        execution: ExecutionConfig,
        allocations: impl IntoIterator<Item = (String, u64)>,
        genesis_hash: impl Into<String>,
        genesis_timestamp_ms: u64,
    ) -> Result<Self, NodeLedgerError> {
        let path = path.as_ref().to_path_buf();
        let genesis_hash = genesis_hash.into();
        let mut state = StateMachine::from_genesis(execution.clone(), allocations)?;
        let blocks = BlockStore::open(&path, execution.chain.clone(), genesis_hash.clone(), genesis_timestamp_ms)?;
        let snapshots = DiskSnapshotStore::new(snapshot_path(&path));

        let mut replay_from = 0usize;
        if let Some((height, snapshot_hash, snapshot_state)) = snapshots.load()? {
            if height > blocks.height() {
                return Err(NodeLedgerError::SnapshotAheadOfBlockLog);
            }

            let expected_hash = if height == 0 {
                genesis_hash.clone()
            } else {
                let block = blocks.blocks().get(height as usize - 1)
                    .ok_or(NodeLedgerError::SnapshotAheadOfBlockLog)?;
                block.hash().map_err(BlockStoreError::Protocol)?
            };
            if snapshot_hash != expected_hash {
                return Err(NodeLedgerError::SnapshotBlockHashMismatch);
            }

            let expected_root = if height == 0 {
                state.state_root()
            } else {
                blocks.blocks()[height as usize - 1].header.state_root.clone()
            };
            if snapshot_state.state_root != expected_root {
                return Err(NodeLedgerError::SnapshotStateRootMismatch);
            }

            state = StateMachine::from_snapshot(execution.clone(), snapshot_state)?;
            replay_from = height as usize;
        }

        for block in blocks.blocks().iter().skip(replay_from) {
            state.apply_block(&block.transactions, Some(&block.header.state_root))?;
        }

        Ok(Self { blocks, state, snapshots })
    }

    /// Development-only unsigned append path. Network-facing paths must use append_authenticated_block.
    pub fn append_block(&mut self, block: Block) -> Result<String, NodeLedgerError> {
        let mut candidate_state = self.state.clone();
        candidate_state.apply_block(&block.transactions, Some(&block.header.state_root))?;
        let hash = self.blocks.append(block)?;
        self.state = candidate_state;
        Ok(hash)
    }

    /// Append only when a caller-verified non-nil precommit QC names this exact block.
    /// Cryptographic QC verification remains the responsibility of the consensus runtime.
    pub fn append_committed_block(
        &mut self,
        block: Block,
        certificate: &voin_consensus::QuorumCertificate,
    ) -> Result<String, NodeLedgerError> {
        let block_hash = block.hash().map_err(BlockStoreError::Protocol)?;
        if certificate.phase != voin_consensus::VotePhase::Precommit
            || certificate.block_hash != block_hash
            || certificate.chain_id != block.header.chain_id
            || certificate.height != block.header.height
            || certificate.block_hash.is_empty()
        {
            return Err(NodeLedgerError::CommitCertificateBlockMismatch);
        }
        self.append_block(block)
    }
    /// Authenticated variant of commit-certificate-bound block persistence.
    pub fn append_committed_authenticated_block(
        &mut self,
        block: Block,
        certificate: &voin_consensus::QuorumCertificate,
        signed_transactions: &[SignedTransaction],
        policies: &BTreeMap<String, AccountSignaturePolicy>,
    ) -> Result<String, NodeLedgerError> {
        let block_hash = block.hash().map_err(BlockStoreError::Protocol)?;
        if certificate.phase != voin_consensus::VotePhase::Precommit
            || certificate.block_hash != block_hash
            || certificate.chain_id != block.header.chain_id
            || certificate.height != block.header.height
            || certificate.block_hash.is_empty()
        {
            return Err(NodeLedgerError::CommitCertificateBlockMismatch);
        }
        self.append_authenticated_block(block, signed_transactions, policies)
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

    /// Persists a checkpoint for the current committed tip. It does not compact
    /// the block log; older history remains available for audit and recovery.
    pub fn checkpoint(&self) -> Result<(), NodeLedgerError> {
        self.snapshots.save(self.height(), self.last_hash(), self.state.to_snapshot())?;
        Ok(())
    }

    pub fn snapshot_path(&self) -> &Path { self.snapshots.path() }
    pub fn state(&self) -> &StateMachine { &self.state }
    pub fn height(&self) -> u64 { self.blocks.height() }
    pub fn last_hash(&self) -> &str { self.blocks.last_hash() }
    pub fn blocks(&self) -> &[Block] { self.blocks.blocks() }
}

fn snapshot_path(block_path: &Path) -> PathBuf {
    block_path.with_extension("snapshot.json")
}

#[derive(Debug, Error)]
pub enum NodeLedgerError {
    #[error("block storage error: {0}")]
    BlockStore(#[from] BlockStoreError),
    #[error("state execution error: {0}")]
    State(#[from] StateError),
    #[error("snapshot storage error: {0}")]
    Snapshot(#[from] DiskSnapshotError),
    #[error("authenticated execution failed: {0}")]
    Authenticated(#[from] AuthenticatedExecutionError),
    #[error("commit certificate does not match the block being appended")]
    CommitCertificateBlockMismatch,
    #[error("signed transaction list does not exactly match block transactions")]
    SignatureTransactionMismatch,
    #[error("snapshot height is beyond the validated block log")]
    SnapshotAheadOfBlockLog,
    #[error("snapshot block hash does not match the validated block at its height")]
    SnapshotBlockHashMismatch,
    #[error("snapshot state root does not match the block header at its height")]
    SnapshotStateRootMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, time::{SystemTime, UNIX_EPOCH}};
    use voin_core::{BlockHeader, ChainConfig, Transaction, PROTOCOL_VERSION};

    fn path() -> PathBuf {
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
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(snapshot_path(&path));
    }

    #[test]
    fn checkpoint_restores_state_and_replays_only_later_blocks() {
        let path = path();
        let genesis_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        let genesis = StateMachine::from_genesis(execution(), allocations()).unwrap();
        let mut expected = genesis;
        let transition = expected.apply_block(&[transfer()], None).unwrap();
        let candidate = block(genesis_hash, &transition.state_root);
        let expected_hash = candidate.hash().unwrap();
        {
            let mut ledger = NodeLedger::open(&path, execution(), allocations(), genesis_hash, 1).unwrap();
            ledger.append_block(candidate).unwrap();
            ledger.checkpoint().unwrap();
        }
        {
            let ledger = NodeLedger::open(&path, execution(), allocations(), genesis_hash, 1).unwrap();
            assert_eq!(ledger.height(), 1);
            assert_eq!(ledger.last_hash(), expected_hash);
            assert_eq!(ledger.state().state_root(), transition.state_root);
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(snapshot_path(&path));
    }

    #[test]
    fn snapshot_from_another_block_history_is_rejected() {
        let path = path();
        let genesis_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        {
            let ledger = NodeLedger::open(&path, execution(), allocations(), genesis_hash, 1).unwrap();
            let foreign = StateMachine::from_genesis(execution(), vec![("alice".into(), 90), ("bob".into(), 20)]).unwrap();
            let snapshot = foreign.to_snapshot();
            DiskSnapshotStore::new(snapshot_path(&path)).save(0, genesis_hash, snapshot).unwrap();
            assert_ne!(ledger.state().state_root(), foreign.state_root());
        }
        assert!(matches!(
            NodeLedger::open(&path, execution(), allocations(), genesis_hash, 1),
            Err(NodeLedgerError::SnapshotStateRootMismatch)
        ));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(snapshot_path(&path));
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
