# VOIN Implementation Progress — 2026-12-26 (04)

**Branch:** `main`  
**Scope:** atomic disk checkpoints and chain-bound NodeLedger restoration  
**Current code commit:** `632c7936883d37ca749acb747c358236c20f467a`

## 1. Implementation delivered

Added `crates/voin-node/src/snapshot_store.rs` and exported it from the node crate.

The disk checkpoint format contains:
- a versioned envelope;
- checkpoint height and last block hash;
- the logical `StateSnapshot`;
- a SHA-256 checksum over the serialized payload.

The writer creates a sibling temporary file with exclusive creation, writes and syncs it, atomically renames it into place, then syncs the containing directory.

`NodeLedger::checkpoint()` saves the current committed tip. On open, NodeLedger:
1. validates the full block log using the existing BlockStore;
2. loads a checkpoint if present;
3. rejects a checkpoint ahead of the block log;
4. binds checkpoint height and block hash to the validated block at that height (or configured genesis at height zero);
5. binds the checkpoint state root to the block header state root (or recomputed configured genesis state);
6. validates snapshot configuration, supply and recomputed state root;
7. replays only blocks after the checkpoint.

The block log is not truncated or compacted. The full log is still read and validated on startup, so this does **not** yet provide bounded replay.

## 2. Tests added

- Disk snapshot round-trip and corruption detection.
- NodeLedger checkpoint restore.
- Rejection of a checkpoint whose genesis state root does not match the configured genesis allocations.
- Existing replay and state-root rejection tests retained.

## 3. CI evidence

For code commit `632c7936883d37ca749acb747c358236c20f467a`:
- **VOIN Rust L1:** completed successfully; rustfmt, workspace Clippy with warnings denied, and workspace tests passed.
- **VOIN Solidity CI:** completed successfully.
- **VOIN Automated Tests:** running at the time of this record; no success claim is made.
- **Canonical Protocol Conformance:** not triggered for this storage-only change.

An earlier intermediate revision failed Rust CI because the newline byte in the new snapshot record was escaped incorrectly. The source was corrected in `632c793`, after which Rust L1 CI passed.

## 4. Commits

- `96d64c0` — add atomic checksummed disk snapshot store.
- `7d56b50` — export snapshot store module.
- `16389e7` — integrate chain-bound checkpoint restore and checkpoint API into NodeLedger.
- `900ba1f` — correct snapshot test byte mutation.
- `24dd348` — remove unnecessary mutable test binding.
- `632c793` — correct snapshot record newline byte after CI feedback.
- `5f3f6b6` — update implementation status register.

## 5. Remaining storage gates

- Snapshot compaction and bounded replay, with a safe history-retention and pruning protocol.
- Crash/fault-injection tests around temp-file creation, write, fsync, rename, directory fsync, and disk-full conditions.
- Snapshot rotation/retention and recovery from stale temporary files.
- A transactional strategy across block-log commit, state update and checkpoint metadata.
- Independent storage/recovery review.

## 6. Readiness

This is a development checkpoint implementation. The full block log remains authoritative and retained. The implementation does not establish production database durability, validator readiness, complete BFT safety, or mainnet readiness.
