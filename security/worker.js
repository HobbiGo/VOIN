// VOIN Cloudflare Worker — explicit BSC network selection only.

const PLANNED_MAX_SUPPLY = 260_000_000;
const MAINNET_EXPLORER_BASE = "https://bscscan.com";
const TESTNET_EXPLORER_BASE = "https://testnet.bscscan.com";

const PRESALE_PUBLIC_CONFIG = {
  treasuryAddress: "0xAEb22359588A50e6F746004E66418Eb2c978dAA2",
  schedule: {
    startTimestampUtc: 1796083200,
    endTimestampUtc: 1861919999,
    startLabel: "1 Desember 2026",
    endLabel: "31 Desember 2028",
  },
  limitsUsd: {
    minPurchaseUsd: 25,
    maxPurchaseUsdPerWalletPerBatch: 10000,
    totalBatches: 10,
    batchVoinAllocation: "15600000",
    totalPresaleVoinAllocation: "156000000",
  },
  supportedChains: {
    bscMainnet: { chainId: 56, chainIdHex: "0x38", name: "BNB Smart Chain", explorerUrl: "https://bscscan.com" },
    bscTestnet: { chainId: 97, chainIdHex: "0x61", name: "BNB Smart Chain Testnet", explorerUrl: "https://testnet.bscscan.com" },
  },
};

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function resolveChainId(env) {
  const network = String(env?.VOIN_NETWORK || "").trim().toUpperCase();
  const expected = network === "BSC_TESTNET" || network === "TESTNET"
    ? 97
    : network === "BSC_MAINNET" || network === "MAINNET"
      ? 56
      : null;
  if (expected === null) return null;

  const raw = env?.EXPECTED_CHAIN_ID ?? env?.VOIN_CHAIN_ID;
  if (raw === undefined || raw === null || String(raw).trim() === "") return expected;
  const configured = Number(raw);
  return Number.isInteger(configured) && configured === expected ? expected : null;
}

function resolveRpcUrl(env, chainId) {
  const configured = String(env?.BSC_RPC_URL || env?.VOIN_RPC_URL || "").trim();
  if (configured && !/^https?:\/\//i.test(configured)) return null;
  if (configured) return configured;
  return chainId === 97
    ? "https://data-seed-prebsc-1-s1.binance.org:8545/"
    : "https://bsc-dataseed.binance.org/";
}

async function rpcMatchesChain(rpcUrl, expectedChainId) {
  try {
    const response = await fetch(rpcUrl, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        method: "eth_chainId",
        params: [],
        id: 1,
      }),
    });
    if (!response.ok) return false;
    const payload = await response.json();
    if (payload?.error || !/^0x[0-9a-f]+$/i.test(String(payload?.result || ""))) {
      return false;
    }
    return Number.parseInt(payload.result, 16) === expectedChainId;
  } catch {
    return false;
  }
}

function resolveContractAddress(env) {
  const candidate = String(env?.VOIN_CONTRACT_ADDRESS || "").trim();
  return /^0x[0-9a-fA-F]{40}$/.test(candidate) && !/^0x0{40}$/i.test(candidate)
    ? candidate
    : null;
}

function getNetworkLabel(chainId) {
  if (chainId === 56) return "BSC Mainnet";
  if (chainId === 97) return "BSC Testnet";
  return `EVM Chain ${chainId}`;
}

function getExplorerUrl(chainId, contractAddress) {
  const base = chainId === 97 ? TESTNET_EXPLORER_BASE : MAINNET_EXPLORER_BASE;
  return `${base}/address/${contractAddress}`;
}

function jsonResponse(data, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(data, null, 2), {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
      ...extraHeaders,
    },
  });
}

function isNonZeroAddress(value) {
  return typeof value === "string"
    && /^0x[0-9a-fA-F]{40}$/.test(value.trim())
    && !/^0x0{40}$/i.test(value.trim());
}

async function getDeployedBytecode(rpcUrl, address) {
  if (!isNonZeroAddress(address)) return false;
  try {
    const response = await fetch(rpcUrl, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        method: "eth_getCode",
        params: [address.trim(), "latest"],
        id: 2,
      }),
    });
    if (!response.ok) return false;
    const payload = await response.json();
    return !payload?.error
      && typeof payload?.result === "string"
      && /^0x[0-9a-fA-F]+$/.test(payload.result)
      && !/^0x0*$/i.test(payload.result);
  } catch {
    return false;
  }
}

