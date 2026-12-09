import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const source = await readFile(new URL("../security/worker.js", import.meta.url), "utf8");
const workerModule = await import(
  "data:text/javascript;base64," + Buffer.from(source).toString("base64")
);
const worker = workerModule.default;

const TOKEN = "0x1111111111111111111111111111111111111111";
const PRESALE = "0x2222222222222222222222222222222222222222";
const VESTING = "0x3333333333333333333333333333333333333333";
const TREASURY = "0x4444444444444444444444444444444444444444";

function env(overrides = {}) {
  return {
    VOIN_NETWORK: "BSC_TESTNET",
    VOIN_CHAIN_ID: "97",
    BSC_RPC_URL: "https://rpc.example",
    VOIN_CONTRACT_ADDRESS: TOKEN,
    REOWN_PROJECT_ID: "test-project",
    VOIN_TOKEN_ADDRESS: TOKEN,
    VOIN_PRESALE_CONTRACT: PRESALE,
    VOIN_VESTING_CONTRACT: VESTING,
    TREASURY_ADDRESS: TREASURY,
    ...overrides,
  };
}

function mockRpc({ code = "0x60016000", chainId = "0x61" } = {}) {
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (_url, init) => {
    const payload = JSON.parse(init.body);
    if (payload.method === "eth_chainId") {
      return new Response(JSON.stringify({ jsonrpc: "2.0", id: payload.id, result: chainId }));
    }
    if (payload.method === "eth_getCode") {
      return new Response(JSON.stringify({ jsonrpc: "2.0", id: payload.id, result: code }));
    }
    throw new Error("Unexpected RPC method: " + payload.method);
  };
  return () => { globalThis.fetch = originalFetch; };
}

test("presale config fails closed when contract addresses are missing", async () => {
  const restore = mockRpc();
  try {
    const response = await worker.fetch(
      new Request("https://voin.example/presale/config"),
      env({ VOIN_TOKEN_ADDRESS: "" }),
    );
    assert.equal(response.status, 503);
    assert.equal((await response.json()).status, "NOT_READY");
  } finally {
    restore();
  }
});

test("presale config requires deployed bytecode and never claims audit readiness", async () => {
  const restore = mockRpc();
  try {
    const response = await worker.fetch(
      new Request("https://voin.example/presale/config"),
      env(),
    );
    const body = await response.json();
    assert.equal(response.status, 200);
    assert.equal(body.status, "BYTECODE_PRESENT_NOT_AUDIT_VERIFIED");
    assert.equal(body.verification.source_match, "not_verified");
    assert.equal(body.verification.independent_audit, "not_verified");
  } finally {
    restore();
  }
});

test("presale config rejects addresses without deployed bytecode", async () => {
  const restore = mockRpc({ code: "0x" });
  try {
    const response = await worker.fetch(
      new Request("https://voin.example/presale/config"),
      env(),
    );
    assert.equal(response.status, 503);
    assert.equal((await response.json()).status, "NOT_READY");
  } finally {
    restore();
  }
});

test("API info does not infer live presale from Mainnet chain ID", async () => {
  const restore = mockRpc({ chainId: "0x38" });
  try {
    const response = await worker.fetch(
      new Request("https://voin.example/api/info"),
      env({ VOIN_NETWORK: "BSC_MAINNET", VOIN_CHAIN_ID: "56" }),
    );
    const body = await response.json();
    assert.equal(response.status, 200);
    assert.equal(body.web4_modules_status.mainnet_and_live_presale, "not_verified");
  } finally {
    restore();
  }
});
