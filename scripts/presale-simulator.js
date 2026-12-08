#!/usr/bin/env node
"use strict";

/**
 * VOIN Presale Simulator — LOCAL / IN-MEMORY ONLY
 *
 * This file is deliberately NOT a payment processor or blockchain client.
 * It has no wallet, RPC, signing, token-transfer, payment-provider, or network code.
 * All buyer IDs and payment references are synthetic. Data disappears when the
 * process exits. Never connect this simulator to real funds or production systems.
 *
 * Run:
 *   node scripts/presale-simulator.js --self-test
 *   node scripts/presale-simulator.js --demo
 */

const assert = require("node:assert/strict");

const ONE_VOIN = 10n ** 18n;
const DEFAULTS = Object.freeze({
  totalSupplyVoin: 260_000_000n,
  presaleAllocationVoin: 156_000_000n,
  batchCount: 10,
  batchAllocationVoin: 15_600_000n,
  minPurchaseUsdCents: 2_500, // US$25.00
  maxPerBuyerPerBatchUsdCents: 1_000_000, // US$10,000.00
  termPercentages: [40, 30, 30],
});

class PresaleSimulator {
  constructor() {
    this.batches = Array.from({ length: DEFAULTS.batchCount }, (_, index) => ({
      id: index + 1,
      priceUsdCentsPerVoin: index + 1,
      quotaBaseUnits: DEFAULTS.batchAllocationVoin * ONE_VOIN,
      soldBaseUnits: 0n,
      active: index === 0,
    }));
    this.currentBatchIndex = 0;
    this.walletSpend = new Map();
    this.buyerEntitlements = new Map();
    this.orders = [];
    this.claimLedger = new Map();
    this.presaleFinalized = false;
    this.reconciliation = null;
    this.distributionStarted = false;
    this.nextOrderNumber = 1;
  }

  recordSimulatedPurchase({ buyerId, paymentMethod, usdCents }) {
    if (this.presaleFinalized) {
      throw new Error("Presale simulasi sudah ditutup dan direkonsiliasi.");
    }
    if (typeof buyerId !== "string" || !/^SIM-BUYER-[A-Z0-9_-]{1,40}$/.test(buyerId)) {
      throw new Error("Gunakan ID pembeli fiktif dengan format SIM-BUYER-...");
    }
    if (!["BNB", "USDT", "USDC"].includes(paymentMethod)) {
      throw new Error("Metode hanya label simulasi: BNB, USDT, atau USDC.");
    }
    if (!Number.isSafeInteger(usdCents) || usdCents < DEFAULTS.minPurchaseUsdCents) {
      throw new Error("Nilai simulasi minimum adalah US$25.00.");
    }
    if (this.currentBatchIndex >= this.batches.length) {
      throw new Error("Semua kuota batch simulasi telah habis.");
    }

    const batch = this.batches[this.currentBatchIndex];
    const spendKey = buyerId + ":" + batch.id;
    const alreadySpent = this.walletSpend.get(spendKey) || 0;
    if (alreadySpent + usdCents > DEFAULTS.maxPerBuyerPerBatchUsdCents) {
      throw new Error("Batas simulasi per pembeli per batch adalah US$10,000.00.");
    }

    // Integer-only arithmetic: price is expressed in USD cents per VOIN.
    const usdCentsBig = BigInt(usdCents);
    const tokenBaseUnits = (usdCentsBig * ONE_VOIN) / BigInt(batch.priceUsdCentsPerVoin);
    if (tokenBaseUnits <= 0n) throw new Error("Jumlah VOIN simulasi tidak valid.");
    if (batch.soldBaseUnits + tokenBaseUnits > batch.quotaBaseUnits) {
      throw new Error("Pembelian melewati sisa kuota batch; simulasi tidak memecah order otomatis.");
    }

    batch.soldBaseUnits += tokenBaseUnits;
    this.walletSpend.set(spendKey, alreadySpent + usdCents);
    this.buyerEntitlements.set(
      buyerId,
      (this.buyerEntitlements.get(buyerId) || 0n) + tokenBaseUnits
    );

    const order = Object.freeze({
      reference: "SIM-ORDER-" + String(this.nextOrderNumber++).padStart(6, "0"),
      buyerId,
      paymentMethod,
      usdCents,
      batchId: batch.id,
      voinBaseUnits: tokenBaseUnits,
      status: "SIMULATED_ONLY_NOT_PAID",
    });
    this.orders.push(order);

    if (batch.soldBaseUnits === batch.quotaBaseUnits) {
      batch.active = false;
      this.currentBatchIndex += 1;
      if (this.currentBatchIndex < this.batches.length) {
        this.batches[this.currentBatchIndex].active = true;
      }
    }
    return order;
  }

