# VOIN Repository Remediation Backlog

**Source:** Preliminary repository audit baseline 2026-12-26  
**Status:** Proposed work queue; no implementation changes authorized by this list alone.  
**Execution rule:** Complete one scoped task, tests, documentation and review before starting the next.

## Workstream A — Complete the audit

| ID | Priority | Task | Required output / exit condition |
|---|---|---|---|
| AUD-01 | P0 | Generate recursive tracked-file inventory for main | Complete path list with file size/type/hash and no omitted tracked paths |
| AUD-02 | P0 | Map entry points and runtime deployments | Python, Worker, EVM, frontend, Rust binaries and CI deploy targets mapped |
| AUD-03 | P0 | Map imports/callers/tests/config/secrets by subsystem | Dependency graph and secret-name inventory; never expose secret values |
| AUD-04 | P1 | Review every workflow and repository setting | Triggers, permissions, action versions, environments, branch protection and deployment scope documented |
| AUD-05 | P1 | Compare every non-main branch with main | Unique commits, file diffs, PR/deployment references, archive/delete/merge recommendation |
| AUD-06 | P1 | Inspect lockfiles and dependency graphs | Rust/Python/Node dependency inventory, advisories, licenses, sources and duplicate versions |
| AUD-07 | P1 | Review database schemas and migrations | Ownership, schema compatibility, replay/idempotency, backups and migration path |
| AUD-08 | P1 | Review frontend and deployment usage | Identify live pages, obsolete pages, routes, domains and build ownership |

## Workstream B — Documentation reconciliation

| ID | Priority | Task | Required output / exit condition |
|---|---|---|---|
| DOC-01 | P0 | Reconcile `docs/RUST_MIGRATION_PLAN.md` with main code | Remove obsolete claims about missing binary hashing/checksum/file locking; record remaining gaps accurately |
| DOC-02 | P0 | Reconcile node storage docs | Explain distinction between legacy reference journal, full-block BlockStore and replayed in-memory state |
| DOC-03 | P0 | Update signature document status | Reflect code on main, caller-supplied policy limitation, absent consensus policy persistence and migration-state requirements |
| DOC-04 | P1 | Reconcile canonical v1 spec and RFC 0001 | Define current candidate vs future frozen version; preserve historical v1 bytes |
| DOC-05 | P1 | Normalize status labels | Use consistent Proposed / Draft / Implemented / Tested / Independently Reviewed / Production Approved states |
| DOC-06 | P1 | Add file ownership and lifecycle notes | Each subsystem document identifies owner, entry point, data, trust boundary, tests and retirement criteria |

## Workstream C — Protocol and Rust foundation

| ID | Priority | Task | Required output / exit condition |
|---|---|---|---|
| L1-01 | P0 | Resolve RFC 0001 D1–D9 | Reviewed decisions with exact rationale and compatibility consequences |
| L1-02 | P0 | Strict transaction input types | Missing/unknown/duplicate/oversized fields rejected before consensus logic |
| L1-03 | P0 | State commitment specification | Exact authenticated state structure, proof rules, defaults and cross-language vectors |
| L1-04 | P0 | Signature-policy state design | Key-policy registry and migration replay state are consensus-bound |
| L1-05 | P1 | Complete deterministic execution spec | Account model, fee policy, asset units, supply, nonce, action IDs and error semantics |
| L1-06 | P1 | Complete durable state design | Snapshots, bounded replay, compaction, crash recovery, disk failure and restore testing |
| L1-07 | P0 | Complete consensus protocol design | Leader/proposal, rounds, timeout, lock/unlock, validator set, equivocation and safety assumptions |
| L1-08 | P1 | Authenticated validator networking | P2P identity, message signing, anti-replay, rate limiting and fault tests |
| L1-09 | P1 | Independent conformance and security review | Second implementation reproduces vectors; audit findings tracked and remediated |

## Workstream D — CI and supply-chain hardening

| ID | Priority | Task | Required output / exit condition |
|---|---|---|---|
| CI-01 | P1 | Review action pinning | External actions pinned to reviewed immutable SHAs or documented exception |
| CI-02 | P1 | Add Rust dependency advisory/license/source checks | Reproducible reports for lockfile and policy |
| CI-03 | P1 | Add Python/Node dependency audit | Lockfile-backed scan with documented exceptions |
| CI-04 | P1 | Review Docker build and runtime | Minimal image, non-root runtime where possible, no secrets in image/layers, reproducible build inputs |
| CI-05 | P2 | Reduce overlapping CI duplication | Clear workflow ownership and no lost test coverage |
| CI-06 | P1 | Verify branch protection/rulesets | Required checks/reviews confirmed on main; no assumption based on README |

## Workstream E — Separate systems and retirement

| ID | Priority | Task | Required output / exit condition |
|---|---|---|---|
| SEP-01 | P1 | Isolate Python gateway release lifecycle | No consensus authority; explicit API/auth/data boundary |
| SEP-02 | P1 | Preserve EVM subsystem separately | Contract and presale operations have independent test/audit/release gates |
| SEP-03 | P1 | Review Worker and browser UI | Routes and secrets mapped; public transport limitations explicit |
| SEP-04 | P2 | Review legacy Python chain and database | Read-only export and reconciliation plan before retirement |
| SEP-05 | P2 | Retire confirmed obsolete files only | Caller/test/deploy proof, data migration, rollback and explicit deletion record |

## Proposed execution order

1. AUD-01 to AUD-03: complete inventory and dependency graph.
2. DOC-01 to DOC-04: remove contradictory project documentation.
3. L1-01 to L1-04: protocol, strict input, state commitment and signature policy.
4. CI-01 to CI-06: improve repeatability and supply-chain visibility.
5. L1-05 to L1-09: complete the remaining L1 foundation gates.
6. SEP-01 to SEP-05: migrate or retire separate/legacy systems only when proven safe.

## Stop conditions

Stop and document rather than guessing if a file has an unknown caller, a deployment reference, a database/data dependency, a secret/config dependency, or an unreviewed unique branch change. No bulk deletion, broad rename, protocol-byte rewrite, or contract deployment is part of this backlog.

---
End of VOIN remediation backlog.
