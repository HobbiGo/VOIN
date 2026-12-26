# VOIN Repository Audit — Baseline 2026-12-26

**Audit status:** Baseline 0.1 — preliminary evidence collected; full recursive inventory and executable validation still pending  
**Audited ref:** `main`  
**Observed main HEAD:** `c8d2421e51ebf32b57b4ef93b01a6188686c8542`  
**Repository:** `HobbiGo/VOIN`  
**Purpose:** Establish a safe, evidence-based plan for classifying, retaining, repairing, replacing, or retiring repository files before implementation work continues.

> This report deliberately distinguishes observed facts from assumptions. It is not a security audit, protocol approval, or production-readiness certification.

## 1. Executive summary

VOIN is a mixed-generation repository containing a canonical Rust Layer-1 workspace, Python compatibility/gateway and legacy chain code, Solidity/EVM token and presale contracts, Cloudflare Worker code, browser interfaces, database helpers/migrations, tests, and architecture/security documents.

The approved direction is **Rust as the canonical VOIN Layer-1 implementation**, with other systems isolated behind explicit, versioned interfaces. Supporting production systems are gated until the L1 foundation readiness decision passes.

The current repository has useful foundation work, but it is not production-ready. The most important audit concern found so far is **documentation drift**: several migration/storage/signature documents describe earlier code states and no longer accurately represent files on `main`.

## 2. Evidence and scope

### 2.1 Repository metadata

- Default branch: `main`.
- Visibility: public.
- Repository size reported by GitHub: approximately 7,091 KB.
- The authenticated GitHub connection reports admin/push access.
- The branch search returned `main` plus numerous development, fix, audit, and feature branches. Those branches have not been individually diff-reviewed against main and must not be merged or deleted by name alone.
- Latest observed main commit at audit start: `c8d2421e51ebf32b57b4ef93b01a6188686c8542`.

### 2.2 Files and areas directly inspected

- Root: `README.md`, `Cargo.toml`, `pyproject.toml`, `canonical_protocol.py`.
- Rust: `crates/voin-core/src/lib.rs`, `canonical.rs`, `signature.rs`, `crates/voin-consensus/src/lib.rs`, `crates/voin-node/src/lib.rs`, `block_store.rs`, `ledger.rs`, crate manifests.
- Python/transport: `security/transport.py`.
- CI: `.github/workflows/rust-l1.yml`, `canonical-protocol.yml`, `tests.yml`.
- Tests: `tests/test_canonical_protocol.py`, selected test file paths discovered through code search.
- EVM: `contracts/voinpresale.sol`, `contracts/voinvesting.sol`, `contract_config.js` were identified by search; their full source and deployment configuration have not yet been reviewed line-by-line.
- Docs: Master Technical Blueprint, RFC 0001, canonical protocol spec, Rust L1 foundation, Rust migration plan, consensus/validator testnet, transaction signature verification, security release gates, presale reconciliation, and repository governance.

### 2.3 Scope limitation

The available repository connector did not provide a recursive Git tree listing in this audit session. File discovery therefore used README structure, code search, and targeted path fetches. The inventory below is an evidence-backed working register, **not yet a guaranteed exhaustive list of every tracked file**.

No local build/test/security scan was executed in this audit pass. GitHub workflow runs observed for the prior documentation commit were queued at the time checked; no passing result is asserted here.

## 3. Architecture and system classification

| Area | Observed role | Proposed classification | Decision |
|---|---|---|---|
| `crates/voin-core` | Protocol types, canonical encoding, state and signature prototype | Canonical L1 | Retain; Order 1–3 |
| `crates/voin-consensus` | Weighted voting state machine | Canonical L1 development | Retain; consensus design incomplete |
| `crates/voin-node` | Block store, ledger replay, older commit journal | Canonical L1 development | Retain; close storage/recovery gaps |
| `tests/vectors` | Cross-language canonical fixtures | Protocol conformance | Retain; expand only through RFC process |
| `canonical_protocol.py` | Python implementation of canonical v1 bytes/hashes | Compatibility/conformance implementation | Retain until independent vectors and migration policy are settled |
| `security/`, `wallet/`, Python gateway modules | Existing EVM/gateway/security compatibility features | Separate compatibility service | Retain isolated; do not treat as L1 |
| `node.py`, `voin.py`, `genesis.json` | Earlier Python single-process chain prototype | Legacy chain prototype | Preserve read-only until data/dependency review |
| `contracts/`, deployment scripts, `contract_config.js` | EVM token/presale subsystem | Separate EVM subsystem | Retain separately; no automatic deployment or L1 authority |
| `security/worker.js`, `wrangler.toml` | Cloudflare Worker/gateway UI or API surface | Separate edge gateway | Retain only with isolated security/release gates |
| `index.html`, `dashboard.html`, `explorer.html`, assets | Browser-facing UI | Supporting frontend | Retain; verify which pages are deployed/used |
| `migrations/`, DB helpers | Gateway and presale data persistence | Separate data subsystem | Retain until schema/caller audit |
| `.github/workflows/` | Rust, cross-language, Python/Worker/Docker and EVM checks | Repository CI | Retain; consolidate only after behavior mapping |
| `docs/` | Architecture, protocol, security, migration and release claims | Project source documentation | Reconcile contradictions before further implementation |

