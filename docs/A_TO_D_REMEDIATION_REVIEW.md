# VOIN — A–D Remediation Review

**Review date:** 8 December 2026  
**Scope:** static repository review and safe remediation planning only  
**Base:** `feature/docs-tokenomics-dec06`  
**Status:** no contract execution, wallet connection, payment, deployment, or production activation

This document records the concrete A–D findings and the conditions that must be met before implementation work can be considered complete. It does not authorize a Presale, fundraising, Mainnet deployment, or handling real assets.

## A. Reconcile Presale and Vesting

### Agreed distribution rule

- Presale buyer entitlements are reconciled after the sale closes.
- Each buyer's final reconciled entitlement is divided into exactly three claim Terms:
  - **Term 1: 40%**
  - **Term 2: 30%**
  - **Term 3: 30%**
- The percentages apply to each buyer's final reconciled VOIN entitlement, not to the total supply or to each purchase separately.
- The three percentages total 100%; no entitlement may be silently omitted or double-counted.
- All three Terms must complete within at most 12 months from the formally defined distribution start.
- Distribution may finish earlier only when all required conditions are met and buyer entitlements are preserved.
- The 40% / 30% / 30% split is the agreed planning baseline and must be published with the applicable claim schedule before any purchase. It must not be changed unilaterally.
- Unclaimed entitlements remain attributable to the buyer and must be reconcilable.
- Completing claims does not guarantee exchange listing or market tradability.

### Still to be specified

- Exact claim-opening dates or objective release conditions for Term 1, Term 2, and Term 3.
- The formal event and evidence that establish the distribution start and begin the 12-month period.
- The process for reconciling purchases, refunds or reversals (if applicable), duplicate records, corrections, and buyer balances before the final ledger is frozen.
- How early completion is determined and publicly evidenced without reducing any buyer's entitlement.

### Source findings

1. `voinpresale.sol` calls `addAllocation(buyer, batchId, voinAmount)` during each purchase. This records buyer entitlements before final sale reconciliation.
2. `voinvesting.sol` implements one global linear schedule using `vestingStart` and `vestingDuration`; it does not implement three independent Terms or the overall 12-month rule.
3. There is no reviewed finalization/reconciliation lifecycle that freezes the purchase ledger and establishes the official distribution start.
4. The reviewed contracts do not implement the agreed 40% / 30% / 30% Term schedule.

### Required resolution

- Treat 40% / 30% / 30% as the approved documentation baseline; do not invent claim dates or release conditions.
- Define a reconciliation specification covering total paid, total token entitlement, per-buyer entitlement, already-recorded allocations, corrections, and total available token balance.
- Define the event that starts the 12-month clock and how early completion works without reducing entitlements.
- Do not retrofit the current purchase-time allocation into a new schedule without a migration and compatibility review.

**Status: PARTIALLY SPECIFIED — percentages are agreed; claim triggers, dates, reconciliation and contract implementation remain unresolved.**

## B. Make Tokenomics and parameters consistent

### Confirmed documentation baseline

Total supply: **260,000,000 VOIN**.

| Allocation | Share | Amount |
|---|---:|---:|
| Presale | 60% | 156,000,000 |
| Liquidity | 15% | 39,000,000 |
| Ecosystem & rewards | 15% | 39,000,000 |
| Team & development | 10% | 26,000,000 |
| **Total** | **100%** | **260,000,000** |

If the full 156,000,000 VOIN Presale allocation is ultimately confirmed as the buyer entitlement pool, the corresponding illustrative Term totals are 62,400,000 VOIN (40%), 46,800,000 VOIN (30%), and 46,800,000 VOIN (30%). These are arithmetic projections, not proof that the contract currently reserves or holds those balances. Final buyer-level amounts must be calculated from the reconciled ledger.

The README also describes ten equal Presale batches of 15,600,000 VOIN each, with planned prices from US$0.01 through US$0.10 in US$0.01 increments.

### Inconsistencies found

1. `voinpresale.sol` initializes prices as `i * 1e16`, which corresponds to US$0.01, US$0.02, … US$0.10.
2. `scripts/deploy.js` and `tests/VOINPresale.test.js` instead define a different ten-price array: US$0.01, 0.012, 0.015, 0.018, 0.02, 0.024, 0.028, 0.032, 0.036, 0.04. The reviewed Presale constructor does not accept that array.
3. `contract_config.js` exposes the single global vesting ABI, not a three-Term schedule or finalization/reconciliation status.
4. `vointoken.sol` mints the full maximum supply to the initial treasury. The README allocation table is not, by itself, proof that the 60/15/15/10 allocations have been separately reserved or enforced on-chain.

### Required resolution

