const hre = require("hardhat");
const { VOIN_PRESALE_CONFIG } = require("../contract_config");

async function main() {
  // Script ini sengaja hanya boleh berjalan pada BSC Testnet.
  if (hre.network.name !== "bscTestnet") {
    throw new Error("STOP: deployment script ini hanya diizinkan pada BSC Testnet.");
  }

  const network = await hre.ethers.provider.getNetwork();
  if (network.chainId !== 97n) {
    throw new Error(`STOP: chain ID harus 97, terdeteksi ${network.chainId}.`);
  }

  const [deployer] = await hre.ethers.getSigners();
  const treasuryAddress = (
    process.env.TREASURY_ADDRESS || VOIN_PRESALE_CONFIG.treasuryAddress
  ).trim();

  if (deployer.address.toLowerCase() !== treasuryAddress.toLowerCase()) {
    throw new Error(
      "STOP: wallet deployer harus sama dengan Treasury agar alokasi VOIN dapat didanai. Tidak ada transaksi yang dikirim."
    );
  }

  const initialBnbPriceInput = process.env.INITIAL_BNB_PRICE_USD;
  if (!initialBnbPriceInput || !/^\d+(\.\d+)?$/.test(initialBnbPriceInput)) {
    throw new Error(
      "Isi INITIAL_BNB_PRICE_USD dengan harga BNB/USD yang sudah Anda tentukan untuk pengujian. Tidak memakai harga contoh otomatis."
    );
  }

  const initialBnbPriceUsd = hre.ethers.parseUnits(initialBnbPriceInput, 18);
  if (initialBnbPriceUsd <= 0n) {
    throw new Error("INITIAL_BNB_PRICE_USD harus lebih besar dari nol.");
  }

  const vestingDuration = Number(
    process.env.VESTING_DURATION_SECONDS || 365 * 24 * 60 * 60
  );
  if (!Number.isSafeInteger(vestingDuration) || vestingDuration <= 0) {
    throw new Error("VESTING_DURATION_SECONDS tidak valid.");
  }

  console.log("Network:", hre.network.name, "Chain ID:", network.chainId.toString());
  console.log("Deployer/Treasury:", deployer.address);

  const VoinToken = await hre.ethers.getContractFactory("VoinToken");
  const token = await VoinToken.deploy(treasuryAddress);
  await token.waitForDeployment();
  const tokenAddress = await token.getAddress();
  console.log("VoinToken:", tokenAddress);

  const VoinVesting = await hre.ethers.getContractFactory("VoinVesting");
  const vesting = await VoinVesting.deploy(
    tokenAddress,
    VOIN_PRESALE_CONFIG.schedule.startTimestampUtc,
    vestingDuration
  );
  await vesting.waitForDeployment();
  const vestingAddress = await vesting.getAddress();
  console.log("VoinVesting:", vestingAddress);

  const VoinPresale = await hre.ethers.getContractFactory("VoinPresale");
  const presale = await VoinPresale.deploy(
    treasuryAddress,
    vestingAddress,
    initialBnbPriceUsd
  );
  await presale.waitForDeployment();
  const presaleAddress = await presale.getAddress();
  console.log("VoinPresale:", presaleAddress);

  const allocatorTx = await vesting.setAllocator(presaleAddress, true);
  await allocatorTx.wait();

  const presaleAllocation = hre.ethers.parseUnits(
    VOIN_PRESALE_CONFIG.totalPresaleVoinAllocation,
    18
  );
  const fundingTx = await token.transfer(vestingAddress, presaleAllocation);
  await fundingTx.wait();

  const fundedBalance = await token.balanceOf(vestingAddress);
  if (fundedBalance !== presaleAllocation) {
    throw new Error("Verifikasi saldo VOIN Vesting gagal.");
  }

  console.log("Vesting allocator configured:", presaleAddress);
  console.log("Vesting funded:", hre.ethers.formatUnits(fundedBalance, 18), "VOIN");
  console.log("Testnet deployment complete. Simpan alamat kontrak dan transaction hash dari terminal lokal.");
}

main().catch((error) => {
  console.error("Testnet deployment stopped:", error.message || error);
  process.exitCode = 1;
});