  finalizePresale() {
    if (this.presaleFinalized) throw new Error("Presale simulasi sudah difinalisasi.");

    const orderTotal = this.orders.reduce((sum, order) => sum + order.voinBaseUnits, 0n);
    const buyerTotal = [...this.buyerEntitlements.values()].reduce((sum, amount) => sum + amount, 0n);
    const batchTotal = this.batches.reduce((sum, batch) => sum + batch.soldBaseUnits, 0n);
    if (orderTotal !== buyerTotal || buyerTotal !== batchTotal) {
      throw new Error("Rekonsiliasi gagal: total order, buyer, dan batch tidak sama.");
    }

    this.presaleFinalized = true;
    this.reconciliation = Object.freeze({
      orderCount: this.orders.length,
      reconciledVoinBaseUnits: buyerTotal,
      status: "SIMULATED_CLOSED_AND_RECONCILED",
    });
    return this.reconciliation;
  }

  startDistribution() {
    if (!this.presaleFinalized || !this.reconciliation) {
      throw new Error("Distribusi simulasi hanya dapat dimulai setelah Presale ditutup dan direkonsiliasi.");
    }
    if (this.distributionStarted) throw new Error("Distribusi simulasi sudah dimulai.");
    this.distributionStarted = true;
    return { status: "SIMULATED_DISTRIBUTION_STARTED" };
  }

  getBuyerTermAmounts(buyerId) {
    const total = this.buyerEntitlements.get(buyerId) || 0n;
    const term1 = (total * 40n) / 100n;
    const term2 = (total * 30n) / 100n;
    const term3 = total - term1 - term2; // remainder preserves exact total
    return { total, terms: [term1, term2, term3] };
  }

  simulateClaim(buyerId, termNumber) {
    if (!this.presaleFinalized || !this.reconciliation || !this.distributionStarted) {
      throw new Error("Claim simulasi hanya dapat dilakukan setelah Presale ditutup, direkonsiliasi, dan distribusi dimulai.");
    }
    if (!Number.isInteger(termNumber) || termNumber < 1 || termNumber > 3) {
      throw new Error("Term harus 1, 2, atau 3.");
    }
    if (!this.buyerEntitlements.has(buyerId)) {
      throw new Error("Pembeli simulasi tidak ditemukan.");
    }
    const key = buyerId + ":TERM-" + termNumber;
    if (this.claimLedger.has(key)) throw new Error("Term ini sudah diklaim dalam simulasi.");
    const allocation = this.getBuyerTermAmounts(buyerId).terms[termNumber - 1];
    this.claimLedger.set(key, allocation);
    return {
      buyerId,
      term: termNumber,
      voinBaseUnits: allocation,
      status: "SIMULATED_CLAIM_ONLY_NO_TOKEN_TRANSFER",
    };
  }

  summary() {
    const sold = this.batches.reduce((sum, batch) => sum + batch.soldBaseUnits, 0n);
    return {
      mode: "LOCAL_SIMULATION_ONLY",
      presaleFinalized: this.presaleFinalized,
      reconciliationStatus: this.reconciliation ? this.reconciliation.status : "NOT_FINALIZED",
      distributionStarted: this.distributionStarted,
      orderCount: this.orders.length,
      currentBatch: this.currentBatchIndex < this.batches.length
        ? this.batches[this.currentBatchIndex].id
        : null,
      soldVoin: formatVoin(sold),
      remainingPresaleVoin: formatVoin(
        DEFAULTS.presaleAllocationVoin * ONE_VOIN - sold
      ),
      paymentReceived: false,
      blockchainTransactionsSent: false,
    };
  }
}

function formatVoin(baseUnits) {
  const whole = baseUnits / ONE_VOIN;
  const fraction = (baseUnits % ONE_VOIN).toString().padStart(18, "0").replace(/0+$/, "");
  return fraction ? whole.toString() + "." + fraction : whole.toString();
}

