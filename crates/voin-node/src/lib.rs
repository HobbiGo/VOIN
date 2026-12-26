//! Legacy reference-only journal for committed block references.
//! The canonical development storage path is NodeLedger + BlockStore + DiskSnapshotStore.
//! This older journal stores references only and is not the authoritative full-block ledger.

use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use thiserror::Error;

pub mod block_store;
pub mod consensus_safety;
pub mod consensus_evidence;
pub mod consensus_runtime;
pub mod consensus_driver;
pub mod round_change_intent;
pub mod peer_supervision;
pub mod peer_replay;
pub mod health;
pub mod p2p;
pub mod ledger;
pub mod rpc;
pub mod snapshot_store;
pub mod transport;
pub mod validator_daemon;
pub mod validator_config;
pub mod validator_keys;
pub mod software_key_store;
pub mod external_signer;

#[cfg(feature = "dev-consensus-harness")]
pub mod dev_consensus_harness;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitRecord {
    pub height: u64,
    pub block_hash: String,
    pub parent_hash: String,
}

pub struct LedgerJournal {
    path: PathBuf,
    file: File,
    last: Option<CommitRecord>,
}

impl LedgerJournal {
    pub fn open(path: impl AsRef<Path>, genesis_hash: &str) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(StorageError::Io)?;
            }
        }
        let read_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(StorageError::Io)?;
        let mut last: Option<CommitRecord> = None;
        for line in BufReader::new(&read_file).lines() {
            let line = line.map_err(StorageError::Io)?;
            if line.trim().is_empty() {
                continue;
            }
            let record: CommitRecord =
                serde_json::from_str(&line).map_err(StorageError::Json)?;
            validate_link(last.as_ref(), &record, genesis_hash)?;
            last = Some(record);
        }
        let file = OpenOptions::new()
            .append(true)
            .read(true)
            .open(&path)
            .map_err(StorageError::Io)?;
        Ok(Self { path, file, last })
    }

    pub fn append_commit(
        &mut self,
        record: CommitRecord,
        genesis_hash: &str,
    ) -> Result<(), StorageError> {
        validate_link(self.last.as_ref(), &record, genesis_hash)?;
        let mut bytes = serde_json::to_vec(&record).map_err(StorageError::Json)?;
        bytes.push(b'\n');
        self.file.write_all(&bytes).map_err(StorageError::Io)?;
        self.file.sync_data().map_err(StorageError::Io)?;
        self.last = Some(record);
        Ok(())
    }

    pub fn last_commit(&self) -> Option<&CommitRecord> {
        self.last.as_ref()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn validate_link(
    previous: Option<&CommitRecord>,
    next: &CommitRecord,
    genesis_hash: &str,
) -> Result<(), StorageError> {
    let expected_height = previous.map_or(1, |p| p.height.saturating_add(1));
    let expected_parent = previous.map_or(genesis_hash, |p| p.block_hash.as_str());
    if next.height != expected_height {
        return Err(StorageError::InvalidHeight);
    }
    if next.parent_hash != expected_parent {
        return Err(StorageError::InvalidParent);
    }
    if next.block_hash.trim().is_empty() {
        return Err(StorageError::EmptyBlockHash);
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("journal I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("journal JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("journal record height is not sequential")]
    InvalidHeight,
    #[error("journal record parent hash does not match")]
    InvalidParent,
    #[error("journal block hash is empty")]
    EmptyBlockHash,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "voin-journal-{}-{}.log",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ))
    }

    #[test]
    fn journal_survives_reopen_and_rejects_wrong_parent() {
        let p = path();
        let _ = std::fs::remove_file(&p);
        {
            let mut j = LedgerJournal::open(&p, "genesis").unwrap();
            j.append_commit(
                CommitRecord {
                    height: 1,
                    block_hash: "h1".into(),
                    parent_hash: "genesis".into(),
                },
                "genesis",
            )
            .unwrap();
            assert!(matches!(
                j.append_commit(
                    CommitRecord {
                        height: 2,
                        block_hash: "h2".into(),
                        parent_hash: "wrong".into()
                    },
                    "genesis"
                ),
                Err(StorageError::InvalidParent)
            ));
        }
        {
            let j = LedgerJournal::open(&p, "genesis").unwrap();
            assert_eq!(j.last_commit().unwrap().height, 1);
            assert_eq!(j.last_commit().unwrap().block_hash, "h1");
        }
        let _ = std::fs::remove_file(p);
    }
}
