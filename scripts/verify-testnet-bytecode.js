const hre = require("hardhat");

const CONTRACTS = [
  ["VoinToken", "VOIN_TOKEN_ADDRESS"],
  ["VoinPresale", "VOIN_PRESALE_CONTRACT"],
  ["VoinVesting", "VOIN_VESTING_CONTRACT"],
];

function normalizeAddress(value, label) {
  if (!value || !hre.ethers.isAddress(value) || value === hre.ethers.ZeroAddress) {
    throw new Error(label + " must be a configured non-zero EVM address");
  }
  return value;
}

function immutableByteOffsets(artifact) {
  const offsets = new Set();
  for (const references of Object.values(artifact.immutableReferences || {})) {
    for (const reference of references) {
      for (let byte = reference.start; byte < reference.start + reference.length; byte += 1) {
        offsets.add(byte);
      }
    }
  }
  return offsets;
}

function compareRuntimeBytecode(expectedBytecode, actualBytecode, immutableOffsets) {
  const expected = expectedBytecode.replace(/^0x/, "").toLowerCase();
  const actual = actualBytecode.replace(/^0x/, "").toLowerCase();
  if (!expected || !actual || expected.length !== actual.length) {
    return { matches: false, reason: "runtime bytecode length differs" };
  }
  for (let byte = 0; byte < expected.length / 2; byte += 1) {
    if (immutableOffsets.has(byte)) continue;
    const offset = byte * 2;
    if (expected.slice(offset, offset + 2) !== actual.slice(offset, offset + 2)) {
      return { matches: false, reason: "runtime bytecode differs outside compiler-declared immutable references" };
    }
  }
  return { matches: true, reason: "runtime bytecode matches after immutable masking" };
}

async function main() {
  if (hre.network.name !== "bscTestnet") {
    throw new Error("Read-only verification is restricted to the explicitly selected bscTestnet network.");
  }
  const network = await hre.ethers.provider.getNetwork();
  if (network.chainId !== 97n) {
    throw new Error("Expected BSC Testnet chain ID 97; received " + network.chainId.toString());
  }

  const addresses = Object.fromEntries(
    CONTRACTS.map(([name, envKey]) => [name, normalizeAddress(process.env[envKey], envKey)])
  );

  for (const [name] of CONTRACTS) {
    const artifact = await hre.artifacts.readArtifact(name);
    const buildInfo = await hre.artifacts.getBuildInfo(artifact.sourceName + ":" + name);
    if (!buildInfo) throw new Error("Compiler build info missing for " + name);
    const deployedOutput = buildInfo.output.contracts[artifact.sourceName][name].evm.deployedBytecode;
    const immutableReferences = deployedOutput.immutableReferences || {};
    const address = addresses[name];
    const deployed = await hre.ethers.provider.getCode(address);
    if (!deployed || deployed === "0x" || /^0x0*$/i.test(deployed)) {
      throw new Error(name + " has no deployed bytecode at " + address);
    }

    const result = compareRuntimeBytecode(
      artifact.deployedBytecode,
      deployed,
      immutableByteOffsets({ immutableReferences }),
    );
    if (!result.matches) {
      throw new Error(name + " SOURCE MISMATCH at " + address + ": " + result.reason);
    }
    console.log(name + ": BYTECODE MATCH — " + address);
    if (name === "VoinVesting") {
      const vesting = new hre.ethers.Contract(address, artifact.abi, hre.ethers.provider);
      const linkedToken = await vesting.token();
      if (linkedToken.toLowerCase() !== addresses.VoinToken.toLowerCase()) {
        throw new Error("VoinVesting immutable token reference does not match VOIN_TOKEN_ADDRESS");
      }
      console.log("VoinVesting token reference: MATCH");
    }
  }

  console.log("Read-only Testnet bytecode comparison completed. This does not replace an independent security audit.");
}

main().catch((error) => {
  console.error("Read-only bytecode verification failed:", error.message || error);
  process.exitCode = 1;
});
