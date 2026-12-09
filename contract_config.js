const VOIN_PRESALE_CONFIG = {
  treasuryAddress: "0xAEb22359588A50e6F746004E66418Eb2c978dAA2",
  totalSupply: "260000000",
  totalPresaleVoinAllocation: "156000000",
  schedule: {
    startTimestampUtc: 1796083200, // 1 Desember 2026 00:00:00 UTC
    endTimestampUtc: 1861919999,   // 31 Desember 2028 23:59:59 UTC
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
  networks: {
    bscMainnet: {
      chainId: 56,
      chainIdHex: "0x38",
      name: "BNB Smart Chain",
      rpcUrls: ["https://bsc-dataseed.binance.org/"],
      blockExplorerUrls: ["https://bscscan.com"],
      nativeCurrency: {
        name: "BNB",
        symbol: "BNB",
        decimals: 18,
      },
      contracts: {
        voinToken: "",
        voinPresale: "",
        voinVesting: "",
      },
      paymentTokens: {
        USDT: {
          address: "0x55d398326f99059fF775485246999027B3197955",
          symbol: "USDT",
          decimals: 18,
        },
        USDC: {
          address: "0x8AC76a51cc950d9822D68b83fE1Ad97B32Cd580d",
          symbol: "USDC",
          decimals: 18,
        },
      },
    },
    bscTestnet: {
      chainId: 97,
      chainIdHex: "0x61",
      name: "BNB Smart Chain Testnet",
      rpcUrls: ["https://data-seed-prebsc-1-s1.binance.org:8545/"],
      blockExplorerUrls: ["https://testnet.bscscan.com"],
      nativeCurrency: {
        name: "tBNB",
        symbol: "tBNB",
        decimals: 18,
      },
      contracts: {
        voinToken: "",
        voinPresale: "",
        voinVesting: "",
      },
      paymentTokens: {
        USDT: {
          address: "",
          symbol: "USDT",
          decimals: 18,
        },
        USDC: {
          address: "",
          symbol: "USDC",
          decimals: 18,
        },
      },
    },
  },
  abis: {
    erc20: [
      "function name() view returns (string)",
      "function symbol() view returns (string)",
      "function decimals() view returns (uint8)",
      "function balanceOf(address account) view returns (uint256)",
      "function allowance(address owner, address spender) view returns (uint256)",
      "function approve(address spender, uint256 amount) returns (bool)",
      "function totalSupply() view returns (uint256)",
      "function MAX_SUPPLY() view returns (uint256)",
      "function owner() view returns (address)",
      "function transferOwnership(address newOwner)",
      "function acceptOwnership()",
    ],
    voinPresale: [
      "function currentBatch() view returns (uint256)",
      "function bnbUsdFeed() view returns (address feed, uint32 maxAge)",
      "function paymentFeeds(address token) view returns (address feed, uint32 maxAge)",
      "function setPaymentTokenFeed(address token, address feed, uint32 maxAge)",
      "function removePaymentToken(address token)",
      "function paused() view returns (bool)",
      "function treasury() view returns (address)",
      "function batches(uint256 batchId) view returns (uint256 voinPriceUsd, uint256 allocatedVoin, uint256 soldVoin, bool active)",
      "function walletSpentInBatchUsd(uint256 batchId, address wallet) view returns (uint256)",
      "function totalPurchasedVoinByWallet(address wallet) view returns (uint256)",
      "function getRemainingBatchVoin(uint256 batchId) view returns (uint256)",
      "function getRemainingWalletQuotaUsd(address wallet, uint256 batchId) view returns (uint256)",
      "function setPaused(bool value)",
      "function buyWithBNB() payable",
      "function buyWithBNBFor(address beneficiary) payable",
      "function buyWithToken(address tokenAddress, uint256 tokenAmount)",
      "function buyWithTokenFor(address tokenAddress, uint256 tokenAmount, address beneficiary)",
      "function getRemainingWalletQuotaUsd(address wallet, uint256 batchId) view returns (uint256)",
      "function totalPurchasedVoinByWallet(address wallet) view returns (uint256)",
      "event TokensPurchased(address indexed buyer, address indexed paymentToken, uint256 amountPaidRaw, uint256 usdValue, uint256 voinAmount, uint256 indexed batchId, uint256 timestamp)",
      "event TokensPurchasedFor(address indexed payer, address indexed beneficiary, address indexed paymentToken, uint256 amountPaidRaw, uint256 usdValue, uint256 voinAmount, uint256 batchId, uint256 timestamp)",
    ],
    voinVesting: [
      "function schedules(address beneficiary) view returns (uint256 totalAllocated, uint256 claimed)",
      "function batchAllocationByWallet(address beneficiary, uint256 batchId) view returns (uint256)",
      "function claimedTerms(address beneficiary) view returns (uint8)",
      "function termScheduleConfigured() view returns (bool)",
      "function distributionStart() view returns (uint256)",
      "function termUnlockTimestamps(uint256 index) view returns (uint256)",
      "function termAllocation(address beneficiary, uint8 termId) view returns (uint256)",
      "function termClaimed(address beneficiary, uint8 termId) view returns (bool)",
      "function vestedAmount(address beneficiary) view returns (uint256)",
      "function releasableAmount(address beneficiary) view returns (uint256)",
      "function configureTermSchedule(uint256 distributionStart, uint256 term1Unlock, uint256 term2Unlock, uint256 term3Unlock)",
      "function claimTerm(uint8 termId)",
      "function claim()",
      "function totalAllocated() view returns (uint256)",
      "function MAX_ALLOCATION() view returns (uint256)",
      "function TERM_1_BPS() view returns (uint256)",
      "function TERM_2_BPS() view returns (uint256)",
      "function TERM_3_BPS() view returns (uint256)",
      "function setAllocator(address allocator, bool allowed)",
      "event AllocationAdded(address indexed beneficiary, uint256 indexed batchId, uint256 amount, uint256 newTotal)",
      "event TermScheduleConfigured(uint256 distributionStart, uint256 term1Unlock, uint256 term2Unlock, uint256 term3Unlock)",
      "event TermClaimed(address indexed beneficiary, uint8 indexed termId, uint256 amount)",
      "event TokensClaimed(address indexed beneficiary, uint256 amount)",
    ],
  },
};

if (typeof window !== "undefined") {
  window.VOIN_PRESALE_CONFIG = VOIN_PRESALE_CONFIG;
}

if (typeof module !== "undefined" && module.exports) {
  module.exports = { VOIN_PRESALE_CONFIG };
}
