# VOIN Four-Process Consensus Bootstrap (Development Only)

**Status:** development bootstrap integrated; four-process BFT happy-path accepted in CI (2026-12-27)  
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

## CI acceptance evidence — 2026-12-27

GitHub Actions run **VOIN Rust L1 #451** passed all stages:
- rustfmt changed modules;
- `cargo clippy --workspace --all-targets -- -D warnings`;
- `cargo test --workspace`;
- four-process mTLS mesh;
- build and run of the new `voin-dev-validator` BFT harness.

The harness reported:
- `PASS: four independent validator processes committed height 1.`
- block hash: `46ba46b958bed12c05db156613dda426aebeadf755e02d68f3d6008cd0b08eac`
- state root: `4484445c32317fa46a657aa6b13d5e3693289dff1622cf9783e9b7d8430181d3`

The initial CI attempts also exposed compile and test issues in health/config, ML-DSA trait imports, Rust MSRV compatibility, clippy type complexity, and replay tests that still expected strictly contiguous inbound sequences. Those issues were corrected before the passing run.

## Remaining acceptance scope

The passing run is a real four-process BFT **happy-path** for one deterministic empty-transaction block. It is not yet a Byzantine/partition/crash/restart acceptance campaign. It does not establish BFT safety/liveness proofs, production key custody, audited cryptography, frozen canonical protocol encodings, or readiness for a public/value-bearing testnet.
