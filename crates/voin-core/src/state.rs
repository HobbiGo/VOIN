//! Deterministic account-based state transition engine.
//!
//! This module is an initial execution specification. It deliberately uses
//! checked u64 arithmetic and atomic block application. Consensus, signature
//! authentication, canonical transaction wire encoding and production fees
//! remain separate release gates.

use crate::{canonical, ChainConfig, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AccountState {
    pub balance: u64,
    pub nonce: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionConfig {
    pub chain: ChainConfig,
    pub fee_per_transaction: u64,
    pub max_supply: u64,
}

impl ExecutionConfig {
    pub fn new(chain: ChainConfig, fee_per_transaction: u64, max_supply: u64) -> Self {
        Self { chain, fee_per_transaction, max_supply }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReceipt {
    pub transaction_id: String,
    pub sender: String,
    pub recipient: String,
    pub amount: u64,
    pub fee: u64,
    pub sender_nonce: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransition {
    pub receipts: Vec<ExecutionReceipt>,
    pub state_root: String,
    pub total_supply: u64,
}

/// Versioned logical state checkpoint payload. Disk framing, atomic file
/// replacement and block-height binding belong to the node storage layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateSnapshot {
    pub version: u16,
    pub chain_id: u64,
    pub protocol_version: u16,
    pub fee_per_transaction: u64,
    pub max_supply: u64,
    pub accounts: BTreeMap<String, AccountState>,
    pub total_supply: u64,
    pub state_root: String,
}

pub const STATE_SNAPSHOT_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateMachine {
    config: ExecutionConfig,
    accounts: BTreeMap<String, AccountState>,
    total_supply: u64,
}

impl StateMachine {
    /// Creates genesis state from allocations, rejecting duplicate/empty
    /// accounts and allocations above the configured supply cap.
    pub fn from_genesis(
        config: ExecutionConfig,
        allocations: impl IntoIterator<Item = (String, u64)>,
    ) -> Result<Self, StateError> {
        let mut accounts = BTreeMap::new();
        let mut total_supply = 0u64;
        for (address, balance) in allocations {
            if address.trim().is_empty() { return Err(StateError::EmptyAddress); }
            if accounts.contains_key(&address) { return Err(StateError::DuplicateGenesisAccount); }
            total_supply = total_supply.checked_add(balance).ok_or(StateError::ArithmeticOverflow)?;
            accounts.insert(address, AccountState { balance, nonce: 0 });
        }
        if total_supply > config.max_supply { return Err(StateError::SupplyCapExceeded); }
        Ok(Self { config, accounts, total_supply })
    }

    pub fn account(&self, address: &str) -> AccountState {
        self.accounts.get(address).copied().unwrap_or_default()
    }

    pub fn total_supply(&self) -> u64 { self.total_supply }

    /// Returns the configured chain identifier for authenticated execution.
    pub fn chain_id(&self) -> u64 { self.config.chain.chain_id }

    pub fn state_root(&self) -> String {
        let accounts = self.accounts.iter().map(|(address, account)| {
            (address.clone(), (account.balance, account.nonce))
        }).collect();
        canonical::account_state_root(
            self.config.chain.chain_id,
            self.config.chain.protocol_version,
            self.total_supply,
            &accounts,
        ).expect("validated account state must have canonical encoding")
    }

    /// Applies a block atomically: any invalid transaction rejects the entire
    /// block and leaves the original state unchanged.
    pub fn apply_block(
        &mut self,
        transactions: &[Transaction],
        expected_state_root: Option<&str>,
    ) -> Result<StateTransition, StateError> {
        let mut next = self.clone();
        let mut receipts = Vec::with_capacity(transactions.len());
        let mut seen_ids = BTreeSet::new();

        for tx in transactions {
            tx.validate_basic(self.config.chain.chain_id).map_err(|error| StateError::Protocol(error.to_string()))?;
            let tx_id = tx.id().map_err(|error| StateError::Protocol(error.to_string()))?;
            if !seen_ids.insert(tx_id.clone()) { return Err(StateError::DuplicateTransaction); }
            if tx.sender == tx.recipient { return Err(StateError::SelfTransfer); }

            let sender = next.accounts.get(&tx.sender).copied().unwrap_or_default();
            let expected_nonce = sender.nonce.checked_add(1).ok_or(StateError::ArithmeticOverflow)?;
            if tx.nonce != expected_nonce {
                return Err(StateError::InvalidNonce { expected: expected_nonce, actual: tx.nonce });
            }
            if tx.fee != next.config.fee_per_transaction { return Err(StateError::Protocol("transaction fee does not match execution policy".into())); }
            let debit = tx.amount.checked_add(tx.fee)
                .ok_or(StateError::ArithmeticOverflow)?;
            if sender.balance < debit { return Err(StateError::InsufficientBalance); }

            let recipient = next.accounts.get(&tx.recipient).copied().unwrap_or_default();
            let recipient_balance = recipient.balance.checked_add(tx.amount)
                .ok_or(StateError::ArithmeticOverflow)?;

            next.accounts.insert(tx.sender.clone(), AccountState {
                balance: sender.balance - debit,
                nonce: tx.nonce,
            });
            next.accounts.insert(tx.recipient.clone(), AccountState {
                balance: recipient_balance,
                nonce: recipient.nonce,
            });

            // Fees are burned in this initial deterministic policy.
            next.total_supply = next.total_supply.checked_sub(tx.fee)
                .ok_or(StateError::ArithmeticOverflow)?;

            receipts.push(ExecutionReceipt {
                transaction_id: tx_id,
                sender: tx.sender.clone(),
                recipient: tx.recipient.clone(),
                amount: tx.amount,
                fee: tx.fee,
                sender_nonce: tx.nonce,
            });
        }

        let root = next.state_root();
        if let Some(expected) = expected_state_root {
            if root != expected { return Err(StateError::StateRootMismatch); }
        }
        let total_supply = next.total_supply;
        *self = next;
        Ok(StateTransition { receipts, state_root: root, total_supply })
    }

    /// Produces a versioned logical checkpoint. This is not yet a disk snapshot.
    pub fn to_snapshot(&self) -> StateSnapshot {
        StateSnapshot {
            version: STATE_SNAPSHOT_VERSION,
            chain_id: self.config.chain.chain_id,
            protocol_version: self.config.chain.protocol_version,
            fee_per_transaction: self.config.fee_per_transaction,
            max_supply: self.config.max_supply,
            accounts: self.accounts.clone(),
            total_supply: self.total_supply,
            state_root: self.state_root(),
        }
    }

    /// Restores a logical checkpoint only when its configuration, supply and
    /// recomputed state root match the caller's trusted chain configuration.
    pub fn from_snapshot(
        config: ExecutionConfig,
        snapshot: StateSnapshot,
    ) -> Result<Self, StateError> {
        if snapshot.version != STATE_SNAPSHOT_VERSION {
            return Err(StateError::UnsupportedSnapshotVersion(snapshot.version));
        }
        if snapshot.chain_id != config.chain.chain_id
            || snapshot.protocol_version != config.chain.protocol_version
            || snapshot.fee_per_transaction != config.fee_per_transaction
            || snapshot.max_supply != config.max_supply
        {
            return Err(StateError::SnapshotConfigMismatch);
        }

        let mut computed_supply = 0u64;
        for (address, account) in &snapshot.accounts {
            if address.trim().is_empty() {
                return Err(StateError::EmptyAddress);
            }
            computed_supply = computed_supply
                .checked_add(account.balance)
                .ok_or(StateError::ArithmeticOverflow)?;
        }
        if computed_supply != snapshot.total_supply || computed_supply > config.max_supply {
            return Err(StateError::SnapshotSupplyMismatch);
        }

        let state = Self {
            config,
            accounts: snapshot.accounts,
            total_supply: snapshot.total_supply,
        };
        if state.state_root() != snapshot.state_root {
            return Err(StateError::SnapshotRootMismatch);
        }
        Ok(state)
    }

    pub fn accounts(&self) -> &BTreeMap<String, AccountState> { &self.accounts }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StateError {
    #[error("invalid protocol transaction: {0}")]
    Protocol(String),
    #[error("account address is empty")]
    EmptyAddress,
    #[error("duplicate genesis account")]
    DuplicateGenesisAccount,
    #[error("genesis allocations exceed maximum supply")]
    SupplyCapExceeded,
    #[error("integer arithmetic overflow")]
    ArithmeticOverflow,
    #[error("sender balance is insufficient for amount and fee")]
    InsufficientBalance,
    #[error("invalid nonce: expected {expected}, got {actual}")]
    InvalidNonce { expected: u64, actual: u64 },
    #[error("sender and recipient must differ")]
    SelfTransfer,
    #[error("duplicate transaction in block")]
    DuplicateTransaction,
    #[error("computed state root does not match block header")]
    StateRootMismatch,
    #[error("unsupported state snapshot version: {0}")]
    UnsupportedSnapshotVersion(u16),
    #[error("state snapshot configuration does not match the active chain")]
    SnapshotConfigMismatch,
    #[error("state snapshot supply does not match its account balances")]
    SnapshotSupplyMismatch,
    #[error("state snapshot root does not match its account data")]
    SnapshotRootMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn tx(sender: &str, recipient: &str, amount: u64, nonce: u64) -> Transaction {
        Transaction {
            chain_id: 71, sender: sender.into(), recipient: recipient.into(),
            amount, fee: 2, nonce, data: BTreeMap::new(),
        }
    }

    fn state() -> StateMachine {
        StateMachine::from_genesis(
            ExecutionConfig::new(ChainConfig::new(71), 2, 1_000),
            vec![("alice".into(), 100), ("bob".into(), 10)],
        ).unwrap()
    }

    #[test]
    fn transfer_updates_balances_nonce_and_burns_fee() {
        let mut s = state();
        let result = s.apply_block(&[tx("alice", "bob", 25, 1)], None).unwrap();
        assert_eq!(s.account("alice"), AccountState { balance: 73, nonce: 1 });
        assert_eq!(s.account("bob").balance, 35);
        assert_eq!(result.total_supply, 108);
        assert_eq!(result.state_root, s.state_root());
    }

    #[test]
    fn invalid_transaction_rolls_back_entire_block() {
        let mut s = state();
        let before = s.state_root();
        let result = s.apply_block(&[
            tx("alice", "bob", 10, 1),
            tx("alice", "bob", 10, 3),
        ], None);
        assert!(matches!(result, Err(StateError::InvalidNonce { .. })));
        assert_eq!(s.state_root(), before);
    }

    #[test]
    fn wrong_expected_root_rejects_without_mutating_state() {
        let mut s = state();
        let before = s.state_root();
        assert_eq!(
            s.apply_block(&[tx("alice", "bob", 1, 1)], Some("wrong-root")),
            Err(StateError::StateRootMismatch)
        );
        assert_eq!(s.state_root(), before);
    }

    #[test]
    fn state_snapshot_round_trip_checks_configuration_and_integrity() {
        let original = state();
        let snapshot = original.to_snapshot();
        let restored = StateMachine::from_snapshot(
            ExecutionConfig::new(ChainConfig::new(71), 2, 1_000),
            snapshot.clone(),
        ).unwrap();
        assert_eq!(restored.state_root(), original.state_root());
        assert_eq!(restored.total_supply(), original.total_supply());

        let mut wrong_root = snapshot.clone();
        wrong_root.state_root = "tampered".into();
        assert_eq!(
            StateMachine::from_snapshot(
                ExecutionConfig::new(ChainConfig::new(71), 2, 1_000),
                wrong_root,
            ),
            Err(StateError::SnapshotRootMismatch)
        );

        assert_eq!(
            StateMachine::from_snapshot(
                ExecutionConfig::new(ChainConfig::new(72), 2, 1_000),
                snapshot,
            ),
            Err(StateError::SnapshotConfigMismatch)
        );
    }

    #[test]
    fn deterministic_root_is_independent_of_allocation_input_order() {
        let cfg = ExecutionConfig::new(ChainConfig::new(71), 0, 1_000);
        let a = StateMachine::from_genesis(cfg.clone(), vec![("alice".into(), 7), ("bob".into(), 8)]).unwrap();
        let b = StateMachine::from_genesis(cfg, vec![("bob".into(), 8), ("alice".into(), 7)]).unwrap();
        assert_eq!(a.state_root(), b.state_root());
    }
}
