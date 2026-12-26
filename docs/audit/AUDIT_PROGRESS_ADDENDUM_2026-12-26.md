# VOIN Audit Progress Addendum — 2026-12-26

**Scope:** Follow-up evidence gathered after the preliminary audit baseline.  
**Branch:** `main`  
**Status:** Partial progress; AUD-01 and the complete AUD-02/AUD-03 mapping remain open.

## 1. Main-branch documentation changes

The README node-storage limitation section was corrected to distinguish:
- the newer `crates/voin-node/src/block_store.rs` `BlockStore`, which persists complete block records in a versioned checksum envelope and replays blocks;
- `NodeLedger`, which reconstructs state from genesis and checks state roots; and
- the older `LedgerJournal` in `crates/voin-node/src/lib.rs`, which persists block references only.

The README now explicitly records that snapshots, compaction, bounded replay, durable state snapshots, comprehensive fault injection, crash/restart testing, and independent recovery review remain outstanding.

Commits:
- `fa29e3927cb67abfe0315221ee4643b548eaaab1` — reconcile README storage status.
- `a9511b7b85e9ff5029b31738d925fee957342572` — add system map and runtime boundaries.
- `96687a5c344642b6a23c5f381abc18b14b1f3f79` — link system map from README.

## 2. Runtime and entrypoint evidence

| Component | Confirmed entrypoint/configuration | Finding |
|---|---|---|
| Rust L1 workspace | Root `Cargo.toml` lists `voin-core`, `voin-consensus`, `voin-node` | The inspected manifests define libraries. No production validator executable was evidenced in this pass. |
| Python Flask app | `node.py` exports Flask `app`; `pyproject.toml` sets Vercel entrypoint `node:app` | Legacy/compatibility runtime, not Rust L1. |
| Python container | `Dockerfile` starts Gunicorn with `node:app` on port 5000 | Same Flask application packaged as a container. |
| Cloudflare Worker | `wrangler.toml`: `main = "security/worker.js"` | Separate edge gateway; code selects BSC EVM chain IDs 56/97. |
| EVM subsystem | `contracts/`, `scripts/deploy-testnet.js`, `contract_config.js` | Separate BSC token/presale system, not Rust L1. |
| Browser pages | `index.html`, `dashboard.html`, `explorer.html` | Supporting pages; actual live deployment ownership still unverified. |
| CI | Rust, canonical protocol, and broader Python/Worker/Docker workflows | Separate test scopes; none alone validates the entire ecosystem. |

This table is not a complete deployment inventory. Domain mappings, hosting project IDs, environment scopes, route-level callers, and production secret references still require inspection.

## 3. Recheck of three high-value historical branches

All comparisons use `main` as base. Counts are the observed GitHub compare result at the time of this addendum and may change as branches advance.

| Branch | Ahead / behind | Unique diff observed | Disposition |
|---|---:|---|---|
| `feat/canonical-binary-protocol-v1` | 1 / 25 | Its `crates/voin-core/src/canonical.rs` has the exact same blob SHA as `main`; the branch's historical additions are already represented on main. | No cherry-pick. Preserve pending full branch inventory. |
| `feat/rust-block-store-hardening` | 8 / 26 | Compared `block_store.rs` has the same 341-line structure as main; the observed textual differences are test fixture genesis hashes. The branch uses the literal `"genesis"`, while main uses a 32-byte hex hash. | Do not merge; main's fixture is more consistent with the 32-byte hash contract. Preserve until all unique commits and refs are reviewed. |
| `feature/transaction-signature-verification-v1` | 11 / 24 | `signature.rs` and `ledger.rs` have the exact same blob SHAs on the branch and main. | No cherry-pick. Preserve pending full branch inventory. |

These results do not authorize deletion of any branch. They only show that the inspected files do not justify merging these branches wholesale.

## 4. CI status for documentation commits

At the time checked:
- Commit `96687a5c344642b6a23c5f381abc18b14b1f3f79`: Rust L1, VOIN Tests, and Solidity CI were **queued**.
- Commit `a9511b7b85e9ff5029b31738d925fee957342572`: VOIN Tests was **in progress**; Rust L1 and Solidity CI were **queued**.

No success is asserted. These workflow runs must be rechecked before describing the documentation changes as CI-validated.

## 5. Remaining audit blockers

1. **AUD-01:** A recursive Git tree / tracked-file inventory has not been obtained. GitHub code search and targeted file reads are incomplete discovery methods.
2. **AUD-02:** Map every deployed route, domain, hosting project, environment, build command, and release target.
3. **AUD-03:** Build import/caller/test/configuration maps for Rust, Python, Worker, EVM, frontend, and database modules. Record secret variable names only; never copy secret values.
4. Review all workflows, repository settings and branch protection.
5. Review all dependency lockfiles, database migrations, contract source and deployment references.
6. Compare every remaining non-main branch and inspect PR/deployment references before recommending archive or deletion.

## 6. Safety decision

No files, branches, contracts, databases, or deployment resources were deleted or deployed. No branch was merged. The Rust L1 remains development-only. The audit is still preliminary and no production-readiness claim is made.