async function inspectPresaleDeployment(env, rpcUrl) {
  const token = String(env?.VOIN_TOKEN_ADDRESS || "").trim();
  const presale = String(env?.VOIN_PRESALE_CONTRACT || "").trim();
  const vesting = String(env?.VOIN_VESTING_CONTRACT || "").trim();
  const treasury = String(env?.TREASURY_ADDRESS || "").trim();

  if (![token, presale, vesting, treasury].every(isNonZeroAddress)) {
    return { ready: false, reason: "Token, Presale, Vesting, dan Treasury addresses wajib valid dan non-zero." };
  }

  const [tokenCode, presaleCode, vestingCode] = await Promise.all([
    getDeployedBytecode(rpcUrl, token),
    getDeployedBytecode(rpcUrl, presale),
    getDeployedBytecode(rpcUrl, vesting),
  ]);
  if (!tokenCode || !presaleCode || !vestingCode) {
    return {
      ready: false,
      reason: "Bytecode Token, Presale, dan Vesting harus tersedia pada jaringan yang dipilih.",
    };
  }
  return {
    ready: true,
    addresses: { voinToken: token, voinPresale: presale, voinVesting: vesting, treasury },
  };
}

async function handlePresaleConfig(env) {
  const chainId = resolveChainId(env);
  const rpcUrl = chainId === null ? null : resolveRpcUrl(env, chainId);
  if (chainId === null || rpcUrl === null || !(await rpcMatchesChain(rpcUrl, chainId))) {
    return jsonResponse({
      status: "MISCONFIGURED",
      message: "Presale config unavailable: explicitly select BSC_TESTNET or BSC_MAINNET and provide a matching RPC/Chain ID.",
    }, 503, { "Access-Control-Allow-Origin": "*" });
  }

  const deployment = await inspectPresaleDeployment(env, rpcUrl);
  if (!deployment.ready) {
    return jsonResponse({
      status: "NOT_READY",
      message: deployment.reason,
      network: { chain_id: chainId, name: getNetworkLabel(chainId) },
    }, 503, { "Access-Control-Allow-Origin": "*" });
  }

  return jsonResponse({
    status: "BYTECODE_PRESENT_NOT_AUDIT_VERIFIED",
    presale: {
      ...PRESALE_PUBLIC_CONFIG,
      treasuryAddress: deployment.addresses.treasury,
      contracts: {
        voinToken: deployment.addresses.voinToken,
        voinPresale: deployment.addresses.voinPresale,
        voinVesting: deployment.addresses.voinVesting,
      },
    },
    verification: {
      chain_id: chainId,
      bytecode_present: true,
      source_match: "not_verified",
      independent_audit: "not_verified",
    },
  }, 200, { "Access-Control-Allow-Origin": "*" });
}

async function handleApi(request, env, url) {
  const path = url.pathname;
  const chainId = resolveChainId(env);
  const contractAddress = resolveContractAddress(env);
  if (chainId === null || contractAddress === null) {
    return jsonResponse({
      ok: false,
      error: "Network configuration invalid. Set VOIN_NETWORK explicitly, matching VOIN_CHAIN_ID, and a valid VOIN_CONTRACT_ADDRESS.",
    }, 503);
  }
  const networkName = getNetworkLabel(chainId);
  const rpcUrl = resolveRpcUrl(env, chainId);
  if (!rpcUrl || !(await rpcMatchesChain(rpcUrl, chainId))) {
    return jsonResponse({
      ok: false,
      error: "Configured RPC endpoint does not report the selected VOIN network Chain ID.",
    }, 503);
  }
  if (!(await getDeployedBytecode(rpcUrl, contractAddress))) {
    return jsonResponse({
      ok: false,
      error: "VOIN_CONTRACT_ADDRESS has no deployed bytecode on the selected network.",
    }, 503);
  }

  if (path === "/api/health") {
    return jsonResponse({
      ok: true,
      service: "voin-worker",
      mode: env.VOIN_NETWORK,
      chain_id: chainId,
      timestamp: new Date().toISOString(),
    });
  }

  if (path === "/api/info") {
    return jsonResponse({
      project: "VOIN",
      symbol: "$VOIN",
      planned_max_supply: PLANNED_MAX_SUPPLY,
      active_wallet_network: {
        name: networkName,
        chain_id: chainId,
        contract_address: contractAddress,
        explorer: getExplorerUrl(chainId, contractAddress),
      },
      custom_l1_reference: {
        network_name: "VOIN Mainnet (Genesis Config)",
        chain_id: 260,
        status: "prototype-in-development",
      },
      web4_modules_status: {
        core_and_hybrid_pqc_node: "experimental / prototype",
        ai_engine: "planned / research",
        mainnet_and_live_presale: "not_verified",
        contract_bytecode: "present",
        source_match: "not_verified",
      },
      disclaimer:
        "Verify the selected network, Chain ID, and contract address before interacting.",
    });
  }

  // Endpoint untuk menghubungkan status node P2P jika NODE_API_URL diset di env
  if (path === "/api/node-status") {
    if (!env.NODE_API_URL) {
      return jsonResponse(
        {
          error: "NODE_API_URL belum dikonfigurasi pada Worker environment.",
        },
        503
      );
    }
    return proxyNodeStatus(env.NODE_API_URL);
  }

  return jsonResponse(
    {
      error: "Endpoint API tidak ditemukan.",
      available_endpoints: ["/api/health", "/api/info", "/api/node-status"],
    },
    404
  );
}

