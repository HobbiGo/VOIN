# VOIN Implementation Progress — 2026-12-26 (02)

**Branch:** `main`  
**Scope:** Follow-up source inspection, focused consensus correction, and continuing AUD-01/02/03.  
**Status:** Partial engineering progress; not a comprehensive audit.

## 1. Source files directly inspected

The following current-main files were fetched and reviewed:

- `Cargo.toml`
- `crates/voin-core/Cargo.toml`
- `crates/voin-core/src/lib.rs`
- `crates/voin-core/src/canonical.rs`
- `crates/voin-core/src/state.rs`
- `crates/voin-core/src/signature.rs`
- `crates/voin-consensus/src/lib.rs`
- `crates/voin-node/src/lib.rs`
- `crates/voin-node/src/block_store.rs`
- `crates/voin-node/src/ledger.rs`
- `.github/workflows/rust-l1.yml`
- `.github/workflows/canonical-protocol.yml`
- `.github/workflows/tests.yml`

This is a targeted source review, not a recursive inventory of every tracked file. The available GitHub connector functions in this execution context expose file fetch and code search but no repository-tree read operation. Therefore AUD-01 remains open; no claim of a complete tracked-file inventory is made.

## 2. Focused correction committed

### Consensus weighted quorum arithmetic

**File:** `crates/voin-consensus/src/lib.rs`

The prior quorum check compared:

`power.saturating_mul(3) >= total_power.saturating_mul(2)`

At the `u128` boundary, saturation could make both sides equal `u128::MAX`, incorrectly accepting a power value below the mathematical two-thirds threshold.

The implementation now computes the exact threshold without multiplication:

`required_power = total_power - (total_power / 3)`

This equals `ceil(2 * total_power / 3)` for integer total voting power and avoids multiplication overflow.

A regression test constructs a boundary-value validator set and asserts:
- the exact threshold is accepted;
- one unit below the threshold is rejected.

**Commit:** `e1755d60a5ec9a23515498524d1ef6a1181bada2`

The source was fetched again after the commit and both the revised calculation and regression test were confirmed present.

This is a narrow arithmetic correction. It does not complete the consensus protocol or establish BFT safety.

## 3. Additional implementation findings

### Core transaction model

- Current `Transaction` still uses string sender/recipient, `u64` amount/fee/nonce, and a free-form `BTreeMap<String, String>` data field.
- `fee` and `data` still have serde defaults on the main Rust type. The canonical module has a test-only strict input struct proving missing fields can be rejected, but that test helper is not itself a production network parser.
- Do not remove compatibility defaults casually: block-store legacy decoding may rely on historical serialized data. A dedicated strict network/RPC DTO and explicit legacy storage decoder should be designed before changing persistence semantics.
- The RFC D1–D9 decisions remain open; no wire-format migration was made in this commit.

### State and commitments

- Account state uses checked `u64` arithmetic and atomic block application.
- State commitment is a deterministic full-map serialization hash; it is not an authenticated Merkle key-value structure and does not yet provide efficient inclusion/non-inclusion proofs.
- Resource limits and action schemas are not yet frozen.

### Signatures and migration

- ECDSA secp256k1 and ML-DSA-65 verification paths exist as prototypes.
- The signature policy is still supplied by the caller and is not persisted as consensus-authenticated account state.
- Migration challenge verification exists, but one-time migration state is not yet persisted in consensus.
- These paths remain non-production until the cryptographic and state-policy gates are complete.

### Consensus

- The weighted vote state machine verifies votes through a caller-supplied verifier interface.
- The inspected implementation still does not constitute a complete production BFT protocol: proposer/leader selection, timeout and round-change protocol, lock/unlock rules, validator-set transition safety, persistent consensus safety state, and independent safety review remain outstanding.
- Duplicate votes in a phase/round are rejected; this alone is not a complete equivocation/evidence/slashing system.

### Storage and node lifecycle

- `BlockStore` stores full block records with versioned checksum envelopes, exclusive file locking, sequential validation/replay, and torn-tail recovery.
- It currently retains the replayed block list in memory and reconstructs state from genesis through `NodeLedger`.
- Snapshots, compaction, bounded replay, durable state snapshots, disk-full/fault injection and broader crash/recovery testing remain outstanding.
- The older `LedgerJournal` in `voin-node/src/lib.rs` is a reference-only journal; it must not be confused with the full-block `BlockStore`.
- `NodeLedger::append_block` is explicitly a development-only unsigned path; authenticated execution still receives caller-supplied policies.

### CI and supply chain

- Rust L1 workflow runs formatting, Clippy and workspace tests.
- Canonical protocol workflow runs shared Rust/Python vectors.
- General tests workflow runs Python tests, Worker syntax/tests, bytecode verifier syntax and a Docker build.
- Inspected workflows use mutable action tags such as `actions/checkout@v4`, `actions/setup-python@v5`, `astral-sh/setup-uv@v6`, `dtolnay/rust-toolchain@stable`, and `Swatinem/rust-cache@v2`. Pinning to reviewed immutable commit SHAs remains supply-chain hardening work.
- Python gateway/Worker and Solidity/EVM remain separate from the Rust L1 trust boundary.

## 4. Workflow status at inspection

For commit `e1755d60a5ec9a23515498524d1ef6a1181bada2`, GitHub Actions returned:

- VOIN Rust L1 #122 — in progress.
- VOIN Tests #1263 — in progress.
- VOIN Solidity CI #250 — in progress.

No workflow conclusion is recorded here. Do not infer success from queued or in-progress runs.

## 5. Audit work remaining

- **AUD-01:** recursive tracked-file inventory, classification, generated/vendor/legacy identification. Still open because a complete repository tree was not available through the inspected connector operations.
- **AUD-02:** complete deployment/domain/runtime map, including all production entrypoints, scheduled jobs, hosting targets, secrets/configuration and external dependencies. Existing runtime map is a starting point, not complete evidence.
- **AUD-03:** full imports/callers/tests/configuration/secrets-name/deployment-reference map. Targeted findings above are partial only.
- Review CI action pinning, dependency advisories, SBOM/license posture, workflow permissions, branch protection and deployment settings.
- Complete RFC D1–D9 review and obtain explicit decisions before protocol freeze.
- Continue module-level implementation and integration in dependency order.

## 6. Next engineering sequence

1. Complete repository/runtime/dependency inventory using an available complete Git tree or archive source.
2. Define a strict network/RPC transaction DTO separately from legacy storage decoding.
3. Specify resource limits and typed action schemas without changing canonical bytes before RFC approval.
4. Complete consensus protocol design: leader selection, rounds, timeouts, locks, certificates, validator-set changes and persistent safety state.
5. Design bounded storage recovery and snapshot/compaction format.
6. Continue cross-module contracts and implementation tracking.
7. Preserve CI evidence and remediate failures before promoting any module status.

---

**End of implementation progress note.**
