# VOIN System Map and Runtime Boundaries

**Status:** Working architecture map v0.1 — evidence-backed, not an implementation approval  
**Date:** 2026-12-26  
**Repository:** `HobbiGo/VOIN`  
**Canonical branch:** `main`

> This document maps the intended VOIN ecosystem to the code and runtime paths currently evidenced on `main`. “Target” does not mean implemented. This is not a security audit, protocol freeze, or production-readiness decision.

## 1. Status vocabulary

- **IMPLEMENTED-PROTOTYPE:** code exists and has a bounded, inspectable behavior; not necessarily production-safe.
- **DEVELOPMENT:** active implementation exists, but required protocol, reliability, or security gates remain.
- **SCAFFOLD / INTERFACE-DESIGN:** architecture or interfaces are defined; end-to-end implementation is not evidenced.
- **RESEARCH / FUTURE:** approved direction or roadmap item; implementation is not evidenced.
- **SEPARATE-SYSTEM:** independently deployed or independently governed component; not part of L1 consensus.
- **LEGACY / COMPATIBILITY:** retained historical or transitional code; not authoritative for L1.
- **UNKNOWN:** not enough evidence. Never infer that a component is unused or safe to delete.

## 2. Runtime and deployment map

| Runtime | Evidence on main | Role | Boundary / status |
|---|---|---|---|
| Rust workspace | `Cargo.toml`, `crates/voin-core`, `crates/voin-consensus`, `crates/voin-node` | Canonical L1 protocol, consensus building block, node storage | DEVELOPMENT. The inspected workspace manifests expose libraries; no production validator executable or public P2P runtime was evidenced in this pass. |
| Python Flask gateway / legacy node | `node.py` exports `app`; `pyproject.toml` selects `node:app`; Docker runs Gunicorn `node:app` | Compatibility API, older single-process chain and EVM-related integration | SEPARATE-SYSTEM / LEGACY. Not a Rust validator. |
| Python Worker adapter | `worker.py` imports gateway/security modules and adapts requests | Edge adapter for the Python gateway | SEPARATE-SYSTEM. Must not store validator ledger state or become consensus authority. |
| Cloudflare Worker | `wrangler.toml` sets `main = "security/worker.js"` | Edge-facing gateway / public configuration and EVM RPC interaction | SEPARATE-SYSTEM. Its chain selection is BSC EVM (56/97), not a VOIN Rust L1 chain ID. |
| Solidity / EVM | `contracts/`, `scripts/deploy-testnet.js`, `contract_config.js` | VOIN token/presale contracts on external EVM networks | SEPARATE-SYSTEM. Contract deployment, custody, and release require their own review. |
| Browser UI | `index.html`, `dashboard.html`, `explorer.html` and static assets | Presale, investor dashboard, explorer-facing interface | SUPPORTING UI. Not canonical ledger state. Actual live hosting and route ownership remain to be verified. |
| GitHub Actions | `.github/workflows/rust-l1.yml`, `canonical-protocol.yml`, `tests.yml` | Rust checks, cross-language vectors, Python/Worker/Docker checks | CI only. Each workflow covers a subset; a green workflow is not a system-wide security sign-off. |

### Runtime findings

1. `node.py` creates a Flask application and an older Python `VoinChain`/SQLite state path. Its code includes development validator behavior. This is not the canonical Rust L1.
2. `pyproject.toml` points Vercel's Python entrypoint to `node:app`; the Dockerfile runs the same Flask app under Gunicorn.
3. `wrangler.toml` deploys `security/worker.js` as a separate Cloudflare Worker. Worker code selects BSC Mainnet/Testnet only when explicitly configured and checks the remote RPC chain ID.
4. `contract_config.js` distinguishes BSC chain IDs 56 and 97. These IDs must never be reused as the Rust VOIN L1 chain ID.
5. The three inspected Rust crates are libraries and development building blocks. A persistent validator service, authenticated peer transport, and production node operations were not evidenced in this pass.

## 3. Canonical L1 module map

