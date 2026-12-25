//! VOIN canonical binary protocol v1.
//! JSON is never used as a source of protocol hashes.
use crate::{BlockHeader, Transaction};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAGIC: &[u8; 4] = b"VOIN";
const VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodingError {
    EmptyAddress, EmptyProposer, LengthOverflow, IntegerOverflow, InvalidHash, TooManyEntries,
}

fn put_u16(out: &mut Vec<u8>, n: usize) -> Result<(), EncodingError> {
    let n = u16::try_from(n).map_err(|_| EncodingError::LengthOverflow)?;
    out.extend_from_slice(&n.to_be_bytes()); Ok(())
}
fn put_u32(out: &mut Vec<u8>, n: usize) -> Result<(), EncodingError> {
    let n = u32::try_from(n).map_err(|_| EncodingError::TooManyEntries)?;
    out.extend_from_slice(&n.to_be_bytes()); Ok(())
}
fn put_string(out: &mut Vec<u8>, value: &str) -> Result<(), EncodingError> {
    put_u16(out, value.len())?; out.extend_from_slice(value.as_bytes()); Ok(())
}
fn hash32(hex_value: &str) -> Result<[u8; 32], EncodingError> {
    let bytes = hex::decode(hex_value).map_err(|_| EncodingError::InvalidHash)?;
    bytes.try_into().map_err(|_| EncodingError::InvalidHash)
}

pub fn encode_transaction(tx: &Transaction) -> Result<Vec<u8>, EncodingError> {
    if tx.sender.trim().is_empty() || tx.recipient.trim().is_empty() { return Err(EncodingError::EmptyAddress); }
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC); out.push(1); out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&tx.chain_id.to_be_bytes());
    put_string(&mut out, &tx.sender)?; put_string(&mut out, &tx.recipient)?;
    out.extend_from_slice(&tx.amount.to_be_bytes());
    out.extend_from_slice(&tx.fee.to_be_bytes());
    out.extend_from_slice(&tx.nonce.to_be_bytes());
    put_u16(&mut out, tx.data.len())?;
    for (key, value) in &tx.data { put_string(&mut out, key)?; put_string(&mut out, value)?; }
    Ok(out)
}
pub fn transaction_id(tx: &Transaction) -> Result<String, EncodingError> {
    let bytes = encode_transaction(tx)?;
    let mut h = Sha256::new(); h.update(b"VOIN:TXID:v1\0"); h.update(bytes);
    Ok(hex::encode(h.finalize()))
}
pub fn transaction_merkle_root(txs: &[Transaction]) -> Result<String, EncodingError> {
    if txs.is_empty() { return Ok(hex::encode(Sha256::digest(b"VOIN:MERKLE:EMPTY:v1\0"))); }
    let mut level = Vec::with_capacity(txs.len());
    for tx in txs {
        let id = hex::decode(transaction_id(tx)?).map_err(|_| EncodingError::InvalidHash)?;
        let mut h = Sha256::new(); h.update([0]); h.update(id); level.push(h.finalize().to_vec());
    }
    while level.len() > 1 {
        if level.len() % 2 == 1 { level.push(level.last().cloned().ok_or(EncodingError::InvalidHash)?); }
        let mut next = Vec::with_capacity(level.len()/2);
        for pair in level.chunks_exact(2) {
            let mut h = Sha256::new(); h.update([1]); h.update(&pair[0]); h.update(&pair[1]); next.push(h.finalize().to_vec());
        }
        level = next;
    }
    Ok(hex::encode(&level[0]))
}
pub fn encode_block_header(header: &BlockHeader) -> Result<Vec<u8>, EncodingError> {
    if header.proposer.trim().is_empty() { return Err(EncodingError::EmptyProposer); }
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC); out.push(2); out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&header.chain_id.to_be_bytes());
    out.extend_from_slice(&header.protocol_version.to_be_bytes());
    out.extend_from_slice(&header.height.to_be_bytes());
    out.extend_from_slice(&hash32(&header.parent_hash)?);
    out.extend_from_slice(&header.timestamp_ms.to_be_bytes());
    put_string(&mut out, &header.proposer)?;
    out.extend_from_slice(&hash32(&header.transactions_root)?);
    out.extend_from_slice(&hash32(&header.state_root)?);
    Ok(out)
}
pub fn block_hash(header: &BlockHeader) -> Result<String, EncodingError> {
    let bytes = encode_block_header(header)?;
    let mut h = Sha256::new(); h.update(b"VOIN:BLOCK:v1\0"); h.update(bytes);
    Ok(hex::encode(h.finalize()))
}
pub fn encode_account_state(
    chain_id: u64,
    protocol_version: u16,
    total_supply: u64,
    accounts: &BTreeMap<String, (u64, u64)>,
) -> Result<Vec<u8>, EncodingError> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(3);
    out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&chain_id.to_be_bytes());
    out.extend_from_slice(&protocol_version.to_be_bytes());
    out.extend_from_slice(&total_supply.to_be_bytes());
    put_u32(&mut out, accounts.len())?;
    for (address, (balance, nonce)) in accounts {
        if address.trim().is_empty() {
            return Err(EncodingError::EmptyAddress);
        }
        put_string(&mut out, address)?;
        out.extend_from_slice(&balance.to_be_bytes());
        out.extend_from_slice(&nonce.to_be_bytes());
    }
    Ok(out)
}

