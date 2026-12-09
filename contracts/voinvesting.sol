// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

interface IVoinToken {
    function transfer(address to, uint256 amount) external returns (bool);
    function balanceOf(address account) external view returns (uint256);
}

/// @notice VOIN buyer vesting: three immutable claim terms (40% / 30% / 30%).
/// The owner may publish the schedule once, only after the presale has ended.
contract VoinVesting {
    uint256 public constant MAX_ALLOCATION = 156_000_000 * 1e18;
    uint256 public constant PRESALE_END = 1861919999;
    uint256 public constant MAX_DISTRIBUTION_DURATION = 365 days;
    uint256 public constant TERM_1_BPS = 4_000;
    uint256 public constant TERM_2_BPS = 3_000;
    uint256 public constant TERM_3_BPS = 3_000;
    uint256 private constant BPS_DENOMINATOR = 10_000;

    struct VestingSchedule {
        uint256 totalAllocated;
        uint256 claimed;
    }

    IVoinToken public immutable token;
    address public owner;
    address public pendingOwner;
    mapping(address => bool) public allocators;

    uint256 public totalAllocated;
    uint256 public distributionStart;
    uint256[3] public termUnlockTimestamps;
    bool public termScheduleConfigured;

    uint256 private _entered = 1;
    mapping(address => VestingSchedule) public schedules;
    mapping(address => mapping(uint256 => uint256)) public batchAllocationByWallet;
    mapping(address => uint8) public claimedTerms;

    event AllocationAdded(address indexed beneficiary, uint256 indexed batchId, uint256 amount, uint256 newTotal);
    event TermScheduleConfigured(uint256 distributionStart, uint256 term1Unlock, uint256 term2Unlock, uint256 term3Unlock);
    event TermClaimed(address indexed beneficiary, uint8 indexed termId, uint256 amount);
    event TokensClaimed(address indexed beneficiary, uint256 amount);
    event AllocatorUpdated(address indexed allocator, bool allowed);
    event OwnershipTransferStarted(address indexed previousOwner, address indexed newOwner);
    event OwnershipTransferred(address indexed previousOwner, address indexed newOwner);

    modifier onlyOwner() {
        require(msg.sender == owner, "VoinVesting: not owner");
        _;
    }

    modifier onlyAllocator() {
        require(allocators[msg.sender], "VoinVesting: not allocator");
        _;
    }

    modifier nonReentrant() {
        require(_entered == 1, "VoinVesting: reentrant call");
        _entered = 2;
        _;
        _entered = 1;
    }

    constructor(address tokenAddress) {
        require(tokenAddress != address(0), "VoinVesting: zero token");
        require(tokenAddress.code.length > 0, "VoinVesting: token is not contract");
        token = IVoinToken(tokenAddress);
        owner = msg.sender;
        emit OwnershipTransferred(address(0), msg.sender);
    }

    function transferOwnership(address newOwner) external onlyOwner {
        require(newOwner != address(0), "VoinVesting: zero owner");
        pendingOwner = newOwner;
        emit OwnershipTransferStarted(owner, newOwner);
    }

    function acceptOwnership() external {
        require(msg.sender == pendingOwner, "VoinVesting: not pending owner");
        address oldOwner = owner;
        owner = msg.sender;
        pendingOwner = address(0);
        if (allocators[oldOwner]) {
            allocators[oldOwner] = false;
            emit AllocatorUpdated(oldOwner, false);
        }
        emit OwnershipTransferred(oldOwner, msg.sender);
    }

    function setAllocator(address allocator, bool allowed) external onlyOwner {
        require(allocator != address(0), "VoinVesting: zero allocator");
        allocators[allocator] = allowed;
        emit AllocatorUpdated(allocator, allowed);
    }

    function addAllocation(address beneficiary, uint256 batchId, uint256 amount) external onlyAllocator {
        require(!termScheduleConfigured, "VoinVesting: allocations finalized");
        require(beneficiary != address(0), "VoinVesting: zero beneficiary");
        require(batchId > 0 && batchId <= 10, "VoinVesting: invalid batch");
        require(amount > 0, "VoinVesting: zero amount");
        require(totalAllocated + amount <= MAX_ALLOCATION, "VoinVesting: allocation cap exceeded");
        require(token.balanceOf(address(this)) >= totalAllocated + amount, "VoinVesting: allocation not funded");

        totalAllocated += amount;
        VestingSchedule storage schedule = schedules[beneficiary];
        schedule.totalAllocated += amount;
        batchAllocationByWallet[beneficiary][batchId] += amount;
        emit AllocationAdded(beneficiary, batchId, amount, schedule.totalAllocated);
    }

    /// @notice Publish the official buyer distribution notice on-chain once Presale is closed.
    /// Term 1 starts at distributionStart; all three dates are immutable after this call.
    function configureTermSchedule(
        uint256 distributionStart_,
        uint256 term1Unlock_,
        uint256 term2Unlock_,
        uint256 term3Unlock_
    ) external onlyOwner {
        require(!termScheduleConfigured, "VoinVesting: schedule already configured");
        require(block.timestamp > PRESALE_END, "VoinVesting: presale not closed");
        require(distributionStart_ >= block.timestamp, "VoinVesting: start in past");
        require(token.balanceOf(address(this)) >= totalAllocated, "VoinVesting: allocation not funded");
        require(term1Unlock_ == distributionStart_, "VoinVesting: term 1 must equal start");
        require(term2Unlock_ > term1Unlock_, "VoinVesting: invalid term 2");
        require(term3Unlock_ > term2Unlock_, "VoinVesting: invalid term 3");
        require(term3Unlock_ <= distributionStart_ + MAX_DISTRIBUTION_DURATION, "VoinVesting: exceeds 12 months");

        distributionStart = distributionStart_;
        termUnlockTimestamps[0] = term1Unlock_;
        termUnlockTimestamps[1] = term2Unlock_;
        termUnlockTimestamps[2] = term3Unlock_;
        termScheduleConfigured = true;

        emit TermScheduleConfigured(distributionStart_, term1Unlock_, term2Unlock_, term3Unlock_);
    }

    function termAllocation(address beneficiary, uint8 termId) public view returns (uint256) {
        require(termId >= 1 && termId <= 3, "VoinVesting: invalid term");
        uint256 total = schedules[beneficiary].totalAllocated;
        if (termId == 1) return (total * TERM_1_BPS) / BPS_DENOMINATOR;
        if (termId == 2) return (total * TERM_2_BPS) / BPS_DENOMINATOR;
        uint256 term1 = (total * TERM_1_BPS) / BPS_DENOMINATOR;
        uint256 term2 = (total * TERM_2_BPS) / BPS_DENOMINATOR;
        // Assign all rounding remainder to the final term so buyer entitlement is exact.
        return total - term1 - term2;
    }

    function termClaimed(address beneficiary, uint8 termId) public view returns (bool) {
        require(termId >= 1 && termId <= 3, "VoinVesting: invalid term");
        return (claimedTerms[beneficiary] & uint8(1 << (termId - 1))) != 0;
    }

    function vestedAmount(address beneficiary) public view returns (uint256 amount) {
        if (!termScheduleConfigured) return 0;
        for (uint8 termId = 1; termId <= 3; termId++) {
            if (block.timestamp >= termUnlockTimestamps[termId - 1]) {
                amount += termAllocation(beneficiary, termId);
            }
        }
    }

    function releasableAmount(address beneficiary) public view returns (uint256 amount) {
        if (!termScheduleConfigured) return 0;
        for (uint8 termId = 1; termId <= 3; termId++) {
            if (
                block.timestamp >= termUnlockTimestamps[termId - 1] &&
                !termClaimed(beneficiary, termId)
            ) {
                amount += termAllocation(beneficiary, termId);
            }
        }
    }

    function claimTerm(uint8 termId) external nonReentrant {
        require(termScheduleConfigured, "VoinVesting: schedule not configured");
        require(termId >= 1 && termId <= 3, "VoinVesting: invalid term");
        require(block.timestamp >= termUnlockTimestamps[termId - 1], "VoinVesting: term locked");
        require(!termClaimed(msg.sender, termId), "VoinVesting: term already claimed");
        uint256 amount = _claimOneTerm(msg.sender, termId);
        emit TokensClaimed(msg.sender, amount);
    }

    /// @notice Backward-compatible claim: claims every term currently unlocked and not yet claimed.
    function claim() external nonReentrant {
        require(termScheduleConfigured, "VoinVesting: schedule not configured");
        uint256 totalClaimed;
        for (uint8 termId = 1; termId <= 3; termId++) {
            if (
                block.timestamp >= termUnlockTimestamps[termId - 1] &&
                !termClaimed(msg.sender, termId)
            ) {
                totalClaimed += _claimOneTerm(msg.sender, termId);
            }
        }
        require(totalClaimed > 0, "VoinVesting: nothing to claim");
        emit TokensClaimed(msg.sender, totalClaimed);
    }

    function _claimOneTerm(address beneficiary, uint8 termId) internal returns (uint256 amount) {
        amount = termAllocation(beneficiary, termId);
        require(amount > 0, "VoinVesting: no allocation for term");
        require(token.balanceOf(address(this)) >= amount, "VoinVesting: insufficient token balance");

        claimedTerms[beneficiary] |= uint8(1 << (termId - 1));
        schedules[beneficiary].claimed += amount;
        require(token.transfer(beneficiary, amount), "VoinVesting: transfer failed");

        emit TermClaimed(beneficiary, termId, amount);
    }
}
