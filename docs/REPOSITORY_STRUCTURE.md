# VOIN Repository Structure and Migration Boundaries

This map defines the role of each major area while the independent Rust Layer 1 is being built. It is intentionally conservative: a component is not removable merely because Rust replacements have started.

## Canonical Rust Layer 1

- `crates/voin-core/`: protocol primitives, transaction/block types, deterministic state execution.
- `crates/voin-consensus/`: weighted voting prototype. Not yet a complete BFT implementation.
- `crates/voin-node/`: complete-block append log and state replay coordinator. Development storage, not production validator storage.
- `Cargo.toml`, `rust-toolchain.toml`, `.github/workflows/rust-l1.yml`: workspace, toolchain, and Rust CI.
- `docs/RUST_*.md`, `docs/CONSENSUS_VALIDATOR_TESTNET.md`, `docs/SECURITY_RELEASE_GATES.md`: architecture, migration and release gates.

## Transitional Python chain and gateway — KEEP

- `node.py`: current Flask gateway and legacy node entry point; still imports the Python chain.
- `voin.py`: legacy Python chain/state implementation and SQLite persistence.
- `genesis.json`: legacy genesis input consumed by the Python node.
- `blockchain/`: Python network configuration and transaction-verification modules.
- `voin_gateway_client.py`, `worker.py`, `security/worker.js`, `wrangler.toml`: gateway/Worker compatibility paths.
- `tests/test_voin*.py`, `tests/test_gateway*.py`, `tests/test_network*.py`: regression coverage for the transitional runtime.

Do not remove or make Rust the sole authority until Rust RPC/wallet integration exists, legacy data has been exported and reconciled, and a multi-node testnet has passed restart and fault-recovery checks.

## Wallet identity and post-quantum migration — KEEP

- `wallet/`: existing wallet identity and verification compatibility.
- `security/pqc_signer.py`, `security/quantum.py`: experimental ML-DSA/PQC implementations and interfaces.
- Related `security/` modules and tests: gateway authentication, signing, verification, key lifecycle and security controls.

These files are not proof of production-ready PQC. Keep algorithm/version boundaries explicit; migration must include old-wallet ownership proof, new ML-DSA identity binding, rotation/recovery and downgrade protection.

## Separate EVM token and presale subsystem — KEEP

- `contracts/`, `scripts/deploy-testnet.js`, `scripts/verify-testnet-bytecode.js`, `hardhat.config.js`, `contract_config.js`, `package.json`.
- `presale_contract.py`, `docs/PRESALE_RECONCILIATION.md`, `tests/VOINPresale.test.js`.

This is a separate BSC/EVM subsystem, not the canonical Rust L1 ledger. Keep it isolated. Presale remains fail-closed until on-chain evidence, durable replay protection, quota reconciliation, bytecode verification and release gates are all satisfied.

## UI, explorer and deployment assets

- `index.html`, `dashboard.html`, `explorer.html`, `voin-logo.jpg`, `backdropmaster-voin.jpg`: user-facing pages and assets.
- `Dockerfile`, `Procfile`, `docker-compose.yml`, `pyproject.toml`, `requirements.txt`: current Python gateway/container deployment.
- `.github/workflows/`: automated Python, Rust, Solidity and deployment checks.

Vercel/serverless functions may host stateless UI or gateway endpoints; do not use their ephemeral filesystem for validator ledger state.

## Removal criteria

A legacy file may be deleted only after all of the following are demonstrated:

1. No runtime import, route, deployment manifest, workflow, script, test, or documentation reference remains (or each reference has been deliberately migrated).
2. Its replacement is implemented and tested on the target runtime.
3. Existing data has an export format, integrity checks, and a verified reconciliation result where applicable.
4. A pull request shows the exact deletion list and passing relevant CI.
5. The migration plan and rollback path are updated.

Do not delete files based only on names such as `legacy`, apparent age, duplicate-looking content, or because a Rust crate with a similar name exists.

## Next Rust engineering priorities

1. Specify versioned canonical binary encoding and publish cross-language test vectors before changing consensus hashes.
2. Harden block storage: checksummed framing, partial-write recovery, exclusive process locking, disk-full behavior, snapshots/compaction, and crash/fault tests.
3. Add production-grade transaction authentication behind an explicit algorithm/version interface; integrate ML-DSA only with reviewed formats and test vectors.
4. Complete BFT proposal, timeout, round-change and lock/unlock rules with adversarial safety tests.
5. Implement Rust RPC and wallet migration, then export and reconcile the Python ledger.
6. Run a multi-process, multi-validator testnet before any cutover.

The Rust implementation remains a development foundation, not a production-ready public blockchain.
