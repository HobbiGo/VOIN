# VOIN Branch Divergence Review — 2026-12-26

Status: preliminary branch comparison against `main`; review only. No branch was merged, deleted, rebased, or force-updated.

## Method

Compared each branch returned by GitHub branch search with the current `main` ref using GitHub's commit comparison endpoint. `ahead` is the number of branch-only commits relative to the merge base; `behind` is the number of main-only commits. File counts and sample paths are the comparison endpoint's reported diff, not a full code review. Large comparisons may be truncated by GitHub. A branch being ahead does not mean its changes are correct or safe to merge.

The repository search returned 29 branches: `main` plus 28 other branches. The comparison covered all 28 other branches.

## Branch comparison

| Branch | Ahead | Behind | Files reported | Initial disposition |
|---|---:|---:|---:|---|
| `audit/testnet-backend-hardening-20261209` | 127 | 253 | 64 | High-risk broad divergence; inspect commit-by-commit and deployment/data dependencies |
| `chore/voin-repo-cleanup` | 0 | 24 | 0 | Behind only; no unique commits to preserve |
| `docs/voin-structure-and-migration-boundaries` | 1 | 23 | 1 | Review unique documentation commit; likely candidate for selective reference |
| `feat/canonical-binary-protocol-v1` | 1 | 22 | 10 | Important protocol history; compare against canonical implementation on main before any cherry-pick |
| `feat/rust-block-store-hardening` | 8 | 23 | 3 | Storage history; review unique hardening commits against current BlockStore |
| `feat/rust-full-block-storage` | 0 | 29 | 0 | Behind only; no unique commits to preserve |
| `feat/rust-l1-foundation` | 0 | 65 | 0 | Behind only; no unique commits to preserve |
| `feature/abci-voin` | 34 | 773 | 54 | Separate Go/ABCI consensus direction; do not merge into Rust L1 without architecture decision |
| `feature/automatic-wallet-investor-sync` | 39 | 253 | 18 | Supporting wallet/presale work; isolate from L1 foundation |
| `feature/customer-account-center-20261208` | 78 | 253 | 48 | Customer portal/presale scope; separate subsystem review |
| `feature/customer-center-data-foundation-20261208` | 85 | 253 | 52 | Customer data/security scope; inspect DB and privacy dependencies before reuse |
| `feature/customer-inbox-prototype-20261208` | 74 | 253 | 47 | Customer inbox/UI scope; separate subsystem review |
| `feature/docs-tokenomics-dec06` | 4 | 253 | 3 | Documentation history; review individually if still needed |
| `feature/ledger-storage` | 17 | 773 | 21 | Legacy Python ledger/storage direction; do not merge into Rust L1 |
| `feature/multichain-quote-simulator-20261208` | 71 | 253 | 45 | Multichain/presale simulator; separate subsystem |
| `feature/signed-transfers` | 56 | 773 | 176 | Large historical implementation; high merge/conflict risk, review only by specific requirement |
| `feature/transaction-signature-verification-v1` | 11 | 21 | 8 | Historical signature implementation; compare with current main and retain only missing tests/spec detail |
| `feature/transaction-signatures` | 4 | 773 | 8 | Legacy Python signing implementation; not equivalent to Rust L1 verifier |
| `feature/voin-defensive-hardening-dec08` | 4 | 253 | 3 | Presale/repository docs; separate from L1 |
| `feature/voin-presale-security-fix` | 0 | 72 | 0 | Behind only; no unique commits to preserve |
| `feature/wallet-customer-session-20261208` | 102 | 253 | 57 | Broad wallet/customer scope; inspect auth, DB, secrets, and deployments before reuse |
| `fix/ci-python-tests-20261208` | 67 | 253 | 43 | CI/Python/supporting-system changes; inspect workflows and test impact separately |
| `fix/investor-wallet-cross-origin-20261209` | 81 | 253 | 36 | Wallet/presale/web scope; inspect auth and origin controls before reuse |
| `fix/private-founder-treasury` | 25 | 253 | 15 | Sensitive treasury-related code path; no merge without dedicated security review |
| `fix/secure-wallet-connection` | 7 | 253 | 4 | Wallet connection scope; review against current auth/session model |
| `review/a-d-remediation-20261208` | 26 | 253 | 8 | Remediation documentation/simulator scope; review only if still applicable |
| `security/block-genesis` | 12 | 773 | 17 | Legacy Python chain/security implementation; do not treat as Rust L1 security |
| `security/transaction-v2` | 6 | 773 | 12 | Legacy Python transaction-v2 path; separate from canonical Rust protocol |

## Findings

1. Most branches are materially behind current `main`; many also contain unique commits and are therefore divergent, not safely deletable based on age alone.
2. Several branches contain unrelated product surfaces (customer portal, inbox, investor wallet, presale simulator, multichain quote, treasury) and must remain separate from the Rust L1 foundation.
3. The branches with the strongest direct protocol/storage relevance are:
   - `feat/canonical-binary-protocol-v1`
   - `feat/rust-block-store-hardening`
   - `feature/transaction-signature-verification-v1`
   These are historical sources for comparison only; current `main` already contains canonical encoding, BlockStore, and signature prototypes. Any reuse must be justified by a concrete missing change.
4. `feature/abci-voin` represents a separate Go/ABCI architecture direction. It must not be merged into the Rust L1 without an explicit architecture decision.
5. Python legacy chain branches and Rust L1 branches are not interchangeable. Their signatures, ledgers, and genesis logic do not automatically establish Rust protocol correctness.

## Required next review

- Inspect unique commits, not just branch names, for the three Rust/protocol branches above.
- Check open PRs and deployment references before any branch deletion.
- Review security-sensitive wallet/treasury/presale branches independently, including secrets, database migrations, authentication, and cross-origin behavior.
- Decide whether any branch is to be archived, retained, or selectively cherry-picked only after code-level review.
- Do not bulk-delete branches, force-push, or merge divergent branches as part of cleanup.

## Release boundary

This review is repository hygiene and provenance work. It does not certify code quality, security, CI status, test coverage, or production readiness of any branch.
