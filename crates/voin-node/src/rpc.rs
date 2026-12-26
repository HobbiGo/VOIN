//! Transport-neutral Rust L1 transaction RPC boundary.
//!
//! HTTP/gRPC servers should pass the raw request body here before any mempool,
//! state, or storage operation. This module validates payload shape, chain ID,
//! and account-authorized signatures; it does not itself persist or finalize
//! transactions. The signature policy map must come from authenticated,
//! consensus-bound state before public-network use.

use std::collections::BTreeMap;

use thiserror::Error;
use voin_core::{
    signature::{
        parse_network_signed_transaction_json, verify_signed_transaction,
        AccountSignaturePolicy, SignatureError, SignedTransaction,
    },
    ProtocolError,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedTransactionSubmission {
    pub signed_transaction: SignedTransaction,
    pub transaction_id: String,
}

pub fn decode_and_verify_transaction_submission(
    input: &str,
    expected_chain_id: u64,
    policies: &BTreeMap<String, AccountSignaturePolicy>,
) -> Result<VerifiedTransactionSubmission, TransactionRpcError> {
    let signed_transaction = parse_network_signed_transaction_json(input)?;
    let sender = signed_transaction.transaction.sender.clone();
    let policy = policies
        .get(&sender)
        .ok_or(TransactionRpcError::MissingAccountPolicy)?;
    verify_signed_transaction(&signed_transaction, policy, expected_chain_id)?;
    let transaction_id = signed_transaction.transaction.id()?;
    Ok(VerifiedTransactionSubmission {
        signed_transaction,
        transaction_id,
    })
}

#[derive(Debug, Error)]
pub enum TransactionRpcError {
    #[error("strict transaction request decoding failed: {0}")]
    Decode(#[from] SignatureError),
    #[error("sender has no authenticated account signature policy")]
    MissingAccountPolicy,
    #[error("transaction protocol validation failed: {0}")]
    Protocol(#[from] ProtocolError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_account_policy_before_admission() {
        let payload = r#"{"transaction":{"chain_id":71,"sender":"alice","recipient":"bob","amount":1,"fee":0,"nonce":1,"data":{}},"signatures":[{"version":1,"algorithm":"ecdsa_secp256k1_sha256_v1","public_key":"00","signature":"00"}]}"#;
        let policies = BTreeMap::new();
        assert!(matches!(
            decode_and_verify_transaction_submission(payload, 71, &policies),
            Err(TransactionRpcError::MissingAccountPolicy)
        ));
    }

    #[test]
    fn rejects_unknown_or_missing_json_fields_at_rpc_boundary() {
        let payload = r#"{"transaction":{"chain_id":71,"sender":"alice","recipient":"bob","amount":1,"nonce":1,"data":{}},"signatures":[]}"#;
        let policies = BTreeMap::new();
        assert!(matches!(
            decode_and_verify_transaction_submission(payload, 71, &policies),
            Err(TransactionRpcError::Decode(SignatureError::InvalidNetworkPayload))
        ));
    }
}
