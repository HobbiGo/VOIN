# VOIN — Independent Layer 1 Blockchain

VOIN is being developed as an independent Layer 1 protocol. **Rust is the canonical
implementation path for the blockchain core.** The active protocol workspace is
organized into core types, consensus, and node storage.

**The Rust Layer 1 is not production-ready.** Consensus, validator networking,
execution, cryptographic vote verification, and durable full-state storage are still
under development. Do not operate a mainnet validator or claim production finality or
a measured TPS guarantee from this repository state.

## Ecosystem direction

VOIN is designed as **one integrated ecosystem with technically independent modules**:

- **Layer-1 Blockchain:** canonical ledger, deterministic execution, and validator consensus.
- **AI Network:** off-chain compute and AI services integrated through explicit APIs and settlement.
- **Quantum-Resistant Security:** cryptographic agility and a staged post-quantum migration path, including ML-DSA evaluation.
- **Multi-Chain:** isolated adapters and independently reviewed interoperability with external networks.


- **VOIN Adaptive Cryptography:** version- and policy-aware selection of approved cryptographic suites, with downgrade resistance.
- **VOIN Proof Framework:** a modular framework for registering, describing, verifying, and evolving supported proof systems, including ZK proofs.
- **VOIN Hybrid Identity:** identity and authorization across multiple approved signature methods, including classical and post-quantum suites.
- **VOIN Secure Migration:** verifiable migration of accounts, keys, and wallet identities with proof of control, explicit consent, recovery, and replay/downgrade protection.
- **VOIN Verifiable Compute:** task-specific verification that off-chain computation follows a declared specification; a signed receipt alone is not proof of correctness.

These five capabilities are approved architectural directions, not claims of implemented features. VOIN may create original protocols, orchestration, registries, APIs, and verification systems at these higher layers. Foundational signature and proof primitives must use well-reviewed standards and implementations unless a new primitive has undergone substantial independent cryptographic research and review.

### Future application potential

VOIN is intended to be extensible as a trust, identity, settlement, and verification foundation for future applications such as digital identity, AI services, real-time communication, immersive/AR/VR experiences, digital presence or holographic-style telepresence, connected devices, and verifiable digital services. These are potential application domains, not committed product launches or capabilities delivered by the blockchain itself.

Real-time audio/video and immersive media must run on purpose-built media, networking, edge-compute, and device infrastructure. VOIN can provide supporting services such as identity, permissions and consent, session credentials, payments, ownership/rights records, audit commitments, and verification of selected off-chain computation. High-volume media streams must not be placed on Layer-1 or made dependent on block finality.

These domains share protocol governance and developer standards, but retain separate processes,
permissions, release cycles, and trust boundaries. AI providers, bridge relayers, gateways,
wallets, and indexers must never bypass or control Layer-1 consensus.

**Authoritative architecture document:** [VOIN Master Technical Blueprint v1.0](docs/VOIN_MASTER_TECHNICAL_BLUEPRINT_v1.0.md).
This blueprint defines the target architecture and roadmap; it does not imply that every
described module is already implemented or production-ready.

## Fixed development workflow

This is the default execution order for work on the VOIN repository. Treat the Master
Technical Blueprint v1.0 as the architecture baseline. Work proceeds one milestone at a
time; do not start downstream modules as production features while their prerequisites
remain unverified.

### Delivery sequence

| Order | Milestone | Required outcome before moving forward |
| --- | --- | --- |
| 0 | **Baseline and repository audit** | Confirm `main` is the source of truth, identify active versus legacy components, establish CI checks, and record the current implementation state. |
| 1 | **Protocol RFC and wire-format freeze** | Specify canonical serialization, domain separation, chain/network IDs, transaction envelope, hash rules, signature-suite identifiers, versioning, and compatibility rules. Add test vectors before implementation. |
| 2 | **Cryptographic foundation** | Implement and test the verifier/key interfaces, transaction and vote signature validation, key registration/rotation rules, and cryptographic agility. Evaluate ML-DSA against applicable standards and libraries; do not claim PQ security merely because a dependency is present. |
| 3 | **Core types and deterministic state transition** | Finalize block, transaction, account/state, receipt, error, and validation types with deterministic behavior and reproducible tests. |
| 4 | **Durable node storage** | Store complete block data and state, with checksums, atomic commit/recovery, snapshots, corruption handling, and crash/fault tests. |
| 5 | **Consensus safety** | Complete the documented validator protocol, authenticated votes, leader/round rules, locking and commit rules, quorum handling, restart safety, and adversarial multi-node tests. |
| 6 | **Validator networking and node operation** | Add authenticated peer discovery/transport, synchronization, rate limits, observability, configuration, and operational recovery. |
| 7 | **Execution and public node interfaces** | Deliver deterministic transaction execution, resource limits, receipts, versioned RPC/API, and compatibility tests. |
| 8 | **Private testnet and independent review** | Run multi-validator testnets, load/soak tests, partition and restart tests, threat modeling, external security review, and documented remediation. |
| 9 | **L1 foundation readiness decision** | Formally assess Orders 1–8, audits, reproducible builds, validator operations, key recovery, incident response, governance, and security evidence. This is not automatic mainnet authorization. |
| 10 | **Wallet, RPC, explorer, indexer, and SDK** | Build supporting services only after Order 9 passes; integrate through stable versioned interfaces outside the consensus trust boundary. |
| 11 | **VOIN AI Network and original innovation services** | Build off-chain AI compute, VOIN Adaptive Cryptography, Proof Framework, Hybrid Identity, Secure Migration, and Verifiable Compute integrations with explicit identity, permissions, verification, metering, settlement, and failure isolation. |
| 12 | **Multi-chain and application ecosystem** | Add separately reviewed interoperability, bridge controls, and application integrations for communication, connected devices, creator services, and XR. Keep media and large compute workloads off-chain. |

