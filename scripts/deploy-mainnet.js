const hre = require("hardhat");
const { VOIN_PRESALE_CONFIG } = require("../contract_config");

function requireValidAddress(value, label) {
  if (!value || !hre.ethers.isAddress(value)) {
    throw new Error(`STOP: ${label} wajib berisi alamat EVM yang valid.`);
  }
  return value.trim();
}

function parseMaxAge(rawValue, fallback = 3600) {
  const age = Number(rawValue || fallback);
  if (!Number.isSafeInteger(age) || age <= 0 || age > 86400) {
    throw new Error("STOP: ORACLE_MAX_AGE_SECONDS harus berupa bilangan bulat antara 1 dan 86400.");
  }
  return age;
}

async function main() {
  if (hre.network.name !== "bscMainnet") {
    throw new Error("STOP: script ini hanya diizinkan untuk jaringan bscMainnet.");
  }

  const network = await hre.ethers.provider.getNetwork();
  if (network.chainId !== 56n) {
    throw new Error(`STOP: chain ID harus 56, terdeteksi ${network.chainId}.`);
  }

  const signers = await hre.ethers.getSigners();
  if (!signers.length) {
    throw new Error("STOP: tidak ada signer aktif untuk bscMainnet. Periksa konfigurasi akun/key.");
  }
  const [deployer] = signers;

  const treasuryAddress = requireValidAddress(
    process.env.TREASURY_ADDRESS || VOIN_PRESALE_CONFIG.treasuryAddress,
    "TREASURY_ADDRESS / treasuryAddress"
  );

  if (deployer.address.toLowerCase() !== treasuryAddress.toLowerCase()) {
    throw new Error(
      `STOP: signer deployer (${deployer.address}) harus sama dengan Treasury (${treasuryAddress}).`
    );
  }

  const bnbUsdFeed = requireValidAddress(
    process.env.BNB_USD_FEED_ADDRESS,
    "BNB_USD_FEED_ADDRESS (Chainlink BNB/USD BSC Mainnet)"
  );
  const feedMaxAge = parseMaxAge(process.env.ORACLE_MAX_AGE_SECONDS, 3600);

  const mainnetCfg = VOIN_PRESALE_CONFIG.networks?.bscMainnet;
  const allocationRaw =
    process.env.TOTAL_PRESALE_VOIN_ALLOCATION ||
    VOIN_PRESALE_CONFIG.totalPresaleVoinAllocation ||
    "156000000";
  const allocation = hre.ethers.parseUnits(String(allocationRaw), 18);

  const bnbBalance = await hre.ethers.provider.getBalance(deployer.address);
  console.log("Network        :", hre.network.name, `(chainId: ${network.chainId.toString()})`);
  console.log("Deployer/Treas.:", deployer.address);
  console.log("BNB Balance    :", hre.ethers.formatEther(bnbBalance), "BNB");
  console.log("BNB/USD Feed   :", bnbUsdFeed, "| maxAge:", feedMaxAge, "s");
  console.log("Presale Alloc. :", hre.ethers.formatUnits(allocation, 18), "VOIN");

  if (bnbBalance === 0n) {
    throw new Error("STOP: saldo BNB Mainnet deployer 0; isi BNB untuk biaya gas.");
  }

  // 1. Deploy VoinToken (mencetak MAX_SUPPLY ke treasuryAddress)
  const Token = await hre.ethers.getContractFactory("VoinToken");
  const token = await Token.deploy(treasuryAddress);
  await token.waitForDeployment();
  const tokenAddress = await token.getAddress();
  console.log("VoinToken deployed  :", tokenAddress);

  // 2. Deploy VoinVesting
  const Vesting = await hre.ethers.getContractFactory("VoinVesting");
  const vesting = await Vesting.deploy(tokenAddress);
  await vesting.waitForDeployment();
  const vestingAddress = await vesting.getAddress();
  console.log("VoinVesting deployed:", vestingAddress);

  // 3. Deploy VoinPresale
  const Presale = await hre.ethers.getContractFactory("VoinPresale");
  const presale = await Presale.deploy(
    treasuryAddress,
    vestingAddress,
    bnbUsdFeed,
    feedMaxAge
  );
  await presale.waitForDeployment();
  const presaleAddress = await presale.getAddress();
  console.log("VoinPresale deployed:", presaleAddress);

  // 4. Izinkan VoinPresale menambah alokasi di VoinVesting
  const setAllocTx = await vesting.setAllocator(presaleAddress, true);
  await setAllocTx.wait();
  console.log("Allocator enabled   : true for", presaleAddress);

  // 5. Danai VoinVesting sesuai alokasi presale dari Treasury
  const transferTx = await token.connect(deployer).transfer(vestingAddress, allocation);
  await transferTx.wait();

  const vestingBalance = await token.balanceOf(vestingAddress);
  if (vestingBalance !== allocation) {
    throw new Error(
      `STOP: verifikasi saldo VoinVesting gagal. Diharapkan ${allocation.toString()}, aktual ${vestingBalance.toString()}.`
    );
  }
  console.log("Vesting funded      :", hre.ethers.formatUnits(vestingBalance, 18), "VOIN");

  // 6. Opsional: daftarkan feed USDT & USDC Mainnet jika alamat feed disediakan di ENV
  const paymentFeedsToConfigure = [
    {
      symbol: "USDT",
      tokenAddress: mainnetCfg?.paymentTokens?.USDT?.address,
      feedAddress: process.env.USDT_USD_FEED_ADDRESS,
    },
    {
      symbol: "USDC",
      tokenAddress: mainnetCfg?.paymentTokens?.USDC?.address,
      feedAddress: process.env.USDC_USD_FEED_ADDRESS,
    },
  ];

  for (const item of paymentFeedsToConfigure) {
    if (item.feedAddress) {
      const validFeed = requireValidAddress(item.feedAddress, `${item.symbol}_USD_FEED_ADDRESS`);
      const validToken = requireValidAddress(item.tokenAddress, `paymentTokens.${item.symbol}.address`);
      const tx = await presale.setPaymentTokenFeed(validToken, validFeed, feedMaxAge);
      await tx.wait();
      console.log(`Payment feed set    : ${item.symbol} (${validToken}) -> ${validFeed}`);
    } else {
      console.log(`Payment feed skipped: ${item.symbol}_USD_FEED_ADDRESS belum diisi (bisa di-set manual via setPaymentTokenFeed).`);
    }
  }

  console.log("\n=== RINGKASAN ALAMAT MAINNET (SIMPAN DENGAN AMAN) ===");
  console.log("voinToken  :", tokenAddress);
  console.log("voinVesting:", vestingAddress);
  console.log("voinPresale:", presaleAddress);
  console.log("======================================================");
}

main().catch((error) => {
  console.error("Mainnet deployment stopped:", error.message || error);
  process.exitCode = 1;
});
