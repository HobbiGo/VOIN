# VOIN Implementation Progress — 2026-12-26 (09)

## Scope
Continue the validator network and durable commit/recovery work after the transport-neutral P2P protocol boundary and persistent BFT runtime were integrated.

## Implemented in this milestone

### Validator network schedule simulation
Added `crates/voin-node/tests/p2p_partition_simulation.rs`:
- Creates authenticated in-process peer sessions for three validators and one receiving validator.
- Holds one honest validator's message during a simulated partition while two votes are delivered.
- Delivers the delayed third honest vote after simulated healing and verifies a 3-of-4 quorum certificate.
- Confirms a replayed sequence is rejected at the authenticated peer-session boundary.
- Confirms a later conflicting vote from a Byzantine peer cannot count a second time in the vote accumulator.

This is deterministic in-process message-schedule simulation. It is not a socket, TLS/Noise, multi-process, or live network test.

### Consensus crash-boundary matrix
Added `crates/voin-node/tests/consensus_crash_matrix.rs`:
- Crash point A: commit QC evidence persisted before block/state append. Recovery is a no-op and does not advance safety height.
- Crash point B: block/state appended and QC evidence persisted before safety-height transition. Recovery verifies the QC and advances safety height.
- Crash point C: after safety transition. Recovery is idempotent and does not re-apply the commit.
- Writes a disk checkpoint after commit, then reopens the stores as a fresh process and checks committed height, block hash, and state root remain consistent.

The existing `multi_node_recovery.rs` continues to test two independent node storage domains recovering the same commit after the ledger/safety-height gap.

### Persistent validator testnet plan
Added `docs/testnet/VOIN_PERSISTENT_VALIDATOR_TESTNET_PLAN.md` describing:
- Four-validator isolated devnet topology.
- Persistent Linux/container runtime requirements and separation from Vercel serverless.
- Key isolation, storage, networking, configuration, monitoring and recovery requirements.
- Explicit readiness gates for executable, authenticated transport, four-node correctness, persistence, and independent review.

No production validator executable, real transport, or public testnet has been claimed or deployed.

## CI evidence

- P2P partition simulation commit: `dfb14201baa2417431890511d309398105945824`
  - VOIN Rust L1: success (run 51976600525).
  - VOIN Solidity CI: success (run 51976600619).
  - VOIN Tests: Python/Worker test steps passed; gateway container build was still running at the last check (run 51976600585).

- Crash-boundary matrix commit: `5695e911401e929740ef0bd421abafffc13ad63e`; snapshot restart extension: `0a56294c00bbea404b95939c56794b7fdf997749`
  - VOIN Rust L1: success (run 51976641684; rustfmt, Clippy with warnings denied, and workspace tests passed).
  - VOIN Solidity CI: success (run 51976641542).
  - VOIN Tests: still running at last check (run 51976641598).

- Testnet readiness plan commit: `ce5aeee3af309289f1abd4c9292bf64452da73ce`.
- Status register update commit: `a1c23f922519418a9106e80c19b741f89fa0c412`.

## Remaining blockers

1. Replace in-process message simulation with process-level tests launching independent validator executables.
2. Implement and review real TLS 1.3 or Noise transport, canonical signed handshake transcript, persistent peer replay sequence, bounded queues, rate limiting, reconnect/backoff and peer lifecycle.
3. Freeze RFC 0001 protocol decisions and RFC 0002 consensus signing/wire details before production protocol compatibility is claimed.
4. Implement a supervised Rust validator executable with typed configuration, key-provider interface, persistent data directory, health/metrics and safe shutdown/restart.
5. Expand fault injection to partial writes, fsync failures, rename failures, disk-full/read-only state, corrupt/missing evidence, checkpoint interruption and backup restore.
6. Run multi-process partitions, Byzantine schedules, validator-set transitions, long-duration soak tests and independent consensus/cryptographic review.

## Status

VOIN remains development-only. The testnet plan is a design and acceptance checklist, not deployment evidence. No mainnet or value-bearing production activation is authorized by these changes.
