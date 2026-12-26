//! Restart-safe append-only storage for complete VOIN blocks.
//!
//! New records use a versioned checksum envelope. Legacy plain-Block JSONL
//! records remain readable so an in-place upgrade does not strand existing
//! development data. A final unterminated record is treated as an interrupted
//! append and truncated; malformed newline-terminated records fail closed.
//!
//! This is still development storage, not a production validator database.
//! Snapshots, compaction, bounded replay, fault injection, and formal recovery
//! testing remain release gates.

use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_core::{Block, ChainConfig, ProtocolError};

const RECORD_VERSION: u16 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct StoredBlockRecord {
    record_version: u16,
    block: Block,
    checksum: String,
}

pub struct BlockStore {
    path: PathBuf,
    file: File,
    config: ChainConfig,
    genesis_hash: String,
    blocks: Vec<Block>,
    last_hash: String,
    last_timestamp_ms: u64,
    poisoned: bool,
}

impl BlockStore {
    /// Opens or creates a block log, obtains an exclusive process lock, and
    /// replays all committed records. Only a torn final (non-newline-terminated)
    /// append is recoverable automatically; committed corruption fails closed.
    pub fn open(
        path: impl AsRef<Path>,
        config: ChainConfig,
        genesis_hash: impl Into<String>,
        genesis_timestamp_ms: u64,
    ) -> Result<Self, BlockStoreError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(BlockStoreError::Io)?;
            }
        }

        let mut file = OpenOptions::new()
            .read(true)
            .create(true)
            .append(true)
            .open(&path)
            .map_err(BlockStoreError::Io)?;

        file.try_lock_exclusive().map_err(|error| {
            if error.kind() == std::io::ErrorKind::WouldBlock {
                BlockStoreError::AlreadyOpen
            } else {
                BlockStoreError::Io(error)
            }
        })?;

        let genesis_hash = genesis_hash.into();
        if genesis_hash.trim().is_empty() {
            return Err(BlockStoreError::EmptyGenesisHash);
        }

        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(0)).map_err(BlockStoreError::Io)?;
        file.read_to_end(&mut bytes).map_err(BlockStoreError::Io)?;

        // A record is committed only when its terminating newline is present.
        // Discard only the final incomplete tail; never skip bad complete rows.
        if !bytes.is_empty() && bytes.last() != Some(&b'\n') {
            let committed_len = bytes
                .iter()
                .rposition(|byte| *byte == b'\n')
                .map_or(0, |index| index + 1);
            file.set_len(committed_len as u64).map_err(BlockStoreError::Io)?;
            file.sync_data().map_err(BlockStoreError::Io)?;
            bytes.truncate(committed_len);
        }

        let mut blocks = Vec::new();
        let mut last_hash = genesis_hash.clone();
        let mut last_timestamp_ms = genesis_timestamp_ms;

        if !bytes.is_empty() {
            let record_count = bytes.split(|byte| *byte == b'\n').count();
            for (index, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
                if line.is_empty() {
                    if index + 1 == record_count && bytes.last() == Some(&b'\n') {
                        continue;
                    }
                    return Err(BlockStoreError::EmptyRecord);
                }
                let block = decode_record(line)?;
            let expected_height = (blocks.len() as u64).saturating_add(1);
            block
                .validate_basic(&config, expected_height, &last_hash, last_timestamp_ms)
                .map_err(BlockStoreError::Protocol)?;
            last_hash = block.hash().map_err(BlockStoreError::Protocol)?;
            last_timestamp_ms = block.header.timestamp_ms;
                blocks.push(block);
            }
        }

        file.seek(SeekFrom::End(0)).map_err(BlockStoreError::Io)?;

        Ok(Self {
            path,
            file,
            config,
            genesis_hash,
            blocks,
            last_hash,
            last_timestamp_ms,
            poisoned: false,
        })
    }

    /// Validates, writes, and syncs a checksummed record before changing memory.
    /// Any write/sync failure poisons this handle; reopen and replay before retry.
    pub fn append(&mut self, block: Block) -> Result<String, BlockStoreError> {
        if self.poisoned {
            return Err(BlockStoreError::Poisoned);
        }

        let expected_height = (self.blocks.len() as u64).saturating_add(1);
        block
            .validate_basic(
                &self.config,
                expected_height,
                &self.last_hash,
                self.last_timestamp_ms,
            )
            .map_err(BlockStoreError::Protocol)?;

        let block_hash = block.hash().map_err(BlockStoreError::Protocol)?;
        let block_bytes = serde_json::to_vec(&block).map_err(BlockStoreError::Json)?;
        let checksum = checksum(&block_bytes);
        let record = StoredBlockRecord {
            record_version: RECORD_VERSION,
            block: block.clone(),
            checksum,
        };
        let mut bytes = serde_json::to_vec(&record).map_err(BlockStoreError::Json)?;
        bytes.push(b'\n');

        if let Err(error) = self.file.write_all(&bytes) {
            self.poisoned = true;
            return Err(BlockStoreError::Io(error));
        }
        if let Err(error) = self.file.sync_data() {
            self.poisoned = true;
            return Err(BlockStoreError::Io(error));
        }

        self.last_hash = block_hash.clone();
        self.last_timestamp_ms = block.header.timestamp_ms;
        self.blocks.push(block);
        Ok(block_hash)
    }

    pub fn height(&self) -> u64 { self.blocks.len() as u64 }
    pub fn last_hash(&self) -> &str { &self.last_hash }
    pub fn blocks(&self) -> &[Block] { &self.blocks }
    pub fn path(&self) -> &Path { &self.path }
    pub fn genesis_hash(&self) -> &str { &self.genesis_hash }
}

