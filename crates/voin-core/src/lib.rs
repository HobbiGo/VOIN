//! VOIN protocol primitives.
//!
//! This crate contains deterministic protocol primitives and a versioned
//! transaction signature verification prototype. It is not production-ready.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub mod canonical;
pub mod state;
pub mod signature;
pub use state::{AccountState, ExecutionConfig, ExecutionReceipt, StateError, StateMachine, StateSnapshot, StateTransition, STATE_SNAPSHOT_VERSION};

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
    #[serde(default)]
    pub fee: u64,
    pub nonce: u64,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
}

impl Transaction {
    pub fn id(&self) -> Result<String, ProtocolError> {
        canonical::transaction_id(self).map_err(|_| ProtocolError::CanonicalEncoding)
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

/// Parse an untrusted network/RPC transaction payload using the strict v1
/// input shape. This deliberately does not change Transaction's serde
/// behavior, which remains available for legacy persisted-data decoding.
pub fn parse_network_transaction_json(input: &str) -> Result<Transaction, ProtocolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct StrictNetworkTransaction {
        chain_id: u64,
        sender: String,
        recipient: String,
        amount: u64,
        fee: u64,
        nonce: u64,
        data: BTreeMap<String, String>,
    }

    let parsed: StrictNetworkTransaction = serde_json::from_str(input)?;
    Ok(Transaction {
        chain_id: parsed.chain_id,
        sender: parsed.sender,
        recipient: parsed.recipient,
        amount: parsed.amount,
        fee: parsed.fee,
        nonce: parsed.nonce,
        data: parsed.data,
    })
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
        canonical::transaction_merkle_root(&self.transactions).map_err(|_| ProtocolError::CanonicalEncoding)
    }

    pub fn hash(&self) -> Result<String, ProtocolError> {
        canonical::block_hash(&self.header).map_err(|_| ProtocolError::CanonicalEncoding)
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

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("canonical binary encoding failed")]
    CanonicalEncoding,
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
            fee: 0,
            nonce: 1,
            data: BTreeMap::new(),
        }
    }

    #[test]
    fn network_transaction_parser_requires_all_fields_and_rejects_unknown_fields() {
        let valid = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":1,"fee":0,"nonce":1,"data":{}}"#;
        let parsed = parse_network_transaction_json(valid).unwrap();
        assert_eq!(parsed.chain_id, 71);
        assert_eq!(parsed.sender, "a");
        assert_eq!(parsed.recipient, "b");
        assert_eq!(parsed.amount, 1);
        assert_eq!(parsed.fee, 0);
        assert_eq!(parsed.nonce, 1);
        assert!(parsed.data.is_empty());

        let missing_fee = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":1,"nonce":1,"data":{}}"#;
        assert!(parse_network_transaction_json(missing_fee).is_err());

        let missing_data = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":1,"fee":0,"nonce":1}"#;
        assert!(parse_network_transaction_json(missing_data).is_err());

        let unknown = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":1,"fee":0,"nonce":1,"data":{},"extra":true}"#;
        assert!(parse_network_transaction_json(unknown).is_err());

        let overflow = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":18446744073709551616,"fee":0,"nonce":1,"data":{}}"#;
        assert!(parse_network_transaction_json(overflow).is_err());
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