Quantum-resistant migration is a cross-cutting requirement, not a late add-on. Design
cryptographic agility and downgrade resistance in Milestones 1–2; implement staged wallet
and validator migration only after formats, key ownership proofs, recovery, and
interoperability tests are specified.

### Rules for every change

1. **One milestone at a time.** State the active milestone and its acceptance criteria in the issue or pull request.
2. **Inspect before editing.** Read the current files, tests, workflow, and dependent interfaces. Do not replace whole subsystems based on assumptions.
3. **Keep boundaries explicit.** Rust L1 consensus is canonical. Gateway, dashboard, EVM contracts, AI services, indexers, wallets, and bridges are separate components.
4. **Protocol changes require an RFC.** Record motivation, exact format/rules, compatibility impact, security analysis, test vectors, migration plan, and approval before changing consensus-critical behavior.
5. **Tests accompany implementation.** Add unit, integration, negative, determinism, and regression tests appropriate to the change. Run formatting, lint, and the full relevant test suite.
6. **CI must pass.** Do not describe a change as complete or validated until the corresponding GitHub Actions checks pass.
7. **No unsupported production claims.** A compiling build or passing unit tests does not establish BFT safety, production security, finality, TPS, or mainnet readiness.
8. **Small, reviewable commits.** Avoid unrelated refactors, mass deletion, or mixing multiple milestones in one change. Preserve legacy components until their replacement and retirement plan are verified.
9. **Document the actual state.** Update this README and the relevant technical document when scope, status, interfaces, or acceptance criteria change. Mark features as implemented only when code and tests demonstrate them.
10. **No deployment shortcuts.** Do not deploy contracts, launch public validators, or move funds as part of ordinary development. Testnet and production releases require their own explicit gates.

### Definition of done for a milestone

A milestone is complete only when all of the following are true:

- Its acceptance criteria are written and met.
- Implementation and tests are committed to the intended branch.
- Formatting, lint, tests, and required CI checks pass.
- Security, compatibility, migration, and operational implications are documented.
- The README/status documents accurately reflect what is implemented and what remains.
- The next milestone's prerequisites are demonstrably satisfied.

**Active milestone: Order 1 — Protocol RFC and wire-format freeze (Draft 0.1 started).** The repository execution policy is [Repository Governance and Foundation-First Execution Plan](docs/REPOSITORY_GOVERNANCE_AND_FOUNDATION_PLAN.md). Supporting ecosystem production work is gated on the Order 9 L1 foundation readiness decision.
The working RFC is [VOIN Protocol RFC 0001](docs/rfcs/VOIN_PROTOCOL_RFC_0001.md). The wire format is not frozen: decisions D1–D9 and conformance vectors remain open. Do not jump directly to AI Network, bridges, token launch, or mainnet operations before the L1 protocol foundations and their test gates are complete.

## Project structure

| Path | Role | Status |
| --- | --- | --- |
| `crates/voin-core` | Protocol types, canonical encoding, deterministic state machine, and signature-verification prototype | Active Rust foundation; not production-ready |
| `crates/voin-consensus` | Weighted votes and quorum state machine | Development |
| `crates/voin-node` | Full-block `BlockStore`, chain-bound disk checkpoints, and persistent validator safety store | Development; storage and consensus safety are not production-ready |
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

The Rust node currently contains two distinct persistence paths. The newer `BlockStore`
appends complete block records in a versioned checksum envelope, obtains an exclusive
file lock, validates/replays committed records, and recovers only an unterminated final
append. `NodeLedger` reconstructs application state by replaying stored blocks from
genesis and checks the resulting state roots. The older `LedgerJournal` in
`voin-node/src/lib.rs` remains a reference-only journal and must not be confused with
`BlockStore`.

This is still development storage, not a production validator database. A versioned logical
state snapshot and atomic checksummed disk checkpoint with block-height/hash/state-root
binding are implemented. The full block log is still validated at startup; compaction,
bounded replay, comprehensive fault injection, crash/restart testing, and independent
recovery review remain outstanding. Do not claim production durability or bounded recovery
until those gates pass.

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