| Module | Intended responsibility | Current evidence | Required contract / gate |
|---|---|---|---|
| Protocol primitives (`voin-core`) | IDs, hashes, canonical objects, errors and validation | DEVELOPMENT: transaction/block types, candidate binary encoding, SHA-256 domain separation | RFC 0001 freeze, strict parser, bounded fields, golden vectors |
| Cryptographic foundation | Signature suite IDs, key encoding, verification, key policy | IMPLEMENTED-PROTOTYPE: ECDSA secp256k1 and ML-DSA-65 verifier prototype | Consensus-bound key policy, exact encodings, negative/interoperability vectors, independent review |
| Hybrid identity | Account identity and authorization across approved suites | Target design; partial signature-policy types | Identity/address binding, purpose/threshold rules, activation, revocation, recovery |
| Secure migration | Old-key proof, new-key proof, consent, one-time migration | Migration challenge prototype described in source/docs | Consensus-persisted migration ID/nonce, replay protection, recovery and dispute rules |
| Deterministic execution | Typed actions, balances, fees, nonces, receipts and state transition | DEVELOPMENT: basic state machine | Exact action semantics, resource accounting, deterministic errors and conformance |
| State commitment | Authenticated account/state root and inclusion proofs | Current deterministic full-map hash | Select and specify scalable authenticated data structure before protocol freeze |
| Consensus | Validator set, proposals, rounds, votes, locks and finality | DEVELOPMENT: weighted quorum state machine and vote-verifier interface | Complete BFT RFC, authenticated votes, round changes, lock rules, safety/liveness analysis |
| Storage | Full blocks, state, snapshots, recovery and compaction | DEVELOPMENT: BlockStore + replay; older reference-only LedgerJournal remains | Snapshots, bounded replay, atomic recovery, corruption/fault tests and independent review |
| Validator network | Authenticated P2P, discovery, gossip, sync and rate limits | Not evidenced as production implementation | Peer identity, transport security, anti-replay, DoS controls and multi-process fault tests |
| Runtime / programs | Metered deterministic user programs and token contracts on VOIN L1 | FUTURE | VM selection, deterministic host API, gas/resource model, isolation, upgrade governance |
| Node process | Compose modules, configuration, lifecycle and operations | Partial library composition; production executable not evidenced | Dedicated long-running binary/service, secure config, health, metrics and recovery |
| RPC / API | Versioned admission and read/write interfaces | Python gateway exists separately; Rust L1 RPC not evidenced | Versioned schemas, authentication, rate limits, admission validation and compatibility tests |

**Dependency rule:** protocol primitives and cryptographic interfaces sit below consensus and execution. Consensus and execution must not call external networks, AI providers, gateways, indexers, or wall-clock services. The node composes modules but does not redefine protocol rules.

## 4. Supporting ecosystem map

| Domain | Planned modules | Trust boundary and integration |
|---|---|---|
| Wallet and developer tools | Wallet, key management, CLI, SDK, address library, recovery UX | Build against frozen protocol and crypto specifications; never invent consensus rules in clients. |
| RPC / indexer / explorer | RPC gateway, event/index pipeline, query database, explorer, monitoring | Read models are rebuildable and non-authoritative; validators remain the source of truth. |
| VOIN AI Network | Provider registry, model/artifact metadata, job marketplace, scheduler, isolated execution agents, verification, metering and settlement adapter | Off-chain execution. Provider signatures identify the receipt issuer but do not prove correctness. Only authorized settlement references reach L1. |
| VOIN Adaptive Cryptography | Approved suite registry, deterministic policy selection, version negotiation and downgrade prevention | No untrusted client-controlled algorithm negotiation; policies are versioned and authenticated. |
| VOIN Proof Framework | Proof-system registry, statement/public-input binding, verifier registry, resource limits and proof lifecycle | Use mature reviewed proof systems; specify soundness assumptions and verifier versioning. |
| VOIN Hybrid Identity | Key records, key purposes, threshold policy, rotation, revocation and recovery | Identity policy must be authenticated and consensus-bound wherever it affects L1 authorization. |
| VOIN Secure Migration | Old identity proof, destination key proof, explicit consent, nonce/activation, recovery and dispute path | One-time, replay-resistant state transition; migration must not silently downgrade security. |
| VOIN Verifiable Compute | Task specification, execution evidence, deterministic replay, redundant execution, challenge sampling and proof adapters | Verification is task-specific; a signed provider receipt alone is insufficient. |
| Multi-chain network | Chain adapters, observers, proof verifiers, relayers, bridge state, limits and emergency controls | Relayers transport messages but do not decide validity. Bridge custody and mint/burn authority are separate high-risk boundaries. |
| Communication / XR / connected devices | Identity-bound sessions, consent, access credentials, payments, ownership/rights and selected audit commitments | Media, sensor streams, AI inference and spatial data remain off-chain; L1 is not a media transport network. |

