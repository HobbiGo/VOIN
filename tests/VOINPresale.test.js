const { expect } = require("chai");
const { ethers } = require("hardhat");
const { time } = require("@nomicfoundation/hardhat-network-helpers");

describe("VOIN contract integration", function () {
  const PRESALE_START = 1796083200;
  const VESTING_DURATION = 365 * 24 * 60 * 60;
  const PRESALE_ALLOCATION = ethers.parseUnits("156000000", 18);
  const BNB_PRICE_USD = ethers.parseUnits("600", 18);

  let owner;
  let buyer;
  let token;
  let vesting;
  let presale;

  beforeEach(async function () {
    [owner, buyer] = await ethers.getSigners();

    const VoinToken = await ethers.getContractFactory("VoinToken");
    token = await VoinToken.deploy(owner.address);
    await token.waitForDeployment();

    const VoinVesting = await ethers.getContractFactory("VoinVesting");
    vesting = await VoinVesting.deploy(
      await token.getAddress(),
      PRESALE_START,
      VESTING_DURATION
    );
    await vesting.waitForDeployment();

    const VoinPresale = await ethers.getContractFactory("VoinPresale");
    presale = await VoinPresale.deploy(
      owner.address,
      await vesting.getAddress(),
      BNB_PRICE_USD
    );
    await presale.waitForDeployment();

    await vesting.setAllocator(await presale.getAddress(), true);
    await token.transfer(await vesting.getAddress(), PRESALE_ALLOCATION);
  });

  it("deploys the three contracts and funds the vesting allocation", async function () {
    expect(await token.totalSupply()).to.equal(ethers.parseUnits("260000000", 18));
    expect(await token.MAX_SUPPLY()).to.equal(ethers.parseUnits("260000000", 18));
    expect(await presale.currentBatch()).to.equal(1n);
    expect(await vesting.allocators(await presale.getAddress())).to.equal(true);
    expect(await token.balanceOf(await vesting.getAddress())).to.equal(PRESALE_ALLOCATION);
    expect(await presale.treasury()).to.equal(owner.address);
  });

  it("records a valid BNB purchase in vesting", async function () {
    await time.increaseTo(PRESALE_START + 30);

    const bnbAmount = ethers.parseEther("50") / 600n;
    await expect(
      presale.connect(buyer).buyWithBNB({ value: bnbAmount })
    ).to.emit(presale, "TokensPurchased");

    const schedule = await vesting.schedules(buyer.address);
    expect(schedule.totalAllocated).to.be.gt(0n);
    expect(await vesting.batchAllocationByWallet(buyer.address, 1)).to.equal(
      schedule.totalAllocated
    );
    expect(await presale.walletSpentInBatchUsd(1, buyer.address)).to.be.gte(
      ethers.parseUnits("49.99", 18)
    );
  });
});