pub fn account_state_root(
    chain_id: u64,
    protocol_version: u16,
    total_supply: u64,
    accounts: &BTreeMap<String, (u64, u64)>,
) -> Result<String, EncodingError> {
    let encoded = encode_account_state(chain_id, protocol_version, total_supply, accounts)?;
    let mut h = Sha256::new();
    h.update(b"VOIN:STATE:v1\0");
    h.update(encoded);
    Ok(hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeMap;

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../../../tests/vectors/canonical_v1.json")).unwrap()
    }
    fn tx(fields: &Value) -> Transaction {
        Transaction {
            chain_id: fields["chain_id"].as_u64().unwrap(),
            sender: fields["sender"].as_str().unwrap().into(),
            recipient: fields["recipient"].as_str().unwrap().into(),
            amount: fields["amount"].as_u64().unwrap(),
            fee: fields["fee"].as_u64().unwrap(),
            nonce: fields["nonce"].as_u64().unwrap(),
            data: fields["data"].as_object().unwrap().iter()
                .map(|(k,v)| (k.clone(), v.as_str().unwrap().to_owned())).collect(),
        }
    }

    #[test]
    fn rust_matches_shared_transaction_vectors() {
        let v = vectors();
        for key in ["transaction_simple", "transaction_fee_nonce"] {
            let item = &v[key];
            let transaction = tx(&item["fields"]);
            assert_eq!(hex::encode(encode_transaction(&transaction).unwrap()), item["encoded_hex"].as_str().unwrap());
            assert_eq!(transaction_id(&transaction).unwrap(), item["transaction_id"].as_str().unwrap());
        }
    }

    #[test]
    fn rust_matches_shared_merkle_block_and_state_vectors() {
        let v = vectors();
        let txs = [tx(&v["transaction_simple"]["fields"]), tx(&v["transaction_fee_nonce"]["fields"])];
        assert_eq!(transaction_merkle_root(&txs).unwrap(), v["merkle"]["root"].as_str().unwrap());

        let h = &v["block_header"]["fields"];
        let header = BlockHeader {
            chain_id: h["chain_id"].as_u64().unwrap(),
            protocol_version: h["protocol_version"].as_u64().unwrap() as u16,
            height: h["height"].as_u64().unwrap(),
            parent_hash: h["parent_hash"].as_str().unwrap().into(),
            timestamp_ms: h["timestamp_ms"].as_u64().unwrap(),
            proposer: h["proposer"].as_str().unwrap().into(),
            transactions_root: h["transactions_root"].as_str().unwrap().into(),
            state_root: h["state_root"].as_str().unwrap().into(),
        };
        assert_eq!(hex::encode(encode_block_header(&header).unwrap()), v["block_header"]["encoded_hex"].as_str().unwrap());
        assert_eq!(block_hash(&header).unwrap(), v["block_header"]["block_hash"].as_str().unwrap());

        let a = &v["account_state"]["fields"];
        let accounts: BTreeMap<String, (u64,u64)> = a["accounts"].as_object().unwrap().iter().map(|(k,v)| {
            (k.clone(), (v["balance"].as_u64().unwrap(), v["nonce"].as_u64().unwrap()))
        }).collect();
        let chain_id = a["chain_id"].as_u64().unwrap();
        let version = a["protocol_version"].as_u64().unwrap() as u16;
        let supply = a["total_supply"].as_u64().unwrap();
        assert_eq!(hex::encode(encode_account_state(chain_id, version, supply, &accounts).unwrap()),
            v["account_state"]["encoded_hex"].as_str().unwrap());
        assert_eq!(account_state_root(chain_id, version, supply, &accounts).unwrap(),
            v["account_state"]["state_root"].as_str().unwrap());
    }

    #[test]
    fn required_json_fields_and_unsigned_overflow_are_rejected() {
        #[derive(serde::Deserialize)]
        struct StrictTransactionInput {
            chain_id: u64,
            sender: String,
            recipient: String,
            amount: u64,
            fee: u64,
            nonce: u64,
            data: BTreeMap<String, String>,
        }
        let valid = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":1,"fee":0,"nonce":1,"data":{}}"#;
        let parsed = serde_json::from_str::<StrictTransactionInput>(valid).unwrap();
        assert_eq!(parsed.chain_id, 71);
        assert_eq!(parsed.sender, "a");
        assert_eq!(parsed.recipient, "b");
        assert_eq!(parsed.amount, 1);
        assert_eq!(parsed.fee, 0);
        assert_eq!(parsed.nonce, 1);
        assert!(parsed.data.is_empty());

        let missing = r#"{"chain_id":71,"sender":"a","amount":1,"fee":0,"nonce":1,"data":{}}"#;
        assert!(serde_json::from_str::<StrictTransactionInput>(missing).is_err());
        let overflow = r#"{"chain_id":71,"sender":"a","recipient":"b","amount":18446744073709551616,"fee":0,"nonce":1,"data":{}}"#;
        assert!(serde_json::from_str::<StrictTransactionInput>(overflow).is_err());
    }

    #[test]
    fn invalid_fields_and_lengths_fail_closed() {
        let mut t = tx(&vectors()["transaction_simple"]["fields"]);
        t.sender.clear();
        assert_eq!(encode_transaction(&t), Err(EncodingError::EmptyAddress));
        let mut t = tx(&vectors()["transaction_simple"]["fields"]);
        t.sender = "a".repeat(65_536);
        assert_eq!(encode_transaction(&t), Err(EncodingError::LengthOverflow));
        assert_eq!(hash32("abcd"), Err(EncodingError::InvalidHash));
    }
}
