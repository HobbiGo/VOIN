//! Restart-safe append-only storage for complete VOIN blocks.
//!
//! This is an initial local storage milestone. It validates the block sequence
//! and syncs each appended record, but is not yet a production database:
//! checksummed framing, snapshots, compaction, locking, and fault injection
//! remain required before validator deployment.

use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use thiserror::Error;
use voin_core::{Block, ChainConfig, ProtocolError};

pub struct BlockStore {
    path: PathBuf,
    file: File,
    config: ChainConfig,
    genesis_hash: String,
    blocks: Vec<Block>,
    last_hash: String,
    last_timestamp_ms: u64,
}

impl BlockStore {
    /// Opens or creates a block log and replays every stored block.
    /// A malformed or invalid record causes startup to fail closed.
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

        let read_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(BlockStoreError::Io)?;

        let genesis_hash = genesis_hash.into();
        if genesis_hash.trim().is_empty() {
            return Err(BlockStoreError::EmptyGenesisHash);
        }

        let mut blocks = Vec::new();
        let mut last_hash = genesis_hash.clone();
        let mut last_timestamp_ms = genesis_timestamp_ms;

        for line in BufReader::new(&read_file).lines() {
            let line = line.map_err(BlockStoreError::Io)?;
            if line.trim().is_empty() {
                return Err(BlockStoreError::EmptyRecord);
            }
            let block: Block = serde_json::from_str(&line).map_err(BlockStoreError::Json)?;
            let expected_height = (blocks.len() as u64).saturating_add(1);
            block.validate_basic(
                &config,
                expected_height,
                &last_hash,
                last_timestamp_ms,
            ).map_err(BlockStoreError::Protocol)?;
            last_hash = block.hash().map_err(BlockStoreError::Protocol)?;
            last_timestamp_ms = block.header.timestamp_ms;
            blocks.push(block);
        }

        let file = OpenOptions::new()
            .append(true)
            .read(true)
            .open(&path)
            .map_err(BlockStoreError::Io)?;

        Ok(Self {
            path,
            file,
            config,
            genesis_hash,
            blocks,
            last_hash,
            last_timestamp_ms,
        })
    }

    /// Validates and durably appends one complete block.
    pub fn append(&mut self, block: Block) -> Result<String, BlockStoreError> {
        let expected_height = (self.blocks.len() as u64).saturating_add(1);
        block.validate_basic(
            &self.config,
            expected_height,
            &self.last_hash,
            self.last_timestamp_ms,
        ).map_err(BlockStoreError::Protocol)?;

        let block_hash = block.hash().map_err(BlockStoreError::Protocol)?;
        let mut bytes = serde_json::to_vec(&block).map_err(BlockStoreError::Json)?;
        bytes.push(b'\\n');
        self.file.write_all(&bytes).map_err(BlockStoreError::Io)?;
        self.file.sync_data().map_err(BlockStoreError::Io)?;

        self.last_hash = block_hash.clone();
        self.last_timestamp_ms = block.header.timestamp_ms;
        self.blocks.push(block);
        Ok(block_hash)
    }

    pub fn height(&self) -> u64 {
        self.blocks.len() as u64
    }

    pub fn last_hash(&self) -> &str {
        &self.last_hash
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn genesis_hash(&self) -> &str {
        &self.genesis_hash
    }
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
    #[error("block log contains an empty record")]
    EmptyRecord,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, time::{SystemTime, UNIX_EPOCH}};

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
                state_root: "development-state-root".to_owned(),
            },
            transactions: Vec::new(),
        };
        block.header.transactions_root = block.transactions_root().unwrap();
        let _ = BTreeMap::<String, String>::new();
        block
    }

    #[test]
    fn complete_blocks_survive_restart_and_invalid_links_fail() {
        let path = path();
        let config = ChainConfig::new(71);
        let first = make_block(1, "genesis", 10);
        let first_hash = first.hash().unwrap();

        {
            let mut store = BlockStore::open(&path, config.clone(), "genesis", 1).unwrap();
            assert_eq!(store.append(first).unwrap(), first_hash);
            let wrong = make_block(2, "not-the-parent", 11);
            assert!(matches!(
                store.append(wrong),
                Err(BlockStoreError::Protocol(ProtocolError::WrongParent))
            ));
        }

        {
            let store = BlockStore::open(&path, config, "genesis", 1).unwrap();
            assert_eq!(store.height(), 1);
            assert_eq!(store.last_hash(), first_hash);
            assert_eq!(store.blocks().len(), 1);
        }

        let _ = std::fs::remove_file(path);
    }
}
