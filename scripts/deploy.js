const hre = require("hardhat");

// Legacy entry point retained for compatibility, but Mainnet deployment is blocked.
// The dedicated script validates BSC Testnet chain ID 97 and the Treasury signer.
if (hre.network.name !== "bscTestnet") {
  throw new Error(
    "STOP: legacy deployment entry point is disabled outside BSC Testnet. Use npm run deploy:testnet."
  );
}

require("./deploy-testnet");
