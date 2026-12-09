# VOIN Presale Purchase Reconciliation and Term Announcement

## 1. Wallet roles

- **Payer**: wallet that submits the purchase transaction and supplies BNB or approved ERC-20 payment.
- **Beneficiary**: wallet address recorded as the owner of the VOIN allocation in Vesting.
- **Treasury**: receives the purchase payment.
- **Vesting contract**: records beneficiary allocations and pays VOIN only when the beneficiary wallet calls the claim function for an unlocked Term.

The payer and beneficiary may be different. The contract records addresses, not the real-world identity of wallet owners. A blockchain address is pseudonymous; it does not establish who controls it.

## 2. Purchase event source of truth

Use the `TokensPurchasedFor` event as the canonical reconciliation record:

- `payer`
- `beneficiary`
- `paymentToken` (`address(0)` means BNB)
- `amountPaidRaw`
- `usdValue`
- `voinAmount`
- `batchId`
- `timestamp`

The legacy `TokensPurchased` event is also emitted for compatibility with older indexers. Its `buyer` field represents the transaction sender/payer. Do not treat that legacy field as the beneficiary when payer and beneficiary differ.

## 3. Reconciliation procedure

1. Select the exact Testnet Presale contract address and a fixed block range. Record the chain ID (BSC Testnet: 97), contract address, start/end block, and extraction timestamp.
2. Export every `TokensPurchasedFor` event in that range. Preserve transaction hash and log index alongside the event fields.
3. For each transaction, verify the receipt succeeded and compare the payment amount and asset with the actual on-chain transfer:
   - BNB: transaction value and the Treasury's receipt.
   - ERC-20: `Transfer` event and Treasury balance movement.
4. Recalculate the USD value using the configured feed and the oracle round data applicable to the transaction. Do not substitute a manually entered price.
5. Recalculate VOIN entitlement from `usdValue` and the batch price. Compare it with `voinAmount`.
6. Group by `beneficiary` and `batchId`. Compare totals against `walletSpentInBatchUsd`, `totalPurchasedVoinByWallet`, and Vesting's `schedules(beneficiary)` / `batchAllocationByWallet(beneficiary,batchId)`.
7. Check that aggregate batch sales do not exceed 15,600,000 VOIN per batch and total Vesting allocations do not exceed the 156,000,000 VOIN Presale pool.
8. Flag duplicate transaction/log records, failed receipts, missing payment transfers, amount mismatches, invalid beneficiary addresses, and any difference between event totals and Vesting records. Resolve all exceptions before publishing the final buyer allocation statement.
9. Produce a reconciliation report containing totals by batch, totals by beneficiary, totals by payment asset, exceptions and their resolutions, and the final aggregate VOIN entitlement. Keep the report and raw event export with the deployment records.

## 4. Beneficiary address handling

- Validate the beneficiary as a non-zero EVM address before submitting a purchase.
- Show the full checksummed beneficiary address to the payer for confirmation before wallet approval.
- Warn that a successful on-chain purchase cannot simply be redirected by the operator. A typo may assign the allocation to an address the intended investor cannot control.
- Do not claim that the contract verifies a beneficiary's legal identity or wallet ownership. It does not.
- Do not publish personal identity data in the reconciliation report or on-chain metadata.

## 5. Three-Term schedule announcement and lock

Do not configure the Vesting schedule until Presale is closed, reconciliation is complete, exceptions are resolved, and the final notice is approved.

The public notice must state:
- Presale close and reconciliation completion reference;
- official distribution start date/time in UTC;
- Term 1 claim date/time (40%);
- Term 2 claim date/time (30%);
- Term 3 claim date/time (30%);
- the maximum completion window of 365 days from the official distribution start;
- the beneficiary claim process and the BSC network/contract addresses.

The 40/30/30 percentages are fixed. Term 1 opens at the official distribution start. Term 2 and Term 3 dates must be strictly later than the preceding Term and must be no later than 365 days after distribution starts. The contract accepts the schedule only once. After it is configured, it cannot be changed and new allocations are blocked.

Before the one-time Testnet configuration transaction:
1. Compare the exact UTC timestamps in the approved notice with the proposed contract arguments.
2. Independently verify the Vesting contract address, owner wallet, token balance (at least the full allocation), Presale close, and final allocation totals.
3. Simulate the call and inspect all four timestamps.
4. Obtain explicit owner approval for the exact timestamps and transaction.
5. After confirmation, verify the `TermScheduleConfigured` event and read back all schedule values.

**Do not invent or preselect calendar dates.** Dates remain pending until the reconciliation and formal announcement are complete.