async function proxyNodeStatus(nodeBaseUrl) {
  const cleanBase = nodeBaseUrl.replace(/\/+$/, "");
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 4000);

  try {
    const res = await fetch(`${cleanBase}/info`, {
      method: "GET",
      signal: controller.signal,
      headers: { Accept: "application/json" },
    });
    const text = await res.text();
    return new Response(text, {
      status: res.status,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "no-store",
      },
    });
  } catch (err) {
    return jsonResponse(
      {
        error: "Gagal menghubungi VOIN node.",
        detail: err?.name === "AbortError" ? "Timeout" : String(err?.message || err),
      },
      502
    );
  } finally {
    clearTimeout(timeout);
  }
}

function renderHtml(projectId, contractAddress, chainId, rpcUrl) {
  const networkName = getNetworkLabel(chainId);
  const explorerUrl = getExplorerUrl(chainId, contractAddress);
  const safeProjectId = escapeHtml(projectId);
  const safeContract = escapeHtml(contractAddress);
  const safeExplorerUrl = escapeHtml(explorerUrl);
  const safeNetworkName = escapeHtml(networkName);

  return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>VOIN — ${safeNetworkName} &amp; Web4 Gateway</title>
  <style>
    :root {
      --bg: #050d1b;
      --card: #0c1f3a;
      --line: rgba(132, 177, 231, 0.22);
      --text: #f3f7ff;
      --muted: #9eb3cc;
      --gold: #efd18b;
      --cyan: #2de2f2;
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
      background: radial-gradient(circle at 80% 10%, #12315c 0%, var(--bg) 45%);
      color: var(--text);
      line-height: 1.6;
    }
    .wrap { max-width: 1040px; margin: 0 auto; padding: 32px 20px 64px; }
    .top {
      display: flex; justify-content: space-between; align-items: center;
      gap: 12px; flex-wrap: wrap; padding-bottom: 20px; border-bottom: 1px solid var(--line);
    }
    .brand { font-weight: 800; letter-spacing: 2px; color: var(--gold); font-size: 20px; }
    .badge {
      font-size: 12px; padding: 6px 12px; border-radius: 999px;
      border: 1px solid rgba(45, 226, 242, 0.45); color: var(--cyan); background: rgba(45, 226, 242, 0.08);
    }
    h1 { font-size: clamp(32px, 5vw, 52px); line-height: 1.1; margin: 28px 0 12px; }
    h1 span { color: var(--gold); }
    .lead { color: var(--muted); max-width: 680px; font-size: 17px; }
    .actions { display: flex; gap: 12px; flex-wrap: wrap; margin-top: 22px; }
    button, a.btn {
      border-radius: 10px; padding: 12px 18px; font-weight: 700; font-size: 14px;
      cursor: pointer; text-decoration: none; border: 1px solid transparent;
    }
    .btn-gold { background: linear-gradient(120deg, #c28e34, #ffe5a3, #d6ac54); color: #121826; }
    .btn-ghost { background: rgba(255,255,255,0.04); color: var(--text); border-color: var(--line); }
    .grid {
      display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
      gap: 16px; margin-top: 32px;
    }
    .card {
      background: var(--card); border: 1px solid var(--line); border-radius: 16px; padding: 20px;
    }
    .card h3 { margin: 0 0 8px; font-size: 17px; color: var(--gold); }
    .card p { margin: 0; color: var(--muted); font-size: 14px; }
    .status-box {
      margin-top: 24px; background: rgba(6, 16, 34, 0.85);
      border: 1px solid var(--line); border-radius: 14px; padding: 16px;
      font-family: ui-monospace, SFMono-Regular, Consolas, monospace; font-size: 13px; color: #bfe8ff;
      white-space: pre-wrap; word-break: break-word;
    }
    .warn {
      margin-top: 20px; padding: 14px 16px; border-radius: 12px;
      border: 1px solid rgba(239, 209, 139, 0.45); background: rgba(239, 209, 139, 0.08);
      color: #f6e2b3; font-size: 13px;
    }
  </style>
</head>
<body>
  <div class="wrap">
    <header class="top">
      <div class="brand">VOIN PROTOCOL</div>
      <div class="badge">${safeNetworkName.toUpperCase()} · CHAIN ${chainId}</div>
    </header>

    <main>
      <h1>Web3 Foundation to <span>Web4 Ecosystem</span></h1>
      <p class="lead">
        VOIN security &amp; gateway portal configured for ${safeNetworkName} (Chain ID ${chainId}),
        paired with EVM security verification, PQC research modules (ML-DSA), and staged Web4 tooling.
      </p>

      <div class="actions">
        <button class="btn btn-gold" id="btnConnect" type="button">Connect Wallet (${safeNetworkName})</button>
        <button class="btn btn-ghost" id="btnApiInfo" type="button">Check /api/info</button>
        <a class="btn btn-ghost" href="${safeExplorerUrl}" target="_blank" rel="noopener noreferrer">View Contract on BscScan ↗</a>
      </div>

      <div class="grid">
        <div class="card">
          <h3>01 / ${safeNetworkName} (Chain ${chainId})</h3>
          <p>Active EVM network configured on Chain ID ${chainId} with planned max supply of 260,000,000 VOIN.</p>
        </div>
        <div class="card">
          <h3>02 / Hybrid &amp; PQC Security</h3>
          <p>EVM signature verification alongside NIST FIPS 204 (ML-DSA) post-quantum modules.</p>
        </div>
        <div class="card">
          <h3>03 / Web4 &amp; AI Modules</h3>
          <p>Staged development for analytics, monitoring, and agent/workflow tooling.</p>
        </div>
      </div>

      <div class="status-box" id="output">Wallet status: Not connected.
Reown Project ID configured: ${safeProjectId ? "Yes" : "No"}
Network: ${safeNetworkName} (${chainId})
Contract: ${safeContract}</div>

      <div class="warn">
        <strong>Notice:</strong> Always verify the target chain (${safeNetworkName} · Chain ID ${chainId}) and contract address before signing or sending transactions.
      </div>
    </main>
  </div>

  <script type="module">
    const projectId = ${JSON.stringify(projectId)};
    const activeChainId = ${JSON.stringify(chainId)};
    const activeNetworkName = ${JSON.stringify(networkName)};
    const activeRpcUrl = ${JSON.stringify(rpcUrl)};
    const output = document.getElementById("output");
    const btnConnect = document.getElementById("btnConnect");
    const btnApiInfo = document.getElementById("btnApiInfo");

    function log(msg) {
      output.textContent = msg;
    }

    btnApiInfo.addEventListener("click", async () => {
      log("Fetching /api/info...");
      try {
        const res = await fetch("/api/info");
        const data = await res.json();
        log(JSON.stringify(data, null, 2));
      } catch (err) {
        log("Failed to fetch /api/info: " + err.message);
      }
    });

    let appKitModal = null;
    try {
      const [{ createAppKit }, { EthersAdapter }, networks] = await Promise.all([
        import("https://esm.sh/@reown/appkit@1.8.24?target=es2022"),
        import("https://esm.sh/@reown/appkit-adapter-ethers@1.8.24?target=es2022"),
        import("https://esm.sh/@reown/appkit@1.8.24/networks?target=es2022"),
      ]);

      const selectedTemplate = activeChainId === 97
        ? (networks.bscTestnet || {
            id: 97,
            name: "BNB Smart Chain Testnet",
            nativeCurrency: { name: "tBNB", symbol: "tBNB", decimals: 18 },
            blockExplorers: { default: { name: "BscScan Testnet", url: "https://testnet.bscscan.com" } },
          })
        : (networks.bsc || {
            id: 56,
            name: "BNB Smart Chain",
            nativeCurrency: { name: "BNB", symbol: "BNB", decimals: 18 },
            blockExplorers: { default: { name: "BscScan", url: "https://bscscan.com" } },
          });
      const selectedNetwork = {
        ...selectedTemplate,
        rpcUrls: { default: { http: [activeRpcUrl] }, public: { http: [activeRpcUrl] } },
      };

      appKitModal = createAppKit({
        adapters: [new EthersAdapter()],
        networks: [selectedNetwork],
        projectId,
        metadata: {
          name: "VOIN Protocol",
          description: "VOIN Security & Web4 Gateway on the explicitly selected BSC network",
          url: window.location.origin,
          icons: [],
        },
        features: { analytics: false, email: false, socials: false, swaps: false, onramp: false },
        themeMode: "dark",
      });

      appKitModal.subscribeAccount((acc) => {
        if (acc?.isConnected && acc?.address) {
          btnConnect.textContent = acc.address.slice(0, 6) + "..." + acc.address.slice(-4);
          log("Connected wallet: " + acc.address + "\\nNetwork: " + activeNetworkName + " (Chain ID " + activeChainId + ")");
        } else {
          btnConnect.textContent = "Connect Wallet (" + activeNetworkName + ")";
        }
      });
    } catch (err) {
      console.error("AppKit load error:", err);
      log("Wallet modal failed to load: " + err.message);
    }

    btnConnect.addEventListener("click", async () => {
      if (!appKitModal) {
        log("Wallet connector is not ready yet.");
        return;
      }
      await appKitModal.open({ view: "Connect", namespace: "eip155" });
    });
  </script>
</body>
</html>`;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);

    if (request.method === "OPTIONS") {
      return new Response(null, {
        status: 204,
        headers: {
          "Access-Control-Allow-Origin": "*",
          "Access-Control-Allow-Methods": "GET, HEAD, OPTIONS",
          "Access-Control-Allow-Headers": "Content-Type, Authorization, X-API-Token",
          "Cache-Control": "no-store",
        },
      });
    }

    if (url.pathname === "/presale/config") {
      if (request.method !== "GET") {
        return jsonResponse({ status: "METHOD_NOT_ALLOWED" }, 405, {
          "Access-Control-Allow-Origin": "*",
          "Allow": "GET, OPTIONS",
        });
      }
      return handlePresaleConfig(env);
    }

    if (url.pathname.startsWith("/api/")) {
      return handleApi(request, env, url);
    }

    if (!["GET", "HEAD"].includes(request.method)) {
      return new Response("Method not allowed", { status: 405 });
    }

    const projectId = env.REOWN_PROJECT_ID;
    if (!projectId) {
      return new Response(
        "Configuration error: REOWN_PROJECT_ID is not set in Cloudflare Secrets.",
        { status: 500 }
      );
    }

    const contractAddress = resolveContractAddress(env);
    const chainId = resolveChainId(env);
    const rpcUrl = chainId === null ? null : resolveRpcUrl(env, chainId);
    if (chainId === null || contractAddress === null || rpcUrl === null) {
      return new Response(
        "Configuration error: set VOIN_NETWORK explicitly (BSC_TESTNET or BSC_MAINNET), a matching VOIN_CHAIN_ID, and a valid VOIN_CONTRACT_ADDRESS.",
        { status: 503, headers: { "Cache-Control": "no-store" } }
      );
    }
    if (!(await rpcMatchesChain(rpcUrl, chainId))) {
      return new Response(
        "Configuration error: RPC endpoint Chain ID does not match the explicitly selected VOIN_NETWORK.",
        { status: 503, headers: { "Cache-Control": "no-store" } }
      );
    }
    const html = renderHtml(projectId, contractAddress, chainId, rpcUrl);

    return new Response(request.method === "HEAD" ? null : html, {
      headers: {
        "Content-Type": "text/html; charset=utf-8",
        "Cache-Control": "no-store",
        "X-Content-Type-Options": "nosniff",
      },
    });
  },
};
