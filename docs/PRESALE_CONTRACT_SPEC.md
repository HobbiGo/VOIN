# VOIN Presale Contract — Reconciliation and Distribution Specification

**Status:** design specification for review only; not a deployed-contract guarantee.
**Network/payment status:** no Mainnet activation, wallet connection, payment acceptance, token transfer, or deployment is authorized by this document.

## Agreed project parameters

- Maximum token supply documented by the project: 260,000,000 VOIN.
- Presale documentation allocation: 156,000,000 VOIN.
- Planned sale structure: 10 batches of 15,600,000 VOIN.
- Documented batch price progression: US$0.01 through US$0.10 in US$0.01 increments.
- Each buyer's final reconciled entitlement is split into three claim Terms:
  - Term 1: 40%.
  - Term 2: 30%.
  - Term 3: 30%.
- The three Terms together must equal exactly 100% of the buyer's reconciled entitlement. Any integer rounding remainder must be assigned deterministically and transparently without reducing the total entitlement.
- The complete distribution period must not exceed 12 months from the formally recorded distribution-start event. Earlier completion is allowed only if all required conditions are met and every buyer entitlement remains available.
- The 40% / 30% / 30% percentages must not be changed unilaterally.
- No fixed calendar dates or staggered Term release dates are required. Once the formal distribution-start event is recorded, all three Terms become individually claimable; buyers may claim them separately in any order.

## Required contract lifecycle

1. **Sale open:** accept only transactions permitted by the final, independently reviewed payment and pricing design. Record auditable purchase events and per-buyer entitlements.
2. **Sale close:** permanently stop new purchases. Closing must be an explicit, observable state transition.
3. **Reconciliation:** calculate and verify the final paid-order ledger, per-buyer entitlements, batch totals, refunds/reversals if applicable, and total buyer liability. The reconciled totals must match the independently checked token reserve.
4. **Finalization:** freeze the reconciled buyer ledger. Corrections after finalization must use a separately specified, auditable correction process; they must not silently overwrite buyer balances.
5. **Distribution start:** record one formal start event and timestamp. This event starts the maximum 12-month period. It must occur only after successful reconciliation and reserve verification.
6. **Claims:** from the distribution-start event, each buyer may claim each of the three Terms separately, in any order, and no more than once per Term. Term 1 is 40%, Term 2 is 30%, and Term 3 is 30%. Claims must use the frozen entitlement and preserve the exact aggregate 100% entitlement. No additional staggered dates are introduced.
7. **Completion:** record evidence that all three Terms are complete within the maximum period. Unclaimed balances must remain attributable and reconcilable; expiry must not silently confiscate them.

## Mandatory security and accounting requirements before Solidity implementation

- Payment-token USD valuation must use a reviewed, reliable price source with freshness, bounds, decimal handling, and depeg/revert protections. A token must not be assumed to equal US$1 solely from its decimals.
- BNB/USD pricing must not rely on an unrestricted, undocumented owner-entered value. Oracle source, freshness, bounds, fallback, and pause behavior require independent review.
- Purchase accounting must follow confirmed payment settlement and safely handle fee-on-transfer or non-standard tokens, or explicitly reject them.
- Treasury receipts, refunds/reversals, purchase events, and the final reconciliation ledger must be auditable.
- The contract must prove that the Vesting/claim reserve is funded for the full reconciled buyer liability before distribution starts.
- All three claim Terms must be available no later than distribution start, so the project does not create a discretionary schedule after buyers have purchased.
- Allocation custody for Presale, liquidity, ecosystem/rewards, and team/development must be reconciled against actual token balances and enforceable controls. A README allocation table is not on-chain proof.
- Access control, pausing, ownership transfer, emergency behavior, reentrancy, arithmetic, token compatibility, and claim accounting require automated tests and independent smart-contract security review.
- Deployment scripts, ABI/configuration, tests, and Solidity interfaces must match exactly.

## Current source-code blockers

The reviewed `voinpresale.sol` and `voinvesting.sol` are not yet compliant with this lifecycle:

- Presale currently records Vesting allocations at purchase time rather than after a frozen final reconciliation.
- Vesting currently implements one global linear vesting schedule, not three independently tracked claim Terms.
- There is no close/finalize/reconcile state transition that freezes buyer entitlements.
- Current accepted-token accounting treats token units as USD based on decimals; it has no price oracle or depeg protection.
- BNB/USD is an owner-updatable value without demonstrated source freshness or bounds.
- Vesting funding sufficiency is not verified before finalization/distribution.
- Token allocation custody is not enforced by the documentation table alone.

The current contract files are therefore retained as review material and must not be represented as a completed or production-ready Presale contract. Do not deploy them or accept funds based on this specification.

## Simulator boundary

`scripts/presale-simulator.js` models only synthetic orders, batch arithmetic, close/reconciliation, a separate distribution-start action, and three one-time Term records. It has no real payment, wallet, RPC, private-key, token-transfer, persistence, or calendar-deadline integration. Passing simulator tests does not prove Solidity correctness or production readiness.

## Completion evidence required

- Solidity compile result and exact source commit.
- Automated tests covering close/finalize, reconciliation mismatch, immutable buyer entitlements, reserve shortfall, 40% / 30% / 30% arithmetic, duplicate claims, unauthorized calls, pause behavior, and edge cases.
- Reproducible Testnet-only integration tests using test assets and mock price feeds.
- Independent security review of the exact commit intended for any deployment.
- Legal and adult/guardian oversight appropriate to any future fundraising decision.
