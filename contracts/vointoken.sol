// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

/// @notice Fixed-supply VOIN token. All 260m tokens are minted once at deployment.
contract VoinToken {
    string public constant name = "VOIN";
    string public constant symbol = "VOIN";
    uint8 public constant decimals = 18;
    uint256 public constant MAX_SUPPLY = 260_000_000 * 1e18;

    uint256 public totalSupply;
    address public owner;
    address public pendingOwner;

    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);
    event OwnershipTransferStarted(address indexed previousOwner, address indexed newOwner);
    event OwnershipTransferred(address indexed previousOwner, address indexed newOwner);

    modifier onlyOwner() {
        require(msg.sender == owner, "VoinToken: not owner");
        _;
    }

    constructor(address initialTreasury) {
        require(initialTreasury != address(0), "VoinToken: zero treasury");
        owner = msg.sender;
        emit OwnershipTransferred(address(0), msg.sender);
        _mint(initialTreasury, MAX_SUPPLY);
    }

    function transferOwnership(address newOwner) external onlyOwner {
        require(newOwner != address(0), "VoinToken: zero owner");
        pendingOwner = newOwner;
        emit OwnershipTransferStarted(owner, newOwner);
    }

    function acceptOwnership() external {
        require(msg.sender == pendingOwner, "VoinToken: not pending owner");
        address oldOwner = owner;
        owner = msg.sender;
        pendingOwner = address(0);
        emit OwnershipTransferred(oldOwner, msg.sender);
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        require(spender != address(0), "VoinToken: zero spender");
        allowance[msg.sender][spender] = amount;
        emit Approval(msg.sender, spender, amount);
        return true;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        _transfer(msg.sender, to, amount);
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        uint256 allowed = allowance[from][msg.sender];
        require(allowed >= amount, "VoinToken: insufficient allowance");
        if (allowed != type(uint256).max) {
            unchecked { allowance[from][msg.sender] = allowed - amount; }
            emit Approval(from, msg.sender, allowance[from][msg.sender]);
        }
        _transfer(from, to, amount);
        return true;
    }

    function _mint(address to, uint256 amount) internal {
        require(to != address(0), "VoinToken: mint to zero");
        require(totalSupply + amount <= MAX_SUPPLY, "VoinToken: max supply exceeded");
        totalSupply += amount;
        balanceOf[to] += amount;
        emit Transfer(address(0), to, amount);
    }

    function _transfer(address from, address to, uint256 amount) internal {
        require(to != address(0), "VoinToken: transfer to zero");
        require(balanceOf[from] >= amount, "VoinToken: insufficient balance");
        unchecked {
            balanceOf[from] -= amount;
            balanceOf[to] += amount;
        }
        emit Transfer(from, to, amount);
    }
}
