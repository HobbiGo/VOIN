//! Versioned transaction authentication for VOIN L1.
//!
//! The policy map in this first integration is supplied by the caller. It is
//! NOT yet committed to the consensus state root; do not enable this path on a
//! public production network until key-policy persistence is consensus-bound.

use crate::{canonical, StateError, StateMachine, StateTransition, Transaction};
use k256::ecdsa::{signature::Verifier as _, Signature as EcdsaSignature, VerifyingKey as EcdsaVerifyingKey};
use ml_dsa::{signature::Verifier as _, KeyInit, MlDsa65, Signature as MlDsaSignature, VerifyingKey as MlDsaVerifyingKey};
use thiserror::Error;
use serde::Deserialize;

pub const MAX_NETWORK_TRANSACTION_JSON_BYTES: usize = 64 * 1024;

pub const SIGNING_VERSION_V1: u16 = 1;
pub const MAX_PUBLIC_KEY_BYTES: usize = 4096;
pub const MAX_SIGNATURE_BYTES: usize = 8192;
const TX_DOMAIN: &[u8] = b"VOIN:TX-SIGN:v1\0";
const MIGRATION_DOMAIN: &[u8] = b"VOIN:WALLET-MIGRATION:v1\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    EcdsaSecp256k1Sha256V1,
    MlDsa65Fips204V1,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureEntry {
    pub version: u16,
    pub algorithm: SignatureAlgorithm,
    pub public_key: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTransaction {
    pub transaction: Transaction,
    pub signatures: Vec<SignatureEntry>,
}

/// The expected key and algorithm are selected by authenticated account
/// policy, never by the submitted transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountSignaturePolicy {
    LegacyEcdsa { public_key: Vec<u8> },
    MlDsa65 { public_key: Vec<u8> },
    Hybrid { ecdsa_public_key: Vec<u8>, mldsa_public_key: Vec<u8> },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SignatureError {
    #[error("unsupported signing version")]
    UnsupportedVersion,
    #[error("missing, duplicate, or unexpected signature")]
    SignatureSet,
    #[error("signature algorithm does not match account policy")]
    Downgrade,
    #[error("public key does not match the authorized account key")]
    UnauthorizedKey,
    #[error("public key or signature exceeds protocol size limits")]
    Oversized,
    #[error("malformed or non-canonical ECDSA key/signature")]
    InvalidEcdsaEncoding,
    #[error("ECDSA signature verification failed")]
    InvalidEcdsaSignature,
    #[error("malformed ML-DSA-65 key/signature")]
    InvalidMlDsaEncoding,
    #[error("ML-DSA-65 signature verification failed")]
    InvalidMlDsaSignature,
    #[error("canonical transaction encoding failed")]
    CanonicalEncoding,
    #[error("invalid migration challenge fields")]
    InvalidMigration,
    #[error("wallet has already been migrated")]
    AlreadyMigrated,
    #[error("network transaction JSON exceeds the protocol input limit")]
    NetworkPayloadTooLarge,
    #[error("network transaction JSON has an invalid or unsupported shape")]
    InvalidNetworkPayload,
    #[error("network transaction signature contains invalid hexadecimal data")]
    InvalidNetworkHex,
}

/// Strict JSON boundary for untrusted network/RPC signed-transaction submissions.
/// The JSON envelope is transport only; signature verification still uses the
/// canonical binary transaction signing bytes below.
pub fn parse_network_signed_transaction_json(
    input: &str,
) -> Result<SignedTransaction, SignatureError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NetworkSignatureEntry {
        version: u16,
        algorithm: String,
        public_key: String,
        signature: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NetworkTransactionInput {
        chain_id: u64,
        sender: String,
        recipient: String,
        amount: u64,
        fee: u64,
        nonce: u64,
        data: std::collections::BTreeMap<String, String>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NetworkSignedTransaction {
        transaction: NetworkTransactionInput,
        signatures: Vec<NetworkSignatureEntry>,
    }

    if input.len() > MAX_NETWORK_TRANSACTION_JSON_BYTES {
        return Err(SignatureError::NetworkPayloadTooLarge);
    }
    let parsed: NetworkSignedTransaction =
        serde_json::from_str(input).map_err(|_| SignatureError::InvalidNetworkPayload)?;
    if parsed.signatures.is_empty() || parsed.signatures.len() > 2 {
        return Err(SignatureError::SignatureSet);
    }

    let transaction = Transaction {
        chain_id: parsed.transaction.chain_id,
        sender: parsed.transaction.sender,
        recipient: parsed.transaction.recipient,
        amount: parsed.transaction.amount,
        fee: parsed.transaction.fee,
        nonce: parsed.transaction.nonce,
        data: parsed.transaction.data,
    };

    let mut signatures = Vec::with_capacity(parsed.signatures.len());
    for entry in parsed.signatures {
        let algorithm = match entry.algorithm.as_str() {
            "ecdsa_secp256k1_sha256_v1" => SignatureAlgorithm::EcdsaSecp256k1Sha256V1,
            "ml_dsa_65_fips204_v1" => SignatureAlgorithm::MlDsa65Fips204V1,
            _ => return Err(SignatureError::InvalidNetworkPayload),
        };
        let public_key = hex::decode(entry.public_key)
            .map_err(|_| SignatureError::InvalidNetworkHex)?;
        let signature = hex::decode(entry.signature)
            .map_err(|_| SignatureError::InvalidNetworkHex)?;
        if public_key.len() > MAX_PUBLIC_KEY_BYTES || signature.len() > MAX_SIGNATURE_BYTES {
            return Err(SignatureError::Oversized);
        }
        signatures.push(SignatureEntry {
            version: entry.version,
            algorithm,
            public_key,
            signature,
        });
    }

    Ok(SignedTransaction { transaction, signatures })
}

pub fn transaction_signing_bytes(tx: &Transaction) -> Result<Vec<u8>, SignatureError> {
    let body = canonical::encode_transaction(tx).map_err(|_| SignatureError::CanonicalEncoding)?;
    let mut out = Vec::with_capacity(TX_DOMAIN.len() + 10 + body.len());
    out.extend_from_slice(TX_DOMAIN);
    out.extend_from_slice(&tx.chain_id.to_be_bytes());
    out.extend_from_slice(&crate::PROTOCOL_VERSION.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

fn verify_ecdsa(public_key: &[u8], signature: &[u8], message: &[u8]) -> Result<(), SignatureError> {
    if public_key.len() > MAX_PUBLIC_KEY_BYTES || signature.len() > MAX_SIGNATURE_BYTES {
        return Err(SignatureError::Oversized);
    }
    // VOIN v1 fixes SEC1 compressed keys and 64-byte IEEE-P1363 r||s signatures.
    if public_key.len() != 33 || signature.len() != 64 {
        return Err(SignatureError::InvalidEcdsaEncoding);
    }
    let key = EcdsaVerifyingKey::from_sec1_bytes(public_key)
        .map_err(|_| SignatureError::InvalidEcdsaEncoding)?;
    if key.to_encoded_point(true).as_bytes() != public_key {
        return Err(SignatureError::InvalidEcdsaEncoding);
    }
    let sig = EcdsaSignature::from_slice(signature)
        .map_err(|_| SignatureError::InvalidEcdsaEncoding)?;
    if sig.normalize_s().is_some() {
        return Err(SignatureError::InvalidEcdsaEncoding);
    }
    key.verify(message, &sig).map_err(|_| SignatureError::InvalidEcdsaSignature)
}

fn verify_mldsa65(public_key: &[u8], signature: &[u8], message: &[u8]) -> Result<(), SignatureError> {
    if public_key.len() > MAX_PUBLIC_KEY_BYTES || signature.len() > MAX_SIGNATURE_BYTES {
        return Err(SignatureError::Oversized);
    }
    // FIPS 204 ML-DSA-65 encodings: 1952-byte public key, 3309-byte signature.
    if public_key.len() != 1952 || signature.len() != 3309 {
        return Err(SignatureError::InvalidMlDsaEncoding);
    }
    let key = MlDsaVerifyingKey::<MlDsa65>::new_from_slice(public_key)
        .map_err(|_| SignatureError::InvalidMlDsaEncoding)?;
    let sig = MlDsaSignature::<MlDsa65>::try_from(signature)
        .map_err(|_| SignatureError::InvalidMlDsaEncoding)?;
    key.verify(message, &sig).map_err(|_| SignatureError::InvalidMlDsaSignature)
}

fn verify_entry(
    entry: &SignatureEntry,
    expected_algorithm: SignatureAlgorithm,
    expected_key: &[u8],
    message: &[u8],
) -> Result<(), SignatureError> {
    if entry.version != SIGNING_VERSION_V1 {
        return Err(SignatureError::UnsupportedVersion);
    }
    if entry.algorithm != expected_algorithm {
        return Err(SignatureError::Downgrade);
    }
    if entry.public_key != expected_key {
        return Err(SignatureError::UnauthorizedKey);
    }
    match entry.algorithm {
        SignatureAlgorithm::EcdsaSecp256k1Sha256V1 => verify_ecdsa(&entry.public_key, &entry.signature, message),
        SignatureAlgorithm::MlDsa65Fips204V1 => verify_mldsa65(&entry.public_key, &entry.signature, message),
    }
}

pub fn verify_signed_transaction(
    signed: &SignedTransaction,
    policy: &AccountSignaturePolicy,
    expected_chain_id: u64,
) -> Result<(), SignatureError> {
    signed.transaction.validate_basic(expected_chain_id)
        .map_err(|_| SignatureError::CanonicalEncoding)?;
    let message = transaction_signing_bytes(&signed.transaction)?;
    match policy {
        AccountSignaturePolicy::LegacyEcdsa { public_key } => {
            if signed.signatures.len() != 1 { return Err(SignatureError::SignatureSet); }
            verify_entry(&signed.signatures[0], SignatureAlgorithm::EcdsaSecp256k1Sha256V1, public_key, &message)
        }
        AccountSignaturePolicy::MlDsa65 { public_key } => {
            if signed.signatures.len() != 1 { return Err(SignatureError::SignatureSet); }
            verify_entry(&signed.signatures[0], SignatureAlgorithm::MlDsa65Fips204V1, public_key, &message)
        }
        AccountSignaturePolicy::Hybrid { ecdsa_public_key, mldsa_public_key } => {
            if signed.signatures.len() != 2 { return Err(SignatureError::SignatureSet); }
            let mut ecdsa = None;
            let mut mldsa = None;
            for entry in &signed.signatures {
                match entry.algorithm {
                    SignatureAlgorithm::EcdsaSecp256k1Sha256V1 if ecdsa.is_none() => ecdsa = Some(entry),
                    SignatureAlgorithm::MlDsa65Fips204V1 if mldsa.is_none() => mldsa = Some(entry),
                    _ => return Err(SignatureError::SignatureSet),
                }
            }
            verify_entry(ecdsa.ok_or(SignatureError::SignatureSet)?, SignatureAlgorithm::EcdsaSecp256k1Sha256V1, ecdsa_public_key, &message)?;
            verify_entry(mldsa.ok_or(SignatureError::SignatureSet)?, SignatureAlgorithm::MlDsa65Fips204V1, mldsa_public_key, &message)
        }
    }
}

/// Verifies every signature before invoking the existing atomic state
/// transition. Invalid signatures therefore cannot consume nonce or mutate
/// balances. The policy registry itself must be consensus-persisted before
/// production use.
pub fn apply_authenticated_block(
    state: &mut StateMachine,
    signed_transactions: &[SignedTransaction],
    policies: &std::collections::BTreeMap<String, AccountSignaturePolicy>,
    expected_state_root: Option<&str>,
) -> Result<StateTransition, AuthenticatedExecutionError> {
    let chain_id = state.chain_id();
    let mut transactions = Vec::with_capacity(signed_transactions.len());
    for signed in signed_transactions {
        let policy = policies.get(&signed.transaction.sender)
            .ok_or(AuthenticatedExecutionError::MissingPolicy)?;
        verify_signed_transaction(signed, policy, chain_id)?;
        transactions.push(signed.transaction.clone());
    }
    Ok(state.apply_block(&transactions, expected_state_root)?)
}

#[derive(Debug, Error)]
pub enum AuthenticatedExecutionError {
    #[error("sender has no authorized signature policy")]
    MissingPolicy,
    #[error(transparent)]
    Signature(#[from] SignatureError),
    #[error(transparent)]
    State(#[from] StateError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalletMigrationRequest {
    pub chain_id: u64,
    pub migration_nonce: [u8; 32],
    pub old_account: String,
    pub new_account: String,
    pub activation_height: u64,
    pub old_ecdsa_public_key: Vec<u8>,
    pub new_mldsa_public_key: Vec<u8>,
    pub old_ecdsa_signature: Vec<u8>,
    pub new_mldsa_signature: Vec<u8>,
}

pub fn wallet_migration_challenge(req: &WalletMigrationRequest) -> Result<Vec<u8>, SignatureError> {
    if req.old_account.trim().is_empty() || req.new_account.trim().is_empty()
        || req.old_account == req.new_account || req.old_ecdsa_public_key.len() != 33
        || req.new_mldsa_public_key.len() != 1952 || req.new_mldsa_public_key.len() > MAX_PUBLIC_KEY_BYTES {
        return Err(SignatureError::InvalidMigration);
    }
    let mut out = Vec::new();
    out.extend_from_slice(MIGRATION_DOMAIN);
    out.extend_from_slice(&req.chain_id.to_be_bytes());
    out.extend_from_slice(&req.migration_nonce);
    for value in [&req.old_account, &req.new_account] {
        let bytes = value.as_bytes();
        let len = u16::try_from(bytes.len()).map_err(|_| SignatureError::InvalidMigration)?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(bytes);
    }
    out.extend_from_slice(&req.activation_height.to_be_bytes());
    out.extend_from_slice(&(req.old_ecdsa_public_key.len() as u16).to_be_bytes());
    out.extend_from_slice(&req.old_ecdsa_public_key);
    out.extend_from_slice(&(req.new_mldsa_public_key.len() as u16).to_be_bytes());
    out.extend_from_slice(&req.new_mldsa_public_key);
    Ok(out)
}

/// Verifies the old ECDSA ownership proof and new ML-DSA possession proof
/// over exactly the same migration challenge. State persistence and one-time
/// migration-ID storage are deliberately left to the consensus state layer.
pub fn verify_wallet_migration(req: &WalletMigrationRequest) -> Result<(), SignatureError> {
    let challenge = wallet_migration_challenge(req)?;
    verify_ecdsa(&req.old_ecdsa_public_key, &req.old_ecdsa_signature, &challenge)?;
    verify_mldsa65(&req.new_mldsa_public_key, &req.new_mldsa_signature, &challenge)
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::ecdsa::{signature::Signer, SigningKey};
    use std::collections::BTreeMap;
    use crate::{ChainConfig, ExecutionConfig};

    fn tx() -> Transaction {
        Transaction { chain_id: 71, sender: "alice".into(), recipient: "bob".into(),
            amount: 10, fee: 1, nonce: 1, data: BTreeMap::new() }
    }

    fn signed_ecdsa() -> (SignedTransaction, Vec<u8>) {
        let sk = SigningKey::from_bytes((&[7u8; 32]).into()).unwrap();
        let pk = sk.verifying_key().to_encoded_point(true).as_bytes().to_vec();
        let message = transaction_signing_bytes(&tx()).unwrap();
        let sig: EcdsaSignature = sk.sign(&message);
        (SignedTransaction { transaction: tx(), signatures: vec![SignatureEntry {
            version: 1, algorithm: SignatureAlgorithm::EcdsaSecp256k1Sha256V1,
            public_key: pk.clone(), signature: sig.to_bytes().to_vec(),
        }] }, pk)
    }

    #[test]
    fn strict_network_signed_transaction_parser_decodes_and_verifies() {
        let (signed, public_key) = signed_ecdsa();
        let signature = &signed.signatures[0];
        let payload = serde_json::json!({
            "transaction": {
                "chain_id": signed.transaction.chain_id,
                "sender": signed.transaction.sender,
                "recipient": signed.transaction.recipient,
                "amount": signed.transaction.amount,
                "fee": signed.transaction.fee,
                "nonce": signed.transaction.nonce,
                "data": signed.transaction.data,
            },
            "signatures": [{
                "version": 1,
                "algorithm": "ecdsa_secp256k1_sha256_v1",
                "public_key": hex::encode(&signature.public_key),
                "signature": hex::encode(&signature.signature),
            }]
        }).to_string();
        let decoded = parse_network_signed_transaction_json(&payload).unwrap();
        assert_eq!(decoded, signed);
        verify_signed_transaction(
            &decoded,
            &AccountSignaturePolicy::LegacyEcdsa { public_key },
            71,
        ).unwrap();
    }

    #[test]
    fn strict_network_signed_transaction_parser_rejects_unknown_fields_and_oversize() {
        let unknown = r#"{"transaction":{"chain_id":71,"sender":"a","recipient":"b","amount":1,"fee":0,"nonce":1,"data":{}},"signatures":[],"extra":1}"#;
        assert_eq!(
            parse_network_signed_transaction_json(unknown),
            Err(SignatureError::InvalidNetworkPayload)
        );
        assert_eq!(
            parse_network_signed_transaction_json(&" ".repeat(MAX_NETWORK_TRANSACTION_JSON_BYTES + 1)),
            Err(SignatureError::NetworkPayloadTooLarge)
        );
    }

    #[test]
    fn ecdsa_valid_signature_verifies_and_tampering_fails() {
        let (signed, pk) = signed_ecdsa();
        let policy = AccountSignaturePolicy::LegacyEcdsa { public_key: pk };
        assert!(verify_signed_transaction(&signed, &policy, 71).is_ok());
        let mut changed = signed.clone();
        changed.transaction.amount += 1;
        assert!(verify_signed_transaction(&changed, &policy, 71).is_err());
        let mut replay = signed.clone();
        replay.transaction.nonce += 1;
        assert!(verify_signed_transaction(&replay, &policy, 71).is_err());
    }

    #[test]
    fn wrong_chain_and_downgrade_are_rejected() {
        let (signed, pk) = signed_ecdsa();
        let policy = AccountSignaturePolicy::MlDsa65 { public_key: vec![0; 1952] };
        assert_eq!(verify_signed_transaction(&signed, &policy, 71), Err(SignatureError::Downgrade));
        assert!(verify_signed_transaction(&signed, &AccountSignaturePolicy::LegacyEcdsa { public_key: pk }, 1).is_err());
    }

    #[test]
    fn malformed_mldsa_material_is_rejected() {
        assert_eq!(verify_mldsa65(&[0; 1951], &[0; 3309], b"msg"), Err(SignatureError::InvalidMlDsaEncoding));
    }

    #[test]
    fn migration_challenge_binds_every_field_and_is_domain_separated() {
        let req = WalletMigrationRequest { chain_id: 71, migration_nonce: [9; 32],
            old_account: "old".into(), new_account: "new".into(), activation_height: 100,
            old_ecdsa_public_key: vec![2; 33], new_mldsa_public_key: vec![1; 1952], old_ecdsa_signature: vec![], new_mldsa_signature: vec![] };
        let challenge = wallet_migration_challenge(&req).unwrap();
        assert!(challenge.starts_with(MIGRATION_DOMAIN));
        let mut changed = req.clone();
        changed.activation_height += 1;
        assert_ne!(challenge, wallet_migration_challenge(&changed).unwrap());
    }

    #[test]
    fn invalid_signature_cannot_mutate_state() {
        let (mut signed, pk) = signed_ecdsa();
        signed.signatures[0].signature[0] ^= 1;
        let policy = AccountSignaturePolicy::LegacyEcdsa { public_key: pk };
        let mut state = StateMachine::from_genesis(ExecutionConfig::new(ChainConfig::new(71), 1, 1000),
            vec![("alice".into(), 100), ("bob".into(), 0)]).unwrap();
        let before = state.state_root();
        let mut policies = std::collections::BTreeMap::new();
        policies.insert("alice".into(), policy);
        assert!(apply_authenticated_block(&mut state, &[signed], &policies, None).is_err());
        assert_eq!(state.state_root(), before);
    }
}
