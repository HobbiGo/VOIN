//! VOIN protocol primitives.
//!
//! This crate intentionally contains deterministic data structures and basic
//! block/transaction checks only. It is not yet a production consensus engine,
//! validator, virtual machine, or cryptographic signature implementation.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use thiserror::Error;

pub mod state;
pub use state::{AccountState, ExecutionConfig, ExecutionReceipt, StateError, StateMachine, StateTransition};

pub const PROTOCOL_VERSION: u16 = 1;
pub const HASH_ALGORITHM: &str = "SHA-256";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainConfig {
    pub chain_id: u64,
    pub protocol_version: u16,
}

impl ChainConfig {
    pub fn new(chain_id: u64) -> Self {
        Self {
            chain_id,
            protocol_version: PROTOCOL_VERSION,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub chain_id: u64,
    pub sender: String,
    pub recipient: String,
    pub amount: u64,
    pub nonce: u64,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
}

impl Transaction {
    pub fn id(&self) -> Result<String, ProtocolError> {
        hash_serialized(b"voin:transaction:v1:", self)
    }

    pub fn validate_basic(&self, chain_id: u64) -> Result<(), ProtocolError> {
        if self.chain_id != chain_id {
            return Err(ProtocolError::WrongChain {
                expected: chain_id,
                actual: self.chain_id,
            });
        }
        if self.sender.trim().is_empty() || self.recipient.trim().is_empty() {
            return Err(ProtocolError::EmptyAddress);
        }
        if self.nonce == 0 {
            return Err(ProtocolError::ZeroNonce);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockHeader {
    pub chain_id: u64,
    pub protocol_version: u16,
    pub height: u64,
    pub parent_hash: String,
    pub timestamp_ms: u64,
    pub proposer: String,
    pub transactions_root: String,
    pub state_root: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub header: BlockHeader,
    pub transactions: Vec<Transaction>,
}

impl Block {
    pub fn transactions_root(&self) -> Result<String, ProtocolError> {
        hash_serialized(b"voin:transactions:v1:", &self.transactions)
    }

    pub fn hash(&self) -> Result<String, ProtocolError> {
        hash_serialized(b"voin:block-header:v1:", &self.header)
    }

    /// Checks deterministic structural rules only. Consensus finality,
    /// signatures, state execution, and fork choice are separate components.
    pub fn validate_basic(
        &self,
        config: &ChainConfig,
        expected_height: u64,
        expected_parent_hash: &str,
        parent_timestamp_ms: u64,
    ) -> Result<(), ProtocolError> {
        if self.header.chain_id != config.chain_id {
            return Err(ProtocolError::WrongChain {
                expected: config.chain_id,
                actual: self.header.chain_id,
            });
        }
        if self.header.protocol_version != config.protocol_version {
            return Err(ProtocolError::UnsupportedProtocolVersion(
                self.header.protocol_version,
            ));
        }
        if self.header.height != expected_height {
            return Err(ProtocolError::WrongHeight {
                expected: expected_height,
                actual: self.header.height,
            });
        }
        if self.header.parent_hash != expected_parent_hash {
            return Err(ProtocolError::WrongParent);
        }
        if self.header.timestamp_ms < parent_timestamp_ms {
            return Err(ProtocolError::TimestampRegression);
        }
        if self.header.proposer.trim().is_empty() {
            return Err(ProtocolError::EmptyProposer);
        }
        let actual_root = self.transactions_root()?;
        if self.header.transactions_root != actual_root {
            return Err(ProtocolError::TransactionsRootMismatch);
        }
        for transaction in &self.transactions {
            transaction.validate_basic(config.chain_id)?;
        }
        Ok(())
    }
}

fn hash_serialized<T: Serialize>(domain: &[u8], value: &T) -> Result<String, ProtocolError> {
    let encoded = serde_json::to_vec(value).map_err(ProtocolError::Serialization)?;
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update(encoded);
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("wrong chain id: expected {expected}, got {actual}")]
    WrongChain { expected: u64, actual: u64 },
    #[error("unsupported protocol version: {0}")]
    UnsupportedProtocolVersion(u16),
    #[error("wrong block height: expected {expected}, got {actual}")]
    WrongHeight { expected: u64, actual: u64 },
    #[error("block parent hash does not match")]
    WrongParent,
    #[error("block timestamp is earlier than its parent")]
    TimestampRegression,
    #[error("sender or recipient address is empty")]
    EmptyAddress,
    #[error("transaction nonce must be greater than zero")]
    ZeroNonce,
    #[error("block proposer is empty")]
    EmptyProposer,
    #[error("transactions root does not match transaction payload")]
    TransactionsRootMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_transaction() -> Transaction {
        Transaction {
            chain_id: 71,
            sender: "voin1sender".into(),
            recipient: "voin1recipient".into(),
            amount: 42,
            nonce: 1,
            data: BTreeMap::new(),
        }
    }

    #[test]
    fn transaction_id_is_deterministic() {
        let tx = sample_transaction();
        assert_eq!(tx.id().unwrap(), tx.id().unwrap());
    }

    #[test]
    fn transaction_rejects_wrong_chain() {
        assert!(matches!(
            sample_transaction().validate_basic(1),
            Err(ProtocolError::WrongChain { .. })
        ));
    }

    #[test]
    fn block_checks_height_parent_and_transaction_root() {
        let tx = sample_transaction();
        let mut block = Block {
            header: BlockHeader {
                chain_id: 71,
                protocol_version: PROTOCOL_VERSION,
                height: 1,
                parent_hash: "genesis-hash".into(),
                timestamp_ms: 2,
                proposer: "validator-1".into(),
                transactions_root: String::new(),
                state_root: "state-root-placeholder".into(),
            },
            transactions: vec![tx],
        };
        block.header.transactions_root = block.transactions_root().unwrap();
        assert!(block
            .validate_basic(&ChainConfig::new(71), 1, "genesis-hash", 1)
            .is_ok());
        assert!(matches!(
            block.validate_basic(&ChainConfig::new(71), 2, "genesis-hash", 1),
            Err(ProtocolError::WrongHeight { .. })
        ));
    }
}
