//! Atomic, checksummed on-disk state checkpoints.
//!
//! A checkpoint is only a candidate until NodeLedger binds its height/hash/root
//! to the validated block log. The checksum detects accidental corruption; the
//! block-header state root supplies the chain-history binding.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_core::StateSnapshot;

const DISK_SNAPSHOT_VERSION: u16 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotPayload {
    record_version: u16,
    height: u64,
    last_block_hash: String,
    state: StateSnapshot,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotEnvelope {
    payload: SnapshotPayload,
    checksum: String,
}

pub struct DiskSnapshotStore {
    path: PathBuf,
}

impl DiskSnapshotStore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self { path: path.as_ref().to_path_buf() }
    }

    pub fn path(&self) -> &Path { &self.path }

    pub fn load(&self) -> Result<Option<(u64, String, StateSnapshot)>, DiskSnapshotError> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(DiskSnapshotError::Io(error)),
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(DiskSnapshotError::Io)?;
        let envelope: SnapshotEnvelope =
            serde_json::from_slice(&bytes).map_err(DiskSnapshotError::Json)?;
        if envelope.payload.record_version != DISK_SNAPSHOT_VERSION {
            return Err(DiskSnapshotError::UnsupportedVersion(envelope.payload.record_version));
        }
        let canonical = serde_json::to_vec(&envelope.payload).map_err(DiskSnapshotError::Json)?;
        if checksum(&canonical) != envelope.checksum {
            return Err(DiskSnapshotError::ChecksumMismatch);
        }
        if envelope.payload.last_block_hash.trim().is_empty() {
            return Err(DiskSnapshotError::EmptyBlockHash);
        }
        Ok(Some((
            envelope.payload.height,
            envelope.payload.last_block_hash,
            envelope.payload.state,
        )))
    }

    /// Writes to a unique sibling temporary file, syncs it, atomically renames
    /// it over the checkpoint, then syncs the containing directory.
    pub fn save(
        &self,
        height: u64,
        last_block_hash: &str,
        state: StateSnapshot,
    ) -> Result<(), DiskSnapshotError> {
        if last_block_hash.trim().is_empty() {
            return Err(DiskSnapshotError::EmptyBlockHash);
        }
        let parent = self.path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(DiskSnapshotError::Io)?;

        let payload = SnapshotPayload {
            record_version: DISK_SNAPSHOT_VERSION,
            height,
            last_block_hash: last_block_hash.to_owned(),
            state,
        };
        let canonical = serde_json::to_vec(&payload).map_err(DiskSnapshotError::Json)?;
        let envelope = SnapshotEnvelope { payload, checksum: checksum(&canonical) };
        let mut bytes = serde_json::to_vec(&envelope).map_err(DiskSnapshotError::Json)?;
        bytes.push(b'\\n');

        let temp_path = self.path.with_extension(format!("snapshot.tmp.{}", std::process::id()));
        let mut temp = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(DiskSnapshotError::Io)?;
        if let Err(error) = temp.write_all(&bytes).and_then(|_| temp.sync_all()) {
            drop(temp);
            let _ = fs::remove_file(&temp_path);
            return Err(DiskSnapshotError::Io(error));
        }
        drop(temp);
        if let Err(error) = fs::rename(&temp_path, &self.path) {
            let _ = fs::remove_file(&temp_path);
            return Err(DiskSnapshotError::Io(error));
        }
        File::open(parent).and_then(|directory| directory.sync_all()).map_err(DiskSnapshotError::Io)?;
        Ok(())
    }
}

fn checksum(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[derive(Debug, Error)]
pub enum DiskSnapshotError {
    #[error("snapshot I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("snapshot JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported disk snapshot version: {0}")]
    UnsupportedVersion(u16),
    #[error("disk snapshot checksum does not match")]
    ChecksumMismatch,
    #[error("disk snapshot block hash is empty")]
    EmptyBlockHash,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use voin_core::{ChainConfig, ExecutionConfig, StateMachine};

    fn path() -> PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("voin-snapshot-{}-{nonce}.json", std::process::id()))
    }

    #[test]
    fn checkpoint_round_trip_and_corruption_detection() {
        let path = path();
        let store = DiskSnapshotStore::new(&path);
        let state = StateMachine::from_genesis(
            ExecutionConfig::new(ChainConfig::new(71), 2, 1_000),
            vec![("alice".into(), 100)],
        ).unwrap();
        store.save(0, "genesis-hash", state.to_snapshot()).unwrap();
        let (height, hash, restored) = store.load().unwrap().unwrap();
        assert_eq!(height, 0);
        assert_eq!(hash, "genesis-hash");
        assert_eq!(restored.state_root, state.state_root());

        let mut bytes = fs::read(&path).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        fs::write(&path, bytes).unwrap();
        assert!(matches!(store.load(), Err(DiskSnapshotError::Json(_)) | Err(DiskSnapshotError::ChecksumMismatch)));
        let _ = fs::remove_file(path);
    }
}