- [VOIN Master Technical Blueprint v1.0](docs/VOIN_MASTER_TECHNICAL_BLUEPRINT_v1.0.md) — authoritative integrated ecosystem architecture and implementation roadmap.
- [VOIN Protocol RFC 0001](docs/rfcs/VOIN_PROTOCOL_RFC_0001.md) — active draft for protocol identity, transaction envelope, canonical encoding, hashes, and wire-format freeze.
- [VOIN Consensus RFC 0002 Draft](docs/rfcs/VOIN_CONSENSUS_RFC_0002_DRAFT.md) — proposed weighted round-based BFT flow, locking, round-change, quorum certificates, and safety requirements; not frozen.
- [Repository Governance and Foundation-First Execution Plan](docs/REPOSITORY_GOVERNANCE_AND_FOUNDATION_PLAN.md) — repository-wide file classification, trust boundaries, improvement rules, and foundation-first delivery gates.
- [VOIN System Map and Runtime Boundaries](docs/VOIN_SYSTEM_MAP_AND_RUNTIME_BOUNDARIES_2026-12-26.md) — evidence-backed map of current runtimes, canonical L1 modules, supporting ecosystem interfaces, and remaining audit gaps.
- [VOIN Complete Build Execution Plan v1.0](docs/VOIN_COMPLETE_BUILD_EXECUTION_PLAN_v1.0.md) — complete ecosystem work packages, end-to-end flows, interface contracts, dependency gates, and final-audit scope.
- [VOIN Implementation Status Register](docs/VOIN_IMPLEMENTATION_STATUS_REGISTER.md) — evidence-based initial status of every planned module and acceptance work.
- [RFC 0001 Decision Review Pack D1–D9](docs/rfcs/VOIN_PROTOCOL_RFC_0001_DECISION_REVIEW_D1_D9.md) — technical proposals and acceptance tests for the open protocol decisions; not yet frozen.
- [Implementation Progress 2026-12-26 (02)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_02.md) — source-review findings and weighted-quorum overflow correction evidence.
- [Implementation Progress 2026-12-26 (03)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_03.md) — strict signed-transaction parsing, Rust L1 RPC admission boundary, legacy storage decoder separation, and CI evidence.
- [Implementation Progress 2026-12-26 (04)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_04.md) — atomic disk checkpoints, chain-bound snapshot restoration, and CI evidence.
- [Implementation Progress 2026-12-26 (05)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_05.md) — persistent validator vote intents, anti-equivocation storage, lock retention, and CI evidence.
- [Implementation Progress 2026-12-26 (06)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_06.md) — set-bound BFT votes, weighted vote accumulation, external quorum-certificate verification, and consensus RFC draft.
- [Implementation Progress 2026-12-26 (07)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_07.md) — provisional deterministic weighted proposer-selection candidate and protocol caveats.
- [Implementation Progress 2026-12-26 (08)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_08.md) — explicit BFT round engine, lock-aware prevote, quorum transitions, commit and round-change verification.
- [Implementation Progress 2026-12-26 (05)](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_05.md) — persistent validator vote intents, anti-equivocation storage, lock retention, and CI evidence.
- [Repository Audit Baseline](docs/audit/REPOSITORY_AUDIT_BASELINE_2026-12-26.md) — evidence-backed findings, risks, documentation drift, and audit completion criteria.
- [File Classification Register](docs/audit/FILE_CLASSIFICATION_REGISTER.md) — working classification of canonical, supporting, EVM, compatibility, legacy, and CI files.
- [Repository Remediation Backlog](docs/audit/REMEDIATION_BACKLOG.md) — prioritized audit, documentation, L1, CI, and retirement tasks.
- [Audit Progress Addendum — 2026-12-26](docs/audit/AUDIT_PROGRESS_ADDENDUM_2026-12-26.md) — runtime entrypoint evidence, branch rechecks, CI status, and remaining audit blockers.
- [Rust L1 foundation](docs/RUST_L1_FOUNDATION.md)
- [Consensus and validator testnet milestone](docs/CONSENSUS_VALIDATOR_TESTNET.md)
- [Security release gates](docs/SECURITY_RELEASE_GATES.md)
- [Presale reconciliation](docs/PRESALE_RECONCILIATION.md)


## Repository audit records

- [Repository audit baseline — 2026-12-26](docs/audit/REPOSITORY_AUDIT_BASELINE_2026-12-26.md)
- [Working file classification register](docs/audit/FILE_CLASSIFICATION_REGISTER.md)
- [Prioritized remediation backlog](docs/audit/REMEDIATION_BACKLOG.md)
- [Branch divergence review — 2026-12-26](docs/audit/BRANCH_DIVERGENCE_REVIEW_2026-12-26.md)


## Latest implementation progress

- [Authenticated four-process validator mesh — 2026-12-26](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_10.md)

- [Persistent BFT coordinator and consensus daemon integration — 2026-12-26](docs/audit/IMPLEMENTATION_PROGRESS_2026-12-26_11.md)
