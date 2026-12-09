require("@nomicfoundation/hardhat-toolbox");
require("dotenv").config();

// Deployment credentials are network-scoped. Mainnet signing is intentionally
// disabled in this repository configuration until a separately reviewed process exists.
const TESTNET_PRIVATE_KEY = process.env.BSC_TESTNET_DEPLOYER_PRIVATE_KEY || "";
const BSC_MAINNET_RPC = process.env.BSC_MAINNET_RPC || "https://bsc-dataseed.binance.org/";
const BSC_TESTNET_RPC = process.env.BSC_TESTNET_RPC || "https://data-seed-prebsc-1-s1.binance.org:8545/";
const BSCSCAN_API_KEY = process.env.BSCSCAN_API_KEY || "";

const testnetAccounts = TESTNET_PRIVATE_KEY ? [TESTNET_PRIVATE_KEY] : [];

/** @type import('hardhat/config').HardhatUserConfig */
module.exports = {
  solidity: {
    version: "0.8.20",
    settings: { optimizer: { enabled: true, runs: 200 } },
  },
  paths: {
    sources: "./contracts",
    tests: "./tests",
    cache: "./cache",
    artifacts: "./artifacts",
  },
  networks: {
    hardhat: {
      chainId: 31337,
      initialDate: "2026-12-01T00:00:00.000Z",
    },
    bscTestnet: { url: BSC_TESTNET_RPC, chainId: 97, accounts: testnetAccounts },
    // No Mainnet deployer key is loaded or accepted by this config.
    bscMainnet: { url: BSC_MAINNET_RPC, chainId: 56, accounts: [] },
  },
  etherscan: {
    apiKey: { bsc: BSCSCAN_API_KEY, bscTestnet: BSCSCAN_API_KEY },
  },
};
