#!/usr/bin/env node
"use strict";

/**
 * VOIN multi-chain quote calculator — LOCAL / OFFLINE SIMULATION ONLY.
 *
 * BSC is the modeled destination ledger. ETH, SOL, and BTC are source-asset
 * examples only. This module does not connect wallets, query market prices,
 * bridge assets, accept payments, verify settlement, or transfer tokens.
 *
 * All asset prices and fee estimates are explicit illustrative inputs.
 * A quote is NOT an order, payment, purchase, or buyer entitlement.
 */

const assert = require("node:assert/strict");

const ASSETS = Object.freeze({
  BNB:  { network: "BSC",     decimals: 18 },
  USDT: { network: "BSC",     decimals: 18 },
  USDC: { network: "BSC",     decimals: 18 },
  ETH:  { network: "Ethereum",decimals: 18 },
  SOL:  { network: "Solana",  decimals: 9 },
  BTC:  { network: "Bitcoin", decimals: 8 },
});

const ONE_VOIN = 10n ** 18n;
const BSC_DESTINATION = "BSC";

function quoteAssetToVoin({
  asset,
  amountBaseUnits,
  illustrativeAssetPriceUsdCents,
  batchPriceUsdCentsPerVoin,
  estimatedSourceNetworkFeeUsdCents = 0,
  estimatedBridgeOrServiceFeeUsdCents = 0,
}) {
  const symbol = String(asset || "").toUpperCase();
  const definition = ASSETS[symbol];
  if (!definition) throw new Error("Aset simulasi tidak didukung.");
  if (typeof amountBaseUnits !== "string" || !/^\d+$/.test(amountBaseUnits)) {
    throw new Error("Jumlah aset harus berupa integer base-unit dalam bentuk string.");
  }
  if (BigInt(amountBaseUnits) <= 0n) throw new Error("Jumlah aset harus lebih besar dari nol.");
  if (!Number.isSafeInteger(illustrativeAssetPriceUsdCents) || illustrativeAssetPriceUsdCents <= 0) {
    throw new Error("Harga ilustratif aset harus berupa bilangan bulat positif dalam sen USD.");
  }
  if (!Number.isSafeInteger(batchPriceUsdCentsPerVoin)
      || batchPriceUsdCentsPerVoin < 1 || batchPriceUsdCentsPerVoin > 10) {
    throw new Error("Harga batch harus 1 sampai 10 sen USD per VOIN.");
  }
  for (const fee of [estimatedSourceNetworkFeeUsdCents, estimatedBridgeOrServiceFeeUsdCents]) {
    if (!Number.isSafeInteger(fee) || fee < 0) {
      throw new Error("Estimasi biaya harus berupa bilangan bulat sen USD dan tidak negatif.");
    }
  }

  const grossUsdCents = (
    BigInt(amountBaseUnits) * BigInt(illustrativeAssetPriceUsdCents)
  ) / (10n ** BigInt(definition.decimals));
  const feeCents = BigInt(estimatedSourceNetworkFeeUsdCents)
    + BigInt(estimatedBridgeOrServiceFeeUsdCents);
  if (grossUsdCents <= feeCents) {
    throw new Error("Estimasi biaya sama dengan atau melebihi nilai aset.");
  }

  const netUsdCents = grossUsdCents - feeCents;
  const estimatedVoinBaseUnits = (
    netUsdCents * ONE_VOIN
  ) / BigInt(batchPriceUsdCentsPerVoin);

  return Object.freeze({
    mode: "LOCAL_QUOTE_ONLY_NOT_A_PURCHASE",
    sourceAsset: symbol,
    sourceNetwork: definition.network,
    destinationNetwork: BSC_DESTINATION,
    amountBaseUnits,
    assetDecimals: definition.decimals,
    illustrativeAssetPriceUsdCents,
    grossUsdCents: grossUsdCents.toString(),
    estimatedSourceNetworkFeeUsdCents,
    estimatedBridgeOrServiceFeeUsdCents,
    totalEstimatedFeesUsdCents: feeCents.toString(),
    estimatedNetValueUsdCents: netUsdCents.toString(),
    batchPriceUsdCentsPerVoin,
    estimatedVoinBaseUnits: estimatedVoinBaseUnits.toString(),
    paymentReceived: false,
    settlementVerified: false,
    buyerEntitlementCreated: false,
    blockchainTransactionSent: false,
  });
}