## 4. Confirmed findings

### F-001 — Rust is the declared canonical L1 path

The README and Blueprint designate the Rust workspace as the canonical Layer-1 path. The workspace has three crates: `voin-core`, `voin-consensus`, and `voin-node`.

**Impact:** Future L1 consensus-critical implementation must not be added to Python gateway or EVM presale code.

### F-002 — Canonical v1 Rust and Python encoders exist, but RFC 0001 remains open

Rust `canonical.rs` and Python `canonical_protocol.py` both implement candidate binary v1 encoding and share JSON golden fixtures. The current model still uses string account addresses, u64 amounts/fees/nonces, and a string-to-string data map.

**Impact:** Existing v1 must be treated as a candidate/historical format until RFC 0001 D1–D9 are resolved. Do not silently change the current bytes or relabel the format as frozen.

### F-003 — Strict canonical parsing and serde defaults are inconsistent

Rust `Transaction` uses `#[serde(default)]` for `fee` and `data`, while canonical protocol rules require the full transaction schema and reject missing fields.

**Impact:** Network/RPC deserialization must use a strict wire input type and reject omitted required fields. This is an Order 1/3 blocker.

### F-004 — State commitment is deterministic but linear

The current account state root serializes the complete sorted account map and hashes it. It is deterministic, but not an authenticated key-value structure with efficient inclusion/non-inclusion proofs.

**Impact:** Choose and specify the long-term state commitment before freezing the protocol. Do not assume current full-map hashing is the final scalable design.

### F-005 — Signature verification is a prototype, not consensus-persisted policy

Rust signature code includes ECDSA secp256k1 and ML-DSA-65 verification paths, hybrid policy handling, and wallet migration challenge code. The source comment explicitly states the policy map is supplied by the caller and is not committed to consensus state.

**Impact:** A caller-provided policy is not authoritative account state. Do not enable the verifier on a public value-bearing network until key policy, migration replay state, account binding, and validator authorization are persisted and consensus-validated.

### F-006 — Consensus is a weighted-voting building block, not complete BFT

The Rust consensus crate exposes a verifier interface and weighted quorum state machine. It does not yet provide the full leader/proposal/timeout/round-change/lock/unlock/validator-set transition protocol or a demonstrated safety proof. Tests use a test-only verifier.

**Impact:** Passing current unit tests does not establish distributed consensus safety or production finality.

### F-007 — Node storage has advanced beyond older documentation

The current `block_store.rs` stores complete block records in a versioned checksum envelope, takes an exclusive file lock, validates/replays records, and truncates only an unterminated final tail. `ledger.rs` replays blocks to reconstruct state and checks state roots.

The older `LedgerJournal` in `voin-node/src/lib.rs` still stores only block references. The node crate therefore contains two distinct storage paths with different roles and maturity.

**Impact:** README and migration/consensus docs must distinguish the newer full-block BlockStore from the older reference journal. State is replayed from genesis; snapshots, compaction, bounded replay, fault injection, and production recovery evidence remain incomplete.

### F-008 — Ledger append has an explicitly unsigned development path

`NodeLedger::append_block` is documented as development-only; `append_authenticated_block` accepts caller-supplied policies. No production network interface was observed in the inspected Rust files.

**Impact:** Keep unsigned append inaccessible to any future network-facing path. Enforce authenticated transaction admission at a single unavoidable boundary.

### F-009 — Python canonical conformance and broader gateway tests are separate from Rust L1 tests

The repository has a cross-language canonical workflow and a broad Python/Worker/Docker workflow, in addition to Rust workspace CI.

**Impact:** These workflows validate different subsystems. A green workflow must not be interpreted as validation of all VOIN components.

### F-010 — Local transport explicitly lacks production peer security

`security/transport.py` documents loopback-only TCP, newline-delimited JSON, message limits, and socket timeouts; it explicitly does not provide TLS, cryptographic peer authentication, or public P2P discovery.

**Impact:** It is not the L1 validator network. Do not expose it publicly as validator transport.

### F-011 — Multiple docs are stale or conflict with current code