fn checksum(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn decode_record(line: &[u8]) -> Result<Block, BlockStoreError> {
    let value: serde_json::Value =
        serde_json::from_slice(line).map_err(BlockStoreError::Json)?;

    if value.get("record_version").is_none() {
        return decode_legacy_block(value);
    }
    decode_checksummed_record(value)
}

/// Compatibility-only decoder for historical plain-Block JSONL records.
/// Keep this separate from all untrusted network/RPC transaction parsing.
fn decode_legacy_block(value: serde_json::Value) -> Result<Block, BlockStoreError> {
    serde_json::from_value(value).map_err(BlockStoreError::Json)
}

/// Decoder for the current versioned, checksummed storage envelope.
fn decode_checksummed_record(value: serde_json::Value) -> Result<Block, BlockStoreError> {
    let record: StoredBlockRecord =
        serde_json::from_value(value).map_err(BlockStoreError::Json)?;
    if record.record_version != RECORD_VERSION {
        return Err(BlockStoreError::UnsupportedRecordVersion(record.record_version));
    }
    let block_bytes = serde_json::to_vec(&record.block).map_err(BlockStoreError::Json)?;
    if checksum(&block_bytes) != record.checksum {
        return Err(BlockStoreError::ChecksumMismatch);
    }
    Ok(record.block)
}

#[derive(Debug, Error)]
pub enum BlockStoreError {
    #[error("block store I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("block store JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid block: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("genesis hash must not be empty")]
    EmptyGenesisHash,
    #[error("block store is already open by another process")]
    AlreadyOpen,
    #[error("block log contains an empty record")]
    EmptyRecord,
    #[error("block record checksum does not match")]
    ChecksumMismatch,
    #[error("unsupported block record version: {0}")]
    UnsupportedRecordVersion(u16),
    #[error("block store handle is unsafe to reuse after a write or sync failure")]
    Poisoned,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn path() -> PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-block-store-{}-{nonce}.jsonl", std::process::id()))
    }

    fn make_block(height: u64, parent: &str, timestamp_ms: u64) -> Block {
        let mut block = Block {
            header: voin_core::BlockHeader {
                chain_id: 71,
                protocol_version: voin_core::PROTOCOL_VERSION,
                height,
                parent_hash: parent.to_owned(),
                timestamp_ms,
                proposer: "validator-1".to_owned(),
                transactions_root: String::new(),
                state_root: "2222222222222222222222222222222222222222222222222222222222222222".to_owned(),
            },
            transactions: Vec::new(),
        };
        block.header.transactions_root = block.transactions_root().unwrap();
        block
    }

    #[test]
    fn complete_blocks_survive_restart_and_invalid_links_fail() {
        let path = path();
        let config = ChainConfig::new(71);
        let first = make_block(1, "0000000000000000000000000000000000000000000000000000000000000000", 10);
        let first_hash = first.hash().unwrap();

        {
            let mut store = BlockStore::open(&path, config.clone(), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            assert_eq!(store.append(first).unwrap(), first_hash);
            let wrong = make_block(2, "not-the-parent", 11);
            assert!(matches!(
                store.append(wrong),
                Err(BlockStoreError::Protocol(ProtocolError::WrongParent))
            ));
        }
        {
            let store = BlockStore::open(&path, config, "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            assert_eq!(store.height(), 1);
            assert_eq!(store.last_hash(), first_hash);
            assert_eq!(store.blocks().len(), 1);
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn interrupted_final_append_is_truncated_but_committed_blocks_survive() {
        let path = path();
        let block = make_block(1, "0000000000000000000000000000000000000000000000000000000000000000", 10);
        let mut legacy = serde_json::to_vec(&block).unwrap();
        legacy.push(b'\n');
        legacy.extend_from_slice(b"{\"record_version\":1,\"block\":");
        std::fs::write(&path, legacy).unwrap();

        {
            let store = BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            assert_eq!(store.height(), 1);
        }
        let repaired = std::fs::read(&path).unwrap();
        assert_eq!(repaired.last(), Some(&b'\n'));
        assert!(!String::from_utf8_lossy(&repaired).contains("record_version"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn checksum_corruption_fails_closed() {
        let path = path();
        {
            let mut store = BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
            store.append(make_block(1, "0000000000000000000000000000000000000000000000000000000000000000", 10)).unwrap();
        }
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let checksum = value["checksum"].as_str().unwrap().to_owned();
        value["checksum"] = serde_json::Value::String(format!(
            "{}{}",
            if checksum.starts_with('0') { "1" } else { "0" },
            &checksum[1..]
        ));
        std::fs::write(&path, format!("{}\n", value)).unwrap();

        assert!(matches!(
            BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1),
            Err(BlockStoreError::ChecksumMismatch)
        ));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn only_one_writer_can_open_the_same_store() {
        let path = path();
        let first = BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1).unwrap();
        assert!(matches!(
            BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1),
            Err(BlockStoreError::AlreadyOpen)
        ));
        drop(first);
        assert!(BlockStore::open(&path, ChainConfig::new(71), "0000000000000000000000000000000000000000000000000000000000000000", 1).is_ok());
        let _ = std::fs::remove_file(path);
    }
}