- Maintain one approved source of truth for total supply, allocation, batch quota, batch price, and the three-Term split.
- Record the exact source and approval status for every parameter.
- Do not silently choose between the conflicting batch price arrays.
- Treat the allocation table and illustrative Term totals as documentation until independently reconciled against actual token balances and contract restrictions.

**Status: PARTIALLY DOCUMENTED — Term percentages are recorded; batch pricing and on-chain allocation evidence still need reconciliation.**

## C. Make tests test the actual contracts

### Concrete repository-layout and interface blockers

1. `hardhat.config.js` points Solidity sources to `./contracts` and tests to `./test`.
2. In the reviewed branch, the Solidity files are at repository root (`voinpresale.sol`, `voinvesting.sol`, `vointoken.sol`) and the JavaScript test is under `tests/VOINPresale.test.js`. The configured `contracts/` and `test/` paths are absent from the reviewed tree.
3. Actual contract names are `VoinPresale`, `VoinVesting`, and `VoinToken`; the deployment script and test request `VOINPresale` and `VOINVesting`.
4. The actual `VoinPresale` constructor accepts three arguments: treasury, vesting address, and initial BNB/USD price. The deployment script and test pass five arguments.
5. The test requests a `MockERC20` artifact, but no such contract is present in the reviewed source tree.
6. The test calls `vesting.setPresaleContract`; the reviewed vesting contract instead exposes `setAllocator`.
7. Test revert-message expectations do not match the messages in the current Solidity source.

### Required resolution

- First select and document the canonical source/test directory layout.
- Align artifact names, constructor arguments, and fixture contracts with the exact Solidity source.
- Add tests for the agreed specification only after its missing parameters have been approved.
- Report compile and test results with the exact commit SHA and command output. A test file existing in the repository is not evidence that it ran or passed.

**Status: BLOCKED — current Hardhat configuration and test suite are not reliable evidence of contract correctness.**

## D. Review payment security and token allocation

### Payment-path findings in `voinpresale.sol`

1. `buyWithToken` derives USD value from token amount and decimals as if every accepted payment token were worth exactly US$1. The reviewed code has no price source or depeg protection for accepted tokens.
2. BNB/USD is stored as an owner-updatable value. The reviewed contract does not establish the provenance, freshness, or bounds of that value.
3. The Presale sends payment directly to the configured treasury. The reviewed code does not provide a separate accounting/reconciliation ledger for received funds beyond purchase events and counters.
4. The Presale records Vesting entitlements but does not itself prove that the Vesting contract is funded with enough VOIN to satisfy all recorded entitlements.
5. The Vesting claim path checks its token balance at claim time. If the contract is not funded sufficiently, claims can fail even when an entitlement was recorded.
6. The token contract's initial mint sends the full supply to the initial treasury. The reviewed files do not prove a protected, auditable allocation of Presale and non-Presale reserves.

### Separate security prototype

The `HobbiGo/voin-newproject-security` `main` branch is a separate prototype, not a compatible replacement for the main project. Its reviewed `server.js` contains:
- a hard-coded JWT secret;
- a deterministic demo private key and fixed demo PIN;
- wildcard CORS;
- static serving from the repository root;
- a server-side demo wallet used to sign transactions.

The repository also contains a committed `node_modules/` tree and database file, which require a separate repository-hygiene and data-exposure assessment.

### Required resolution

- Do not use the prototype with real accounts, wallets, or assets.
- Keep secrets out of source control; rotate any credential that may have been exposed.
- Restrict origins and static-file serving; remove server-held demo signing credentials.
- Before any future payment integration is considered, require independent review of payment-token valuation, price freshness, transfer behavior, purchase accounting, treasury controls, Vesting funding, and total buyer liabilities.
- Reconcile token balances against all recorded buyer entitlements and non-Presale allocations using a read-only review process.

**Status: BLOCKED — payment valuation and token-reserve controls are not sufficiently evidenced. Prototype must remain isolated.**

## Remediation order and evidence required

1. Record the agreed 40% / 30% / 30% distribution split and complete the remaining claim-trigger, schedule and reconciliation specification (A/B).
2. Resolve parameter conflicts and document the final allocation/batch ledger (B).
3. Align build paths and test fixtures, then obtain reproducible local compile/test evidence (C).
4. Complete an independent review of payment valuation, treasury handling, Vesting funding, and prototype isolation (D).
5. Obtain independent smart-contract security and legal review before any production decision.

## Change boundary

This review branch is documentation-only. No Solidity contract, payment logic, deployment script, wallet code, Mainnet setting, or security prototype file has been changed. No deployment, wallet connection, purchase, approval, transfer, claim, or other asset-moving transaction has been performed.
