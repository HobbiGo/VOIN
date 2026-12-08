# VOIN Multi-Chain Quote Flow — Design Review Only

**Status:** local/offline simulation specification. This is not a wallet integration, payment route, bridge integration, or authorization to accept funds.

## Agreed network model

- **Destination / project ledger:** BNB Smart Chain (BSC) remains the only modeled destination network for VOIN Presale accounting.
- **Possible source assets for design discussion:** BNB, USDT, and USDC on BSC; ETH on Ethereum; SOL on Solana; BTC on Bitcoin.
- Selecting an asset from another network does not make that asset directly payable to a BSC contract. A separately reviewed settlement provider/bridge architecture would be needed for any real cross-network settlement.
- Network fees and service/bridge fees are separate estimates. Actual fees can change and may be charged in different assets or by different parties. A quote must never promise that a displayed fee is final.
- The user may compare source-network costs, but a displayed quote is not proof that a payment happened.

## Quote calculation represented by the local simulator

The offline calculator accepts explicitly supplied illustrative inputs:
1. Asset symbol and source network.
2. Asset amount in integer base units.
3. Illustrative USD value per whole asset.
4. Current draft batch price (US$0.01–US$0.10 per VOIN).
5. Separate illustrative source-network and bridge/service fee estimates.

It calculates:

- gross illustrative USD value;
- estimated fees, shown separately;
- net illustrative USD value;
- estimated VOIN at the selected batch price.

All arithmetic uses integer base units. No live price feed is queried. The operator/tester must not describe illustrative values as market quotes.

Run:

```bash
node scripts/multichain-quote-simulator.js --self-test
```

## Critical separation of states

A future user interface should distinguish these states without ambiguity:

- **Quote only:** a calculation; no wallet connected, no order, no payment.
- **Payment submitted:** must not be shown unless a separately approved payment system returns verifiable evidence.
- **Settlement verified:** must not be shown until the relevant source-chain and destination-side settlement conditions are independently verified.
- **Buyer entitlement recorded:** must not be shown until the authoritative Presale ledger records the reconciled amount.

The local simulator implements only the first state. It explicitly reports:
- `paymentReceived: false`
- `settlementVerified: false`
- `buyerEntitlementCreated: false`
- `blockchainTransactionSent: false`

## Items that remain unresolved for any future real-world design

- Which independent provider, if any, would handle each source network.
- How BTC-origin value would be represented and settled into the BSC accounting flow.
- Who pays source-chain gas, destination-chain gas, bridge/service fees, and any refund/reversal costs.
- Price source, timestamp, slippage tolerance, quote expiry, decimal normalization, and volatility/depeg protections.
- How failed, delayed, partial, duplicated, reversed, or refunded settlement is handled.
- Legal, custody, consumer-protection, security, and independent audit review.

These questions must be resolved by qualified adults and independent legal/security professionals before any real financial activity. Do not connect this offline calculator to a wallet, RPC, bridge, payment provider, production API, or token contract.
