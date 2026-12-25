# VOIN — Independent Layer 1 Blockchain

VOIN is being developed as an independent Layer 1 protocol. **Rust is the canonical
implementation path for the blockchain core.** The active protocol workspace is
organized into core types, consensus, and node storage.

**The Rust Layer 1 is not production-ready.** Consensus, validator networking,
execution, cryptographic vote verification, and durable full-state storage are still
under development. Do not operate a mainnet validator or claim production finality or
a measured TPS guarantee from this repository state.

## Project structure

| Path | Role | Status |
| --- | --- | --- |
| `crates/voin-core` | Protocol types, IDs, hashes and basic validation | Active Rust foundation |
| `crates/voin-consensus` | Weighted votes and quorum state machine | Development |
| `crates/voin-node` | Append-only commit journal and local test | Development |
| `.github/workflows/rust-l1.yml` | Rust formatting, lint and test checks | Active |
| `docs/` | Architecture, consensus and release gates | Active |
| `security/`, `wallet/`, `blockchain/` | Existing Python gateway/security compatibility code | Legacy; not consensus |
| `node.py`, `voin.py`, `genesis.json` | Earlier Python single-process chain prototype | Legacy; not a Rust validator or production genesis |
| `contracts/`, `scripts/deploy-testnet.js`, `contract_config.js` | Separate EVM token/presale contracts and Testnet tooling | Separate subsystem; not the VOIN L1 |
| `index.html`, `dashboard.html`, `explorer.html`, image assets | Existing web interface | Supporting UI; not protocol code |
| `migrations/` | Existing gateway/database schema migrations | Retained until gateway retirement is complete |
| `tests/` | Legacy Python/Worker and Solidity tests | Retained while their components remain |

The older Python chain and its SQLite database are **not** the canonical VOIN ledger.
The Python gateway is retained temporarily for compatibility, but must not be used as
a substitute for the Rust validator. The old Python simulation launchers and placeholder deployment prototypes were removed
because the Rust validator tests and reviewed EVM Testnet workflow are now the intended paths.

## Rust development

Install the stable Rust toolchain specified in `rust-toolchain.toml`, then run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Review GitHub Actions results before treating a commit as validated.

## Current node-storage limitation

The current `voin-node` journal stores committed block references, not complete block
bodies or application state. It is a development journal, not a production ledger
database. The next storage milestone must add durable block/state storage, checksummed
records, snapshots, crash recovery and fault testing.

## Security direction

- Use canonical, versioned signed-message encoding and audited cryptographic libraries.
- Keep signature verification behind an explicit verifier interface.
- Make post-quantum security part of the protocol design, including ML-DSA key
  registration, rotation, identity binding, downgrade resistance and recovery.
- Do not treat the legacy Python `dilithium-py` integration as a production PQC
  implementation or as proof of ML-DSA interoperability.
- Complete consensus safety review, distributed multi-process testing, crash recovery
  and independent security review before production use.

## EVM token subsystem

The Solidity contracts are kept as a separate token/presale subsystem. They do not
implement the independent Rust L1 consensus or validator network. Only the explicit BSC Testnet deployment workflow is retained. Mainnet deployment
remains unavailable until a separate security and release review authorizes it. Do not run deployment scripts as part of
ordinary development.

## Legacy gateway

The Python gateway remains isolated as a compatibility service. Its Vercel/serverless
entrypoint is not validator infrastructure, and serverless filesystems must not store
validator ledger data. Persistent validators require dedicated processes and durable
node-local storage.

## Development documents

- [Rust L1 foundation](docs/RUST_L1_FOUNDATION.md)
- [Consensus and validator testnet milestone](docs/CONSENSUS_VALIDATOR_TESTNET.md)
- [Security release gates](docs/SECURITY_RELEASE_GATES.md)
- [Presale reconciliation](docs/PRESALE_RECONCILIATION.md)
