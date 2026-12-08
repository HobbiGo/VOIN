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

- The formal event and evidence that establish the distribution start and begin the 12-month period. No fixed calendar dates or staggered Term releases are required; all three Terms become individually claimable when distribution starts.
- The process for reconciling purchases, refunds or reversals (if applicable), duplicate records, corrections, and buyer balances before the final ledger is frozen.
- How early completion is determined and publicly evidenced without reducing any buyer's entitlement.

### Source findings

1. `voinpresale.sol` calls `addAllocation(buyer, batchId, voinAmount)` during each purchase. This records buyer entitlements before final sale reconciliation.
2. `voinvesting.sol` implements one global linear schedule using `vestingStart` and `vestingDuration`; it does not implement three independent Terms or the overall 12-month rule.
3. There is no reviewed finalization/reconciliation lifecycle that freezes the purchase ledger and establishes the official distribution start.
4. The reviewed contracts do not implement the agreed 40% / 30% / 30% Term schedule.

### Required resolution

- Treat 40% / 30% / 30% as the approved distribution rule. All three Terms become individually claimable when the formal distribution-start event is recorded; no calendar release schedule is added.
- Define a reconciliation specification covering total paid, total token entitlement, per-buyer entitlement, already-recorded allocations, corrections, and total available token balance.
- Define and record the event that starts the 12-month clock and how early completion works without reducing entitlements.
- Do not retrofit the current purchase-time allocation into a new schedule without a migration and compatibility review.

**Status: SPECIFIED AT DOCUMENT LEVEL — 40% / 30% / 30%, separate one-time claims, close/reconciliation before distribution, and a maximum 12-month distribution period are documented. Solidity implementation and security verification remain unresolved.**

## B. Make Tokenomics and parameters consistent

### Cross-source comparison

The following sources were inspected on this review branch:

| Source | Total supply / allocation | Presale batch prices | Finding |
|---|---|---|---|
| Official VOIN website source, `index.html` | 260,000,000 VOIN; Presale 60%, Liquidity 15%, Ecosystem & Rewards 15%, Team & Development 10% | US$0.01 to US$0.10, increasing by US$0.01 | Allocation and displayed price schedule match the approved documentation baseline |
| `README.md` | Same 260,000,000 VOIN and 60/15/15/10 allocation | Ten equal batches of 15,600,000 VOIN at US$0.01–US$0.10 | Matches the website |
| `voinpresale.sol` | Ten batches, each 15,600,000 VOIN | Constructor initializes batch prices as 1-cent increments from US$0.01 to US$0.10 | Batch quantity and price progression match the website and README |
| `scripts/deploy.js` | No independent allocation ledger | Contains a conflicting price array from US$0.01 to US$0.04 with irregular increments | Does not match the website, README, or current Presale contract interface |
| `tests/VOINPresale.test.js` | Test setup assumes 156,000,000 VOIN for Presale | Repeats the conflicting US$0.01–US$0.04 price array | Test assumptions are stale and the suite also targets mismatched contract names/interfaces |
| `contract_config.js` | Declares total supply 260,000,000 and Presale allocation 156,000,000 | Does not declare a canonical ten-batch price table | Incomplete as a shared parameter source; its ABI declarations also need separate interface verification |

### Confirmed documentation baseline

Total supply: **260,000,000 VOIN**.

| Allocation | Share | Amount |
|---|---:|---:|
| Presale | 60% | 156,000,000 |
| Liquidity | 15% | 39,000,000 |
| Ecosystem & rewards | 15% | 39,000,000 |
| Team & development | 10% | 26,000,000 |
| **Total** | **100%** | **260,000,000** |

The Presale allocation is described as ten equal batches of 15,600,000 VOIN. The website, README, and current Solidity constructor use prices from US$0.01 through US$0.10 in US$0.01 increments.

The 40% / 30% / 30% claim split is a separate distribution rule and is recorded in section A. It must not be confused with the 60% Presale allocation of total token supply.

### Inconsistencies and limits

1. `scripts/deploy.js` and `tests/VOINPresale.test.js` contain a different ten-price array (US$0.01, 0.012, 0.015, 0.018, 0.02, 0.024, 0.028, 0.032, 0.036, 0.04). This conflicts with the website, README, and current contract constructor.
2. `contract_config.js` records the supply and Presale quota but has no explicit canonical batch-price table. Its ABI declarations must not be treated as proof that the listed methods exist in the current Solidity contracts.
3. `vointoken.sol` mints the full maximum supply to the initial treasury. The README and website allocation table do not prove that the 60/15/15/10 allocations have been separately reserved, locked, or enforced on-chain.
4. The current contract records buyer allocations at purchase time and the Vesting contract uses one global linear schedule. Neither implements the agreed three-Term distribution rule from section A.

### Required resolution

- Keep the website and README allocation baseline at 60% / 15% / 15% / 10%, totaling 260,000,000 VOIN.
- Keep the documented Presale plan at ten equal quotas of 15,600,000 VOIN and the website's US$0.01–US$0.10 one-cent progression as the reviewed documentation baseline.
- Mark the deployment script and test price arrays as conflicting; do not treat them as approved parameters or use them as evidence of a working implementation.
- Treat `contract_config.js` as incomplete until its data and ABI are reconciled against the actual source interfaces in a separate, controlled review.
- Treat allocation figures as documentation until independently reconciled against token balances, custody controls, and enforceable contract restrictions.

