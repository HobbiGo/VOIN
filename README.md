# VOIN — Independent Layer 1 Blockchain

VOIN is being developed as an independent Layer 1 protocol. The repository currently
contains a legacy Python gateway/security application, Solidity token and presale
contracts, and a Rust protocol workspace under active development.

**The Rust Layer 1 is not production-ready.** Consensus, validator networking,
execution, cryptographic vote verification, and durable full-state storage are still
under development. Do not use this repository state to operate a mainnet validator or
to represent that the network has production finality or a measured TPS guarantee.

## Repository map

| Path | Purpose |
| --- | --- |
| `crates/voin-core` | Protocol data structures and basic block/transaction validation |
| `crates/voin-consensus` | Initial weighted vote and quorum state machine |
| `crates/voin-node` | Development ledger journal and local validator test |
| `blockchain/`, `security/`, `wallet/` | Existing Python gateway, security and wallet modules |
| `contracts/`, `scripts/`, `tests/` | Solidity contracts, deployment utilities and existing tests |
| `docs/` | Architecture, security gates and development notes |
| `index.html`, `dashboard.html`, `explorer.html` | Existing web interface assets |

The Python gateway and Solidity token contracts are separate components from the
Rust L1 protocol. They are retained for compatibility and are not the Rust validator.

## Rust development

Install the stable Rust toolchain specified in `rust-toolchain.toml`, then run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The CI workflow runs these checks for Rust changes. Review the GitHub Actions result
before treating a commit as validated.

## Local validator journal

The current `voin-node` journal is a development-only append-only record of committed
block references. It verifies sequential heights and parent links and syncs writes.
It does not yet store complete block bodies or application state, and it is not a
replacement for a production ledger database.

## Security direction

- Use canonical, versioned signed-message encoding and audited cryptographic libraries.
- Keep signature verification behind an explicit verifier interface.
- Design post-quantum migration around ML-DSA, including key rotation, identity binding,
  downgrade resistance and recovery procedures.
- Complete consensus safety review, distributed multi-process testing, crash recovery,
  and independent security review before production use.

## Legacy Python gateway

The existing Python app can be developed separately using its Python project tooling.
Its Vercel entrypoint is a stateless gateway concern; Vercel serverless storage must
not be used as validator ledger storage. Run persistent validator processes on
infrastructure with durable node-local storage.

## Development status

See [Rust L1 foundation](docs/RUST_L1_FOUNDATION.md),
[consensus and validator testnet milestone](docs/CONSENSUS_VALIDATOR_TESTNET.md),
and [security release gates](docs/SECURITY_RELEASE_GATES.md).
