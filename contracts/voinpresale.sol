// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

interface IERC20Payment {
    function decimals() external view returns (uint8);
    function balanceOf(address account) external view returns (uint256);
    function transferFrom(address from, address to, uint256 amount) external returns (bool);
}

interface IPriceFeed {
    function decimals() external view returns (uint8);
    function latestRoundData() external view returns (
        uint80 roundId, int256 answer, uint256 startedAt, uint256 updatedAt, uint80 answeredInRound
    );
}

interface IVoinVestingTarget {
    function addAllocation(address beneficiary, uint256 batchId, uint256 amount) external;
}

contract VoinPresale {
    struct BatchInfo {
        uint256 voinPriceUsd;
        uint256 allocatedVoin;
        uint256 soldVoin;
        bool active;
    }

    struct PaymentFeed {
        address feed;
        uint32 maxAge;
    }

    uint256 public constant TOTAL_BATCHES = 10;
    uint256 public constant BATCH_ALLOCATION_VOIN = 15_600_000 * 1e18;
    uint256 public constant MIN_PURCHASE_USD = 25 * 1e18;
    uint256 public constant MAX_PURCHASE_USD_PER_WALLET_PER_BATCH = 10_000 * 1e18;
    uint256 public constant PRESALE_START = 1796083200;
    uint256 public constant PRESALE_END = 1861919999;
    uint32 public constant MAX_ORACLE_AGE = 1 days;

    address public owner;
    address public pendingOwner;
    address public treasury;
    address public vestingContract;
    bool public paused;
    uint256 public currentBatch;
    PaymentFeed public bnbUsdFeed;
    uint256 private _entered = 1;

    mapping(uint256 => BatchInfo) public batches;
    mapping(address => PaymentFeed) public paymentFeeds;
    mapping(uint256 => mapping(address => uint256)) public walletSpentInBatchUsd;
    mapping(address => uint256) public totalPurchasedVoinByWallet;

    event TokensPurchased(address indexed buyer, address indexed paymentToken, uint256 amountPaidRaw, uint256 usdValue, uint256 voinAmount, uint256 indexed batchId, uint256 timestamp);
    event TokensPurchasedFor(address indexed payer, address indexed beneficiary, address indexed paymentToken, uint256 amountPaidRaw, uint256 usdValue, uint256 voinAmount, uint256 batchId, uint256 timestamp);
    event PausedUpdated(bool paused);
    event PriceFeedUpdated(address indexed paymentToken, address indexed feed, uint32 maxAge);
    event OwnershipTransferStarted(address indexed previousOwner, address indexed newOwner);
    event OwnershipTransferred(address indexed previousOwner, address indexed newOwner);
    event BatchAdvanced(uint256 indexed completedBatch, uint256 indexed nextBatch);

    modifier onlyOwner() {
        require(msg.sender == owner, "VoinPresale: not owner");
        _;
    }

    modifier whenNotPaused() {
        require(!paused, "VoinPresale: paused");
        _;
    }

    modifier nonReentrant() {
        require(_entered == 1, "VoinPresale: reentrant call");
        _entered = 2;
        _;
        _entered = 1;
    }

    constructor(address treasuryAddress, address vestingAddress, address bnbUsdFeedAddress, uint32 feedMaxAge) {
        require(treasuryAddress != address(0), "VoinPresale: zero treasury");
        require(vestingAddress != address(0), "VoinPresale: zero vesting");
        require(vestingAddress.code.length > 0, "VoinPresale: vesting is not contract");
        _validateFeed(bnbUsdFeedAddress, feedMaxAge);
        owner = msg.sender;
        treasury = treasuryAddress;
        vestingContract = vestingAddress;
        bnbUsdFeed = PaymentFeed({feed: bnbUsdFeedAddress, maxAge: feedMaxAge});
        currentBatch = 1;

        for (uint256 i = 1; i <= TOTAL_BATCHES; i++) {
            batches[i] = BatchInfo({
                voinPriceUsd: i * 1e16,
                allocatedVoin: BATCH_ALLOCATION_VOIN,
                soldVoin: 0,
                active: i == 1
            });
        }
        emit OwnershipTransferred(address(0), msg.sender);
    }

    function transferOwnership(address newOwner) external onlyOwner {
        require(newOwner != address(0), "VoinPresale: zero owner");
        pendingOwner = newOwner;
        emit OwnershipTransferStarted(owner, newOwner);
    }

    function acceptOwnership() external {
        require(msg.sender == pendingOwner, "VoinPresale: not pending owner");
        address oldOwner = owner;
        owner = msg.sender;
        pendingOwner = address(0);
        emit OwnershipTransferred(oldOwner, msg.sender);
    }

    function setPaused(bool value) external onlyOwner {
        paused = value;
        emit PausedUpdated(value);
    }

    /// @notice Each accepted payment asset must have its own trusted USD feed.
    function setPaymentTokenFeed(address token, address feed, uint32 maxAge) external onlyOwner {
        require(token != address(0), "VoinPresale: zero token");
        _validateFeed(feed, maxAge);
        paymentFeeds[token] = PaymentFeed({feed: feed, maxAge: maxAge});
        emit PriceFeedUpdated(token, feed, maxAge);
    }

    function removePaymentToken(address token) external onlyOwner {
        delete paymentFeeds[token];
        emit PriceFeedUpdated(token, address(0), 0);
    }

    function getRemainingBatchVoin(uint256 batchId) public view returns (uint256) {
        if (batchId < 1 || batchId > TOTAL_BATCHES) return 0;
        BatchInfo memory batch = batches[batchId];
        return batch.soldVoin >= batch.allocatedVoin ? 0 : batch.allocatedVoin - batch.soldVoin;
    }

    function getRemainingWalletQuotaUsd(address wallet, uint256 batchId) public view returns (uint256) {
        uint256 spent = walletSpentInBatchUsd[batchId][wallet];
        return spent >= MAX_PURCHASE_USD_PER_WALLET_PER_BATCH
            ? 0 : MAX_PURCHASE_USD_PER_WALLET_PER_BATCH - spent;
    }

    /// @notice Purchase for the caller's own receiving wallet.
    function buyWithBNB() external payable whenNotPaused nonReentrant {
        _buyWithBNBFor(msg.sender);
    }

    /// @notice Pay with BNB while assigning the VOIN allocation to a separate beneficiary wallet.
    function buyWithBNBFor(address beneficiary) external payable whenNotPaused nonReentrant {
        _buyWithBNBFor(beneficiary);
    }

    function _buyWithBNBFor(address beneficiary) internal {
        require(msg.value > 0, "VoinPresale: zero BNB");
        _validateBeneficiary(beneficiary);
        uint256 usdValue = _usdValue(msg.value, 18, bnbUsdFeed);
        _processPurchase(msg.sender, beneficiary, address(0), msg.value, usdValue);
        (bool sent, ) = payable(treasury).call{value: msg.value}("");
        require(sent, "VoinPresale: treasury transfer failed");
    }

    /// @notice Purchase with an ERC20 payment token for the caller's own receiving wallet.
    function buyWithToken(address token, uint256 amount) external whenNotPaused nonReentrant {
        _buyWithTokenFor(token, amount, msg.sender);
    }

    /// @notice Pay with an ERC20 token while assigning the VOIN allocation to a separate beneficiary wallet.
    function buyWithTokenFor(address token, uint256 amount, address beneficiary) external whenNotPaused nonReentrant {
        _buyWithTokenFor(token, amount, beneficiary);
    }

    function _buyWithTokenFor(address token, uint256 amount, address beneficiary) internal {
        require(amount > 0, "VoinPresale: zero amount");
        _validateBeneficiary(beneficiary);
        PaymentFeed memory feed = paymentFeeds[token];
        require(feed.feed != address(0), "VoinPresale: payment token not configured");

        uint8 tokenDecimals = IERC20Payment(token).decimals();
        require(tokenDecimals <= 18, "VoinPresale: unsupported token decimals");
        uint256 usdValue = _usdValue(amount, tokenDecimals, feed);

        uint256 beforeBalance = IERC20Payment(token).balanceOf(treasury);
        require(IERC20Payment(token).transferFrom(msg.sender, treasury, amount), "VoinPresale: transferFrom failed");
        uint256 afterBalance = IERC20Payment(token).balanceOf(treasury);
        require(afterBalance >= beforeBalance && afterBalance - beforeBalance == amount, "VoinPresale: fee or inexact transfer");

        _processPurchase(msg.sender, beneficiary, token, amount, usdValue);
    }

    function _validateBeneficiary(address beneficiary) internal view {
        require(beneficiary != address(0), "VoinPresale: zero beneficiary");
        require(beneficiary != address(this), "VoinPresale: invalid beneficiary");
        require(beneficiary != vestingContract, "VoinPresale: invalid beneficiary");
    }

    function _processPurchase(
        address payer,
        address beneficiary,
        address paymentToken,
        uint256 amountPaid,
        uint256 usdValue
    ) internal {
        require(block.timestamp >= PRESALE_START && block.timestamp <= PRESALE_END, "VoinPresale: outside presale schedule");
        require(usdValue >= MIN_PURCHASE_USD, "VoinPresale: below $25 minimum");
        uint256 batchId = currentBatch;
        require(batchId >= 1 && batchId <= TOTAL_BATCHES, "VoinPresale: all batches ended");

        BatchInfo storage batch = batches[batchId];
        require(batch.active, "VoinPresale: current batch inactive");

        // Purchase limits and token entitlements are keyed to the receiving wallet,
        // not the wallet that happens to submit the payment transaction.
        uint256 newSpent = walletSpentInBatchUsd[batchId][beneficiary] + usdValue;
        require(newSpent <= MAX_PURCHASE_USD_PER_WALLET_PER_BATCH, "VoinPresale: wallet batch limit exceeded");

        uint256 voinAmount = (usdValue * 1e18) / batch.voinPriceUsd;
        require(voinAmount > 0, "VoinPresale: zero VOIN");
        require(batch.soldVoin + voinAmount <= batch.allocatedVoin, "VoinPresale: batch quota exceeded");

        walletSpentInBatchUsd[batchId][beneficiary] = newSpent;
        batch.soldVoin += voinAmount;
        totalPurchasedVoinByWallet[beneficiary] += voinAmount;

        if (batch.soldVoin == batch.allocatedVoin) {
            batch.active = false;
            if (batchId < TOTAL_BATCHES) {
                currentBatch = batchId + 1;
                batches[currentBatch].active = true;
                emit BatchAdvanced(batchId, currentBatch);
            } else {
                currentBatch = TOTAL_BATCHES + 1;
                emit BatchAdvanced(batchId, 0);
            }
        }

        IVoinVestingTarget(vestingContract).addAllocation(beneficiary, batchId, voinAmount);
        // Keep the legacy event for existing indexers; the new event explicitly
        // separates the payer from the wallet entitled to receive the VOIN.
        emit TokensPurchased(payer, paymentToken, amountPaid, usdValue, voinAmount, batchId, block.timestamp);
        emit TokensPurchasedFor(payer, beneficiary, paymentToken, amountPaid, usdValue, voinAmount, batchId, block.timestamp);
    }

    function _usdValue(uint256 amount, uint8 assetDecimals, PaymentFeed memory feed)
        internal view returns (uint256)
    {
        (uint80 roundId, int256 answer, , uint256 updatedAt, uint80 answeredInRound) =
            IPriceFeed(feed.feed).latestRoundData();
        require(roundId > 0 && answeredInRound >= roundId, "VoinPresale: invalid oracle round");
        require(answer > 0, "VoinPresale: invalid oracle answer");
        require(updatedAt != 0 && updatedAt <= block.timestamp, "VoinPresale: invalid oracle timestamp");
        require(block.timestamp - updatedAt <= feed.maxAge, "VoinPresale: stale oracle price");
        uint8 feedDecimals = IPriceFeed(feed.feed).decimals();
        require(feedDecimals <= 18, "VoinPresale: unsupported feed decimals");
        uint256 normalizedPrice = uint256(answer) * (10 ** (18 - feedDecimals));
        return (amount * normalizedPrice) / (10 ** assetDecimals);
    }

    function _validateFeed(address feed, uint32 maxAge) internal view {
        require(feed != address(0), "VoinPresale: zero feed");
        require(maxAge > 0, "VoinPresale: zero max age");
        require(maxAge <= MAX_ORACLE_AGE, "VoinPresale: max age too high");
        require(feed.code.length > 0, "VoinPresale: feed is not contract");
        // Fail early if this address does not expose the expected Chainlink interface.
        require(IPriceFeed(feed).decimals() <= 18, "VoinPresale: unsupported feed decimals");
    }
}
