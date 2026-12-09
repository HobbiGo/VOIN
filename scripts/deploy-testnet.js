const hre = require("hardhat");
const { VOIN_PRESALE_CONFIG } = require("../contract_config");

async function main() {
  if (hre.network.name !== "bscTestnet") {
    throw new Error("STOP: deployment script ini hanya diizinkan pada BSC Testnet.");
  }
  const network = await hre.ethers.provider.getNetwork();
  if (network.chainId !== 97n) {
    throw new Error(`STOP: chain ID harus 97, terdeteksi ${network.chainId}.`);
  }

  const [deployer] = await hre.ethers.getSigners();
  const treasuryAddress = (process.env.TREASURY_ADDRESS || VOIN_PRESALE_CONFIG.treasuryAddress).trim();
  if (deployer.address.toLowerCase() !== treasuryAddress.toLowerCase()) {
    throw new Error("STOP: signer deployer harus sama dengan Treasury. Tidak ada transaksi dikirim.");
  }

  const feedAddress = process.env.BNB_USD_FEED_ADDRESS;
  if (!feedAddress || !hre.ethers.isAddress(feedAddress)) {
    throw new Error("BNB_USD_FEED_ADDRESS wajib berisi alamat Chainlink BNB/USD feed yang diverifikasi untuk BSC Testnet.");
  }
  const feedMaxAge = Number(process.env.ORACLE_MAX_AGE_SECONDS || 3600);
  if (!Number.isSafeInteger(feedMaxAge) || feedMaxAge <= 0 || feedMaxAge > 86400) {
    throw new Error("ORACLE_MAX_AGE_SECONDS harus antara 1 dan 86400.");
  }

  const vestingStartInput = process.env.VESTING_START_TIMESTAMP;
  if (!vestingStartInput || !/^\\d+$/.test(vestingStartInput)) {
    throw new Error("VESTING_START_TIMESTAMP wajib diisi dengan Unix timestamp awal distribusi resmi. Tidak memakai tanggal mulai Presale.");
  }
  const vestingStart = Number(vestingStartInput);
  if (!Number.isSafeInteger(vestingStart) || vestingStart <= VOIN_PRESALE_CONFIG.schedule.endTimestampUtc) {
    throw new Error("VESTING_START_TIMESTAMP harus setelah tanggal akhir Presale yang ditetapkan.");
  }

  const vestingDuration = Number(process.env.VESTING_DURATION_SECONDS || 365 * 24 * 60 * 60);
  if (!Number.isSafeInteger(vestingDuration) || vestingDuration <= 0) {
    throw new Error("VESTING_DURATION_SECONDS tidak valid.");
  }

  console.log("BSC Testnet chain:", network.chainId.toString());
  console.log("Deployer/Treasury:", deployer.address);
  console.log("BNB/USD feed:", feedAddress, "max age:", feedMaxAge);
  console.log("Vesting starts at:", new Date(vestingStart * 1000).toISOString());

  const Token = await hre.ethers.getContractFactory("VoinToken");
  const token = await Token.deploy(treasuryAddress);
  await token.waitForDeployment();
  const tokenAddress = await token.getAddress();

  const Vesting = await hre.ethers.getContractFactory("VoinVesting");
  const vesting = await Vesting.deploy(
    tokenAddress,
    vestingStart,
    vestingDuration
  );
  await vesting.waitForDeployment();
  const vestingAddress = await vesting.getAddress();

  const Presale = await hre.ethers.getContractFactory("VoinPresale");
  const presale = await Presale.deploy(
    treasuryAddress,
    vestingAddress,
    feedAddress,
    feedMaxAge
  );
  await presale.waitForDeployment();
  const presaleAddress = await presale.getAddress();

  await (await vesting.setAllocator(presaleAddress, true)).wait();
  const allocation = hre.ethers.parseUnits(VOIN_PRESALE_CONFIG.totalPresaleVoinAllocation, 18);
  await (await token.connect(deployer).transfer(vestingAddress, allocation)).wait();

  const balance = await token.balanceOf(vestingAddress);
  if (balance !== allocation) throw new Error("Verifikasi saldo VOIN Vesting gagal.");

  console.log("VoinToken:", tokenAddress);
  console.log("VoinVesting:", vestingAddress);
  console.log("VoinPresale:", presaleAddress);
  console.log("Vesting funded:", hre.ethers.formatUnits(balance, 18), "VOIN");
  console.log("Deployment Testnet selesai. Simpan alamat dan transaction hash secara lokal.");
}

main().catch((error) => {
  console.error("Testnet deployment stopped:", error.message || error);
  process.exitCode = 1;
});