At least the following need reconciliation:
- `docs/RUST_MIGRATION_PLAN.md` describes the older JSON-hash state and says checksummed framing/file locking are still missing, while the current Rust canonical encoder and BlockStore now contain these features.
- `docs/CONSENSUS_VALIDATOR_TESTNET.md` describes the older reference journal and does not adequately distinguish the newer full-block BlockStore.
- `docs/TRANSACTION_SIGNATURE_VERIFICATION_V1.md` says its status is an implementation prototype on a feature branch, while a signature implementation file is present on main.
- README's storage limitation section must be updated to distinguish reference journal from full-block BlockStore and state replay.

**Impact:** Developers can make incorrect decisions if they rely on outdated docs. Documentation reconciliation is a high-priority task before code refactoring.

### F-012 — EVM and Python gateway are separate systems, not the Rust L1

Search and targeted inspection identify Solidity token/presale contracts, Python gateway and wallet modules, Worker code, and browser UI.

**Impact:** Keep these modules isolated. Do not mass-delete them or fold their state into Rust L1 without a separate data migration and integration plan.

### F-013 — CI has overlapping responsibilities and mutable action references

The observed workflows are:
- `rust-l1.yml`: Rust formatting, Clippy, workspace tests.
- `canonical-protocol.yml`: Rust/Python shared-vector checks.
- `tests.yml`: Python pytest, Worker syntax/tests, bytecode-verifier syntax, Docker build.

They use version tags such as `actions/checkout@v4`, `actions/setup-python@v5`, and `astral-sh/setup-uv@v6`, not immutable commit SHAs.

**Impact:** Map overlap and path filters before consolidation. Consider action SHA pinning and supply-chain checks through a separately reviewed CI hardening task.

### F-014 — Branch inventory contains many non-main work branches

The branch search returned multiple historical feature, fix, audit, and migration branches. Their merge status, ancestry, unique commits, and deployment usage have not been reviewed.

**Impact:** No branch deletion or merge should occur until a branch-by-branch compare against main identifies unique work and dependencies.

## 5. Risks and priority

| Priority | Finding | Risk | Required action |
|---|---|---|---|
| P0 | RFC D1–D9 unresolved; v1 not frozen | Consensus/wire incompatibility | Finish RFC decisions and vectors before changing wire behavior |
| P0 | Signature policy not consensus-persisted | Unauthorized or inconsistent authorization | Define account key-policy state and migration state |
| P0 | Consensus lacks full BFT protocol | Safety/finality claims unsupported | Formal protocol, authenticated votes, locks, rounds, adversarial tests |
| P1 | Documentation drift | Wrong implementation decisions | Reconcile docs to actual main code |
| P1 | Storage state reconstructed by replay; no snapshots | Long recovery time and operational limits | Snapshot, bounded replay, corruption/fault tests |
| P1 | Multiple runtimes and release paths | Accidental trust-boundary crossing | Explicit API contracts and component isolation |
| P1 | CI action refs mutable; supply-chain checks not evidenced | Build pipeline exposure | CI hardening and dependency audit |
| P2 | Large legacy/feature branch footprint | Confusing source of truth and accidental regressions | Branch diff and retention review |
| P2 | Frontend and deployment use unclear | Orphaned or stale UI/config | Trace deployments, routes, secrets and callers |

## 6. Immediate no-delete/no-merge rules

Until the full inventory and dependency review are complete:

- Do not delete Python, EVM, Worker, frontend, migration, database, or legacy chain files solely because Rust is canonical.
- Do not merge feature branches solely because their names suggest useful functionality.
- Do not change canonical v1 bytes while RFC 0001 remains Draft.
- Do not enable public validators or value-bearing L1 operations.
- Do not deploy or alter token/presale contracts during this repository audit.
- Do not expose loopback-only transport to public networks.
- Do not treat a green single workflow as a full repository security sign-off.

## 7. Audit completion criteria

The audit is complete only after:
1. A recursive tracked-file inventory for `main` is generated and every tracked path is classified.
2. All manifests, lockfiles, workflows, deployment configs, database migrations, secrets references, and build scripts are reviewed.
3. Rust, Python, Worker, EVM, frontend, and data modules are mapped to entry points, callers, tests, and deployment targets.
4. All branches are compared against main and classified as merge, archive, or delete candidates with evidence.
5. Relevant CI runs are inspected and actual results recorded.
6. Documentation contradictions are reconciled with source code.
7. A prioritized remediation backlog is accepted before implementation/refactoring begins.

## 8. External audit-method references

- RustSec cargo-audit checks the resolved dependency lockfile against known Rust advisories: https://github.com/rustsec/rustsec/tree/main/cargo-audit
- NIST SP 800-204D describes software supply-chain security practices in DevSecOps CI/CD pipelines: https://csrc.nist.gov/pubs/sp/800/204/d/final

---
End of preliminary repository audit baseline.
