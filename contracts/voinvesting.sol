// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

interface IVoinToken {
    function transfer(address to, uint256 amount) external returns (bool);
    function balanceOf(address account) external view returns (uint256);
}

contract VoinVesting {
    uint256 public constant MAX_ALLOCATION = 156_000_000 * 1e18;

    struct VestingSchedule {
        uint256 totalAllocated;
        uint256 claimed;
    }

    IVoinToken public immutable token;
    address public owner;
    address public pendingOwner;
    mapping(address => bool) public allocators;
    uint256 public vestingStart;
    uint256 public vestingDuration;
    uint256 public totalAllocated;
    uint256 private _entered = 1;

    mapping(address => VestingSchedule) public schedules;
    mapping(address => mapping(uint256 => uint256)) public batchAllocationByWallet;

    event AllocationAdded(address indexed beneficiary, uint256 indexed batchId, uint256 amount, uint256 newTotal);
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

    constructor(address tokenAddress, uint256 startTimestamp, uint256 durationSeconds) {
        require(tokenAddress != address(0), "VoinVesting: zero token");
        require(durationSeconds > 0, "VoinVesting: zero duration");
        require(startTimestamp <= type(uint256).max - durationSeconds, "VoinVesting: invalid schedule");
        token = IVoinToken(tokenAddress);
        owner = msg.sender;
        vestingStart = startTimestamp;
        vestingDuration = durationSeconds;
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
        require(beneficiary != address(0), "VoinVesting: zero beneficiary");
        require(batchId > 0, "VoinVesting: invalid batch");
        require(amount > 0, "VoinVesting: zero amount");
        require(totalAllocated + amount <= MAX_ALLOCATION, "VoinVesting: allocation cap exceeded");
        require(token.balanceOf(address(this)) >= totalAllocated + amount, "VoinVesting: allocation not funded");

        totalAllocated += amount;
        VestingSchedule storage schedule = schedules[beneficiary];
        schedule.totalAllocated += amount;
        batchAllocationByWallet[beneficiary][batchId] += amount;
        emit AllocationAdded(beneficiary, batchId, amount, schedule.totalAllocated);
    }

    function vestedAmount(address beneficiary) public view returns (uint256) {
        VestingSchedule memory schedule = schedules[beneficiary];
        if (schedule.totalAllocated == 0 || block.timestamp <= vestingStart) return 0;
        if (block.timestamp >= vestingStart + vestingDuration) return schedule.totalAllocated;
        uint256 elapsed = block.timestamp - vestingStart;
        return (schedule.totalAllocated * elapsed) / vestingDuration;
    }

    function releasableAmount(address beneficiary) public view returns (uint256) {
        uint256 vested = vestedAmount(beneficiary);
        uint256 claimed = schedules[beneficiary].claimed;
        return vested > claimed ? vested - claimed : 0;
    }

    function claim() external nonReentrant {
        uint256 amount = releasableAmount(msg.sender);
        require(amount > 0, "VoinVesting: nothing to claim");
        require(token.balanceOf(address(this)) >= amount, "VoinVesting: insufficient token balance");
        schedules[msg.sender].claimed += amount;
        require(token.transfer(msg.sender, amount), "VoinVesting: transfer failed");
        emit TokensClaimed(msg.sender, amount);
    }
}