function runSelfTests() {
  const sim = new PresaleSimulator();

  const order = sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-ALPHA",
    paymentMethod: "USDT",
    usdCents: 5_000,
  });
  assert.equal(order.status, "SIMULATED_ONLY_NOT_PAID");
  assert.equal(formatVoin(order.voinBaseUnits), "5000");
  assert.equal(order.batchId, 1);

  assert.throws(() => sim.simulateClaim("SIM-BUYER-ALPHA", 1), /setelah Presale ditutup/);
  assert.throws(() => sim.recordSimulatedPurchase({
    buyerId: "0x1234567890123456789012345678901234567890",
    paymentMethod: "BNB",
    usdCents: 2_500,
  }), /ID pembeli fiktif/);
  assert.throws(() => sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-BETA",
    paymentMethod: "BNB",
    usdCents: 2_499,
  }), /minimum/);

  // Per-buyer cap is enforced independently for each batch.
  assert.throws(() => sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-ALPHA",
    paymentMethod: "BNB",
    usdCents: 995_100,
  }), /Batas simulasi/);

  const { total, terms } = sim.getBuyerTermAmounts("SIM-BUYER-ALPHA");
  assert.equal(terms.reduce((sum, amount) => sum + amount, 0n), total);
  assert.deepEqual(terms.map(formatVoin), ["2000", "1500", "1500"]);

  const reconciliation = sim.finalizePresale();
  assert.equal(reconciliation.status, "SIMULATED_CLOSED_AND_RECONCILED");
  assert.equal(formatVoin(reconciliation.reconciledVoinBaseUnits), "5000");
  assert.throws(() => sim.simulateClaim("SIM-BUYER-ALPHA", 1), /distribusi dimulai/);
  assert.equal(sim.startDistribution().status, "SIMULATED_DISTRIBUTION_STARTED");
  assert.throws(() => sim.startDistribution(), /sudah dimulai/);
  assert.throws(() => sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-GAMMA", paymentMethod: "BNB", usdCents: 2_500,
  }), /sudah ditutup/);

  assert.equal(sim.simulateClaim("SIM-BUYER-ALPHA", 1).status,
    "SIMULATED_CLAIM_ONLY_NO_TOKEN_TRANSFER");
  assert.throws(() => sim.simulateClaim("SIM-BUYER-ALPHA", 1), /sudah diklaim/);
  assert.equal(formatVoin(sim.simulateClaim("SIM-BUYER-ALPHA", 2).voinBaseUnits), "1500");
  assert.equal(formatVoin(sim.simulateClaim("SIM-BUYER-ALPHA", 3).voinBaseUnits), "1500");

  console.log("PASS: purchase calculation, batch pricing, 40/30/30 split,");
  console.log("      close/reconciliation gate, post-close purchase guard, duplicate claims,");
  console.log("      synthetic buyer IDs, and purchase limits.");
  console.log("PASS: no wallet, network, payment, or blockchain integration exists.");
}

function runDemo() {
  const sim = new PresaleSimulator();
  sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-ALPHA",
    paymentMethod: "BNB",
    usdCents: 5_000,
  });
  sim.recordSimulatedPurchase({
    buyerId: "SIM-BUYER-BETA",
    paymentMethod: "USDC",
    usdCents: 10_000,
  });
  sim.finalizePresale();
  sim.startDistribution();

  console.log("=== VOIN LOCAL PRESALE SIMULATION ===");
  console.log(JSON.stringify(sim.summary(), null, 2));
  for (const buyerId of ["SIM-BUYER-ALPHA", "SIM-BUYER-BETA"]) {
    const result = sim.getBuyerTermAmounts(buyerId);
    console.log("\n" + buyerId);
    console.log("Total VOIN (simulated):", formatVoin(result.total));
    console.log("Term 1 / 40%:", formatVoin(result.terms[0]));
    console.log("Term 2 / 30%:", formatVoin(result.terms[1]));
    console.log("Term 3 / 30%:", formatVoin(result.terms[2]));
  }
  console.log("\nIMPORTANT: no money was received and no token was transferred.");
}

if (require.main === module) {
  const mode = process.argv[2];
  if (mode === "--self-test") runSelfTests();
  else if (mode === "--demo") runDemo();
  else {
    console.log("VOIN Presale Simulator — local/in-memory only");
    console.log("Usage: node scripts/presale-simulator.js --self-test");
    console.log("   or: node scripts/presale-simulator.js --demo");
  }
}

module.exports = { PresaleSimulator, formatVoin, DEFAULTS };
