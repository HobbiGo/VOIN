# VOIN Four-Process Consensus Bootstrap (Development Only)

**Status:** first executable composition added; compile and process-level acceptance still pending  
**Branch:** `feat/persistent-validator-runtime-v1`  
**Safety:** local disposable devnet only; never use the embedded deterministic test keys for production.

## What was added

- `voin-dev-validator` is a separate binary. It is not the production `voin-validator` executable.
- Each process selects exactly one local validator identity using `VOIN_DEV_VALIDATOR_ID`.
- Each process opens its own safety, evidence, ledger, and round-change intent stores below its configured data directory.
- The four-process fixture uses distinct deterministic ECDSA private keys for validators 1–4, with the same public-key registry available to every process. These keys are intentionally public test fixtures and have no production value.
- Each process builds `PersistentBftRuntime` and `PersistentConsensusDriver`, then calls `ValidatorDaemon::run_with_consensus_starting`.
- Only the deterministic proposer receives the initial block fixture. The fixture is an empty-transaction block so the test isolates consensus commit and state-root convergence rather than account transaction signing.
- The daemon reports durable commit evidence as `consensus_commit validator_id=... height=... block_hash=... state_root=...`.
- A separate script waits for all four process reports and compares block hash and state root.

## Run locally

From the repository root:

```bash
scripts/devnet/generate-four-validator-configs.sh /tmp/voin-four-validator-devnet
cargo build -p voin-node --bin voin-dev-validator
bash scripts/devnet/run-four-validator-consensus.sh \
  target/debug/voin-dev-validator \
  /tmp/voin-four-validator-devnet
```

The harness deletes and recreates only `/tmp/voin-four-validator-devnet/data` before launch. It preserves the disposable generated PKI and TOML files. Do not point it at a directory containing non-test data.

## What a pass means

A pass means four independent local OS processes, each with its own configured data directory and mTLS identity, reported a durable height-1 commit with identical block hash and state root for the single empty-block fixture.

It does **not** establish:
- production BFT safety or liveness;
- correct timeout/round-change scheduling;
- Byzantine/partition/crash/restart acceptance;
- audited cryptography or secure key custody;
- canonical/frozen protocol signing and wire formats;
- readiness for a public or value-bearing testnet.

## Current review risks before calling this harness accepted

1. Run fresh Rust formatting, Clippy, workspace tests, and the new executable build.
2. Run the new four-process harness and retain all four logs.
3. Review QC duplication, delayed-message handling, and the daemon's broadcast/exclusion behavior under concurrent delivery.
4. Add explicit crash/restart and network-fault schedules after the basic happy-path commit passes.
5. Do not reuse the deterministic test-key fixture or this empty-block resolver outside this isolated harness.
6. Keep PR #21 in draft until process-level evidence and independent consensus/cryptographic reviews are complete.

## CI note — 2026-12-27

The first CI run on the bootstrap branch exposed pre-existing compilation blockers in the development support modules: the current AtomicU64 update API, the ML-DSA Keypair trait import, and the missing health-listen config error variant/test field. These were corrected in follow-up commits. The new bootstrap and daemon changes still require a fresh complete CI run and a real local process-harness run before they can be called verified.
