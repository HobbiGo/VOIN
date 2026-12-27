# VOIN Implementation Progress — 2026-12-27 (01)

## Scope
Add a development-only process-level validator persistence harness and make its evidence run before the existing consensus crash/fault matrix.

## Implemented
- Added the Cargo feature `dev-validator-harness`.
- Added the feature-gated `voin-validator-test-child` executable.
- Added the `four_process_validator_harness` integration-test parent.
- The parent starts four child OS processes concurrently, each with a distinct validator identity and an independent data directory.
- The parent supplies one deterministic development-only 3-of-4 precommit QC for a fixed test block.
- Each child independently checks the QC context, validator membership, weighted quorum, and test-only signature fixture before writing commit evidence.
- Each child persists its own block log, consensus evidence, safety-height transition, and disk checkpoint; then closes and reopens its stores.
- Each child emits a JSON commit proof containing validator identity, committed height, block hash, state root, and commit-certificate digest.
- The parent requires four distinct identities and identical block hash, state root, and certificate digest.
- GitHub Actions now runs this four-process proof before the workspace test suite containing the consensus crash-boundary matrix.

## CI evidence
Commit: `ef76e5a56f07ed9d5a0278f438fe88d4792e8f14`
Pull request: #22 (draft)
Workflow: VOIN Rust L1, run `52091010156`

Successful steps:
- Rust workspace formatting.
- `cargo clippy --workspace --all-targets -- -D warnings`.
- Development-only four-process validator harness.
- `cargo test --workspace`, including the existing consensus crash/fault matrix.

The process harness completed successfully before the workspace/fault-matrix step began.

## Important limitations
- This is a process-level persistence and commit-recovery test, not a live four-node BFT network.
- The parent supplies the QC; child processes do not independently exchange proposal, prevote, precommit, or round-change messages.
- Signatures are deterministic test fixtures and are not cryptographic signatures or production keys.
- The child process does not instantiate a production validator lifecycle or real P2P transport.
- No TLS 1.3/Noise transport, canonical production signing transcript, peer reconnect/sync, or independent consensus safety review is claimed.
- The feature is opt-in and must remain disabled in production builds.
- No merge to `main`, deployment, or production activation was performed.

## Next work
1. Replace supplied-QC recovery with four independent processes executing the BFT round engine and exchanging authenticated messages.
2. Use isolated development keypairs and a real test-only signing/verifying implementation bound to frozen canonical signing bytes.
3. Add a real local transport adapter, persistent peer replay sequence, bounded queues, timeouts, and reconnect behavior.
4. Prove commit/no-commit behavior under partition, delayed/reordered/duplicate messages, equivocation, process crash/restart, and disk faults.
5. Keep the harness development-only until protocol freeze and independent review are complete.