## 5. Cross-module interface contracts

The following interfaces must be designed as versioned contracts before their dependent implementations are activated:

1. **Protocol contract:** chain ID, protocol version, canonical object encoding, action IDs, hashes, signing domains, limits and activation rules.
2. **Crypto contract:** suite identifier, public-key/signature encoding, verification result, policy source, key lifecycle and failure behavior.
3. **Account contract:** account ID, nonce, balance/assets, key-policy commitment, migration status and recovery metadata.
4. **Execution contract:** typed action input, authorization context, deterministic state transition, resource meter, receipt and error code.
5. **Consensus contract:** validator-set snapshot, proposal, vote, quorum certificate, lock state, commit proof and validator-set transition.
6. **Storage contract:** append/commit semantics, checksums, replay, snapshots, atomic recovery, pruning/retention and corruption behavior.
7. **Network contract:** peer identity, authenticated message envelope, protocol compatibility, replay window, rate limit and synchronization.
8. **RPC contract:** versioned request/response schema, admission result, authentication, limits, idempotency and read consistency.
9. **AI job contract:** task hash/specification, budget, privacy class, deadline, provider assignment, execution receipt, verification outcome and settlement reference.
10. **Bridge contract:** source-chain finality evidence, message ID, proof, replay/nullifier state, limits, pause authority and destination execution result.

Every contract needs: owner, version, trust assumptions, schema, size/resource bounds, authorization, failure semantics, observability, compatibility policy, and conformance tests.

## 6. Architecture-wide invariants

- Rust is the canonical VOIN L1 implementation path; Python, Worker, EVM, browser UI, AI and bridge services are separate.
- No gateway, AI provider, bridge relayer, wallet, indexer or explorer can bypass or control consensus.
- No remote AI, network, wall-clock, floating-point or nondeterministic operation is allowed inside consensus execution.
- All consensus-critical encodings and identifiers are versioned and domain-separated.
- Key-policy and migration state that affect authorization must be consensus-bound, not caller-supplied.
- Quantum-resistant migration is a cross-cutting design requirement; standardized primitives and independent review are mandatory.
- Large media, model artifacts, prompts, sensor streams and real-time traffic stay off-chain by default.
- No module is labelled production-ready without implementation evidence, tests, CI, threat analysis, operational runbooks and required independent review.

## 7. Audit limitations and next work

This map is based on targeted GitHub file reads and code search. A recursive tracked-file tree, complete caller/import graph, all deployment targets, repository settings/branch protection, every database migration, all lockfile advisories, and every branch's unique-commit review are not yet complete. Search results are not a substitute for a recursive inventory.

Next audit tasks:
- AUD-01: obtain a recursive tracked-file inventory and classify every path.
- AUD-02: complete runtime, deployment, route and domain ownership mapping.
- AUD-03: map imports/callers/tests/configuration and secret *names* without exposing values.
- AUD-04–08: workflows/settings, branch disposition, dependencies, database migrations and frontend usage.

No deletion, branch merge, contract deployment, or public validator activation is authorized by this map.
