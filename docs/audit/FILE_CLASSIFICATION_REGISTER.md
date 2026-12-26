# VOIN File Classification Register

**Ref:** main — 2026-12-26  
**Status:** Working register 0.1; expand after recursive tracked-file inventory.

This register records the role and disposition of paths observed during the preliminary audit. “Retain” does not mean “production-ready”. “Legacy” does not mean “safe to delete”.

| Path / pattern | Classification | Current disposition | Review / acceptance needed |
|---|---|---|---|
| `README.md` | Source-of-truth project direction | Retain; update status accurately | Keep milestone and file links current |
| `docs/VOIN_MASTER_TECHNICAL_BLUEPRINT_v1.0.md` | Architecture baseline | Retain | Align implementation claims with evidence |
| `docs/REPOSITORY_GOVERNANCE_AND_FOUNDATION_PLAN.md` | Repository governance | Retain | Enforce classifications and gates |
| `docs/rfcs/VOIN_PROTOCOL_RFC_0001.md` | Active protocol draft | Retain; Draft only | Resolve D1–D9, vectors, independent conformance |
| `docs/CANONICAL_BINARY_PROTOCOL_V1.md` | Existing canonical-v1 candidate spec | Retain as historical/current candidate | Reconcile with RFC 0001; do not silently rewrite v1 |
| `docs/TRANSACTION_SIGNATURE_VERIFICATION_V1.md` | Signature design/prototype spec | Retain; status needs update | Reconcile source, state policy and migration persistence |
| `docs/RUST_L1_FOUNDATION.md` | L1 foundation guide | Retain | Update exact storage/consensus status |
| `docs/RUST_MIGRATION_PLAN.md` | Migration plan | Retain; stale sections found | Rewrite to reflect current main code |
| `docs/CONSENSUS_VALIDATOR_TESTNET.md` | Consensus/storage milestone report | Retain; needs split between journal and BlockStore | Update actual capabilities and limitations |
| `docs/SECURITY_RELEASE_GATES.md` | EVM/presale security gate record | Retain separately | Verify branch references and deployment facts |
| `docs/PRESALE_RECONCILIATION.md` | EVM/presale operations documentation | Retain separately | Review only in its own release process |
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | Rust workspace/toolchain | Canonical L1 build inputs | Inspect lockfile, features and dependency tree |
| `crates/voin-core/**` | Canonical L1 core | Retain | Protocol, cryptography, deterministic state gates |
| `crates/voin-consensus/**` | Canonical L1 consensus development | Retain | Complete protocol, authentication and safety proof |
| `crates/voin-node/**` | Canonical L1 node/storage development | Retain | Snapshot, recovery, network and operational tests |
| `tests/vectors/**` | Protocol golden vectors | Retain | Language-neutral, versioned, independently reproduced |
| `tests/test_canonical_protocol.py` | Python canonical conformance | Retain during cross-language validation | Keep aligned with Rust and RFC |
| `canonical_protocol.py` | Python canonical v1 implementation | Compatibility/conformance | Retire only after documented historical-read needs end |
| `pyproject.toml`, `uv.lock` if present | Python gateway dependency/build inputs | Separate subsystem | Confirm lockfile; audit dependencies and package boundaries |
| `security/**` | Gateway/security compatibility | Separate subsystem | Trace deployed entry points, secrets and callers |
| `wallet/**`, `cli_wallet.py`, `voin_gateway_client.py` | Wallet/client prototypes | Supporting/compatibility | Determine active clients and migration requirements |
| `node.py`, `voin.py`, `genesis.json` | Legacy Python chain prototype | Preserve read-only until data review | Inventory data, imports, tests and historical ledger use |
| `contracts/**` | Solidity/EVM subsystem | Separate from Rust L1 | Independent contract audit and deployment gate |
| `scripts/deploy-testnet.js`, `contract_config.js`, Hardhat files | EVM deployment/test configuration | Separate EVM tooling | Verify addresses, chain IDs, env and bytecode assumptions |
| `security/worker.js`, `wrangler.toml` | Cloudflare Worker gateway | Separate edge service | Verify routes, bindings, auth, deployment target |
| `index.html`, `dashboard.html`, `explorer.html`, assets | Browser frontend | Supporting UI | Trace actual routes and deployment use |
| `migrations/**`, `db_helpers.py`, `init_voin_db.py` | Gateway/presale persistence | Separate data subsystem | Schema ownership, replay/idempotency, backup and migration tests |
| `.github/workflows/rust-l1.yml` | Rust L1 CI | Retain | Verify path filters and full test coverage |
| `.github/workflows/canonical-protocol.yml` | Cross-language protocol CI | Retain | Keep aligned with frozen protocol versions |
| `.github/workflows/tests.yml` | Python/Worker/Docker CI | Retain | Review Docker context, dependency and action supply chain |
| Other `.github/workflows/**` | CI/release automation | Unknown until full inventory | Classify each trigger, permission, secret and deployment action |
| Branches other than `main` | Work in progress/history | Do not merge/delete yet | Compare unique commits and deployment references |

## Classification labels

- **CANONICAL-L1:** Rust consensus-critical protocol/node implementation.
- **PROTOCOL-SPEC:** accepted RFCs, canonical formats, vectors and consensus rules.
- **SUPPORTING:** wallet, RPC, indexer, explorer, SDK, AI, bridge, frontend.
- **SEPARATE-EVM:** EVM token/presale contracts and tooling.
- **COMPATIBILITY:** Python gateway/client code retained for transition.
- **LEGACY-READONLY:** earlier chain implementations and historical data paths.
- **OPS-CI:** build, test, deployment and operational configuration.
- **RESEARCH:** proposals not yet implemented.
- **UNKNOWN:** insufficient evidence; never delete on this label.

---
End of working file classification register.