**Status: DOCUMENTATION BASELINE MATCHES — website and README agree on allocations and batch prices; deployment/test files and shared config remain inconsistent or incomplete. No contract, deployment, wallet, payment, or live presale logic was changed.**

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

This review branch contains documentation plus one isolated local-only simulator: `scripts/presale-simulator.js` and its guide `docs/PRESALE_SIMULATOR.md`. The simulator is in-memory and has no wallet, RPC, payment provider, private-key, token-transfer, or persistent-storage integration. No Solidity contract, real payment logic, deployment script, wallet code, Mainnet setting, or security prototype file has been changed. No deployment, wallet connection, real purchase, approval, transfer, claim, or other asset-moving transaction has been performed.


## E. Local-only Presale simulation added

A non-production simulator was added at `scripts/presale-simulator.js` with usage notes in `docs/PRESALE_SIMULATOR.md`.

It models synthetic buyer IDs, the documented 10-batch quota/price progression, purchase limits, in-memory order records, and the 40% / 30% / 30% buyer entitlement split. Its payment and claim statuses explicitly indicate simulation only. It has no wallet, RPC, payment-provider, token-transfer, or persistence integration.

Commands:
- `node scripts/presale-simulator.js --self-test`
- `node scripts/presale-simulator.js --demo`

**Status: ADDED — simulator source has a close-and-reconciliation gate before claims. GitHub Actions run 48019583773 completed both the simulator self-test and demo steps successfully. This does not resolve the Solidity, deployment, payment-security, or production-readiness blockers in A–D.**

## F. Enforce the agreed simulation lifecycle

The local-only simulator now models the minimum agreed order of operations:

1. Record synthetic purchase orders while the simulation is open.
2. Close and finalize the simulated Presale with an explicit test-only distribution-start timestamp.
3. Reconcile the sum of orders, buyer entitlements, and batch sales; finalization fails if the totals differ.
4. Reject any further simulated purchase after finalization.
5. Permit simulated Term claims only after close and reconciliation; prevent a second claim of the same Term by the same synthetic buyer.

The timestamp is a test input only. The simulator does not invent Term opening dates, release conditions, or a formal calendar deadline for the 12-month maximum. Those remain unresolved specification decisions and must not be guessed.

**Status: IMPLEMENTED AND CI-VERIFIED — GitHub Actions run 48019583773 reports the simulator self-test and demo steps completed successfully. The Solidity Presale/Vesting contracts remain unchanged.**


## G. Python CI failure remediation — verified 8 December 2026

### Recorded test history

| GitHub Actions run | Result | Evidence |
|---|---|---|
| #663 (initial review) | FAILED | 640 passed, 30 failed, 17 errors. Presale simulator self-test and demo steps completed successfully; failures were in the broader Python suite. |
| #708 (intermediate remediation) | FAILED | 679 passed, 8 failed. Remaining failures exposed invalid EVM address fixtures, a P2P import-time Presale configuration dependency, and a misleading engine readiness status. |
| #710 (final remediation verification) | **SUCCESS** | **687 passed, 0 failed, 0 errors** in 26.11 seconds. Presale simulator self-test and demo also completed successfully. |

### Changes included in the remediation branch

- Wallet verification now uses the supported Web3 address-validation API.
- Local test gateway accepts port `0` for operating-system-assigned ephemeral ports.
- Challenge validation normalizes uppercase EVM address prefixes.
- Invalid HTTP limit input is normalized safely.
- Wallet type assertions match the implementation's `EVM` classification.
- Invalid wallet and peer address fixtures were corrected; production address validation was not weakened to accommodate malformed fixtures.
- Reviewed security modules no longer self-report `MAINNET_READY`; they report `READY_FOR_TESTING` instead.
- Importing `node.py` no longer creates a default persistent database, generates a development validator key, or initializes an unused RPC transaction verifier.
- The legacy Python Presale purchase endpoint now fails closed with HTTP 503 because its referenced Presale adapter is missing and no reviewed purchase implementation exists. This is an intentional safety boundary, not a working payment integration.

### Exact verification reference

- Repository: `HobbiGo/VOIN`
- Branch: `fix/ci-python-tests-20261208`
- Verified commit: `323ce126b4c774f6f70c320a00c0b9760b3efd4a`
- Pull request: [#4 — fix: remediate VOIN Python CI failures](https://github.com/HobbiGo/VOIN/pull/4) (draft; not merged)
- GitHub Actions: [VOIN Tests run #710](https://github.com/HobbiGo/VOIN/actions/runs/48021698268)
- Python test summary: `687 passed in 26.11s`
- Presale simulator self-test: PASS
- Presale simulator demo: PASS

### Scope and remaining blockers

This result verifies the Python test suite and the local-only Presale simulator on the recorded commit. It does **not** verify Solidity compilation or contract behavior, Hardhat deployment scripts, real payment processing, wallet safety for real assets, oracle security, token reserve adequacy, Mainnet readiness, or independent smart-contract audit completion. Sections A–D retain their stated implementation/security blockers. No production branch was changed, no PR was merged, and no deployment, wallet connection, payment, or asset transfer was performed.

**Status: PYTHON CI REMEDIATION VERIFIED — 687/687 tests passed on commit `323ce126b4c774f6f70c320a00c0b9760b3efd4a`. Solidity and independent security review remain open.**