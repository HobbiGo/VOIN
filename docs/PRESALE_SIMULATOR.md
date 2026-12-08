# VOIN Presale Simulator — Local Only

## Purpose

This tool is a deterministic, in-memory model for reviewing the draft Presale arithmetic and buyer allocation ledger. It is not a sale application, payment processor, wallet integration, or blockchain contract.

## Run

Requires Node.js with built-in modules only:

```bash
node scripts/presale-simulator.js --self-test
node scripts/presale-simulator.js --demo
```

## Rules represented

- 10 sequential batches.
- 15,600,000 VOIN quota per batch.
- Batch price progression: US$0.01 to US$0.10, increasing by US$0.01.
- Minimum simulated order: US$25.
- Maximum simulated amount per synthetic buyer per batch: US$10,000.
- Orders cannot cross a batch boundary; a new order uses the next batch after the previous batch is exactly full.
- Each synthetic buyer's recorded entitlement is split into Term 1 40%, Term 2 30%, and Term 3 30%. Integer remainder is assigned to Term 3 so the three amounts sum exactly to the recorded entitlement.
- Presale simulation must be explicitly closed and reconciled before distribution can start.
- Reconciliation checks that the sum of simulated orders, buyer entitlements, and batch sales is identical; after finalization, new simulated purchases are rejected.
- Distribution is started as a separate explicit simulator action after reconciliation. No calendar date or claim-opening schedule is invented.
- The three Term claims are individually recorded after distribution starts; each buyer may claim each Term only once.
- The simulator does not measure the real-world 12-month period; that period must be defined from the formally approved distribution-start event in the final legal/contract documents.

## Safety properties

- Synthetic buyer IDs only; wallet-shaped addresses are rejected.
- Payment methods are labels only.
- Status values explicitly say simulated and not paid.
- No HTTP/network calls, RPC, wallet libraries, private keys, payment provider, token transfer, or persistent storage.
- Simulated claims only update an in-memory ledger and do not transfer VOIN.
- Process exit clears all records.

## Limitations — do not infer production readiness

This simulator does not validate Solidity behavior, real payment settlement, price feeds, exchange rates, refunds, custody, legal compliance, buyer identity, on-chain token reserves, vesting contract funding, or the final claim schedule. It intentionally does not define calendar claim dates or staggered release conditions. It models only the agreed sequence: close, reconcile, start distribution, then record each Term claim. It does not enforce a calendar deadline or prove compliance with the 12-month maximum.

The current Solidity Presale/Vesting implementation and deployment/test scripts remain separate review blockers recorded in `docs/A_TO_D_REMEDIATION_REVIEW.md`. Do not connect this simulator to them or use it to accept funds.