function runSelfTests() {
  // 1 ETH at an illustrative US$2,500.00; illustrative fees total US$20.00.
  const eth = quoteAssetToVoin({
    asset: "ETH",
    amountBaseUnits: "1000000000000000000",
    illustrativeAssetPriceUsdCents: 250000,
    batchPriceUsdCentsPerVoin: 1,
    estimatedSourceNetworkFeeUsdCents: 1200,
    estimatedBridgeOrServiceFeeUsdCents: 800,
  });
  assert.equal(eth.sourceNetwork, "Ethereum");
  assert.equal(eth.destinationNetwork, "BSC");
  assert.equal(eth.grossUsdCents, "250000");
  assert.equal(eth.estimatedNetValueUsdCents, "248000");
  assert.equal(eth.estimatedVoinBaseUnits, (248000n * ONE_VOIN).toString());
  assert.equal(eth.paymentReceived, false);
  assert.equal(eth.buyerEntitlementCreated, false);

  // 1 SOL at illustrative US$150.00, BSC destination remains unchanged.
  const sol = quoteAssetToVoin({
    asset: "SOL",
    amountBaseUnits: "1000000000",
    illustrativeAssetPriceUsdCents: 15000,
    batchPriceUsdCentsPerVoin: 2,
    estimatedSourceNetworkFeeUsdCents: 10,
  });
  assert.equal(sol.sourceNetwork, "Solana");
  assert.equal(sol.destinationNetwork, "BSC");
  assert.equal(sol.estimatedNetValueUsdCents, "14990");
  assert.equal(sol.estimatedVoinBaseUnits, (7495n * ONE_VOIN).toString());

  // 0.01 BTC at illustrative US$90,000.00.
  const btc = quoteAssetToVoin({
    asset: "BTC",
    amountBaseUnits: "1000000",
    illustrativeAssetPriceUsdCents: 9000000,
    batchPriceUsdCentsPerVoin: 10,
  });
  assert.equal(btc.sourceNetwork, "Bitcoin");
  assert.equal(btc.grossUsdCents, "90000");
  assert.equal(btc.estimatedVoinBaseUnits, (9000n * ONE_VOIN).toString());

  assert.throws(() => quoteAssetToVoin({
    asset: "DOGE", amountBaseUnits: "1", illustrativeAssetPriceUsdCents: 100,
    batchPriceUsdCentsPerVoin: 1,
  }), /tidak didukung/);
  assert.throws(() => quoteAssetToVoin({
    asset: "ETH", amountBaseUnits: "1.5", illustrativeAssetPriceUsdCents: 100,
    batchPriceUsdCentsPerVoin: 1,
  }), /integer base-unit/);
  assert.throws(() => quoteAssetToVoin({
    asset: "ETH", amountBaseUnits: "1000000000000000000",
    illustrativeAssetPriceUsdCents: 100, batchPriceUsdCentsPerVoin: 1,
    estimatedSourceNetworkFeeUsdCents: 101,
  }), /melebihi/);

  console.log("PASS: ETH, SOL, and BTC quote arithmetic to BSC destination.");
  console.log("PASS: fee estimates, batch pricing, integer precision, and invalid inputs.");
  console.log("PASS: quotes never record payment, settlement, entitlement, or blockchain activity.");
}

if (require.main === module) {
  if (process.argv[2] === "--self-test") runSelfTests();
  else {
    console.log("VOIN multi-chain quote calculator — offline simulation only");
    console.log("Run: node scripts/multichain-quote-simulator.js --self-test");
  }
}

module.exports = { ASSETS, quoteAssetToVoin };
