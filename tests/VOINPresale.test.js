const { expect } = require("chai");
const { ethers } = require("hardhat");
const { time } = require("@nomicfoundation/hardhat-network-helpers");

describe("VOIN security suite", function () {
  const PRESALE_START = 1796083200;
  const VESTING_DURATION = 365 * 24 * 60 * 60;
  const PRESALE_ALLOCATION = ethers.parseUnits("156000000", 18);
  const MAX_VESTING = ethers.parseUnits("156000000", 18);
  const MAX_AGE = 24 * 60 * 60;
  const USD_BNB_ANSWER = 600n * 10n ** 8n;

  let owner, nextOwner, buyer, treasury;
  let token, vesting, presale, bnbFeed, paymentFeed, paymentToken;

  beforeEach(async function () {
    [owner, nextOwner, buyer, treasury] = await ethers.getSigners();

    const Token = await ethers.getContractFactory("VoinToken");
    token = await Token.deploy(treasury.address);
    await token.waitForDeployment();

    const Feed = await ethers.getContractFactory("MockPriceFeed");
    bnbFeed = await Feed.deploy(8, USD_BNB_ANSWER);
    await bnbFeed.waitForDeployment();
    paymentFeed = await Feed.deploy(8, 1n * 10n ** 8n);
    await paymentFeed.waitForDeployment();

    const Vesting = await ethers.getContractFactory("VoinVesting");
    vesting = await Vesting.deploy(await token.getAddress(), PRESALE_START, VESTING_DURATION);
    await vesting.waitForDeployment();

    const Presale = await ethers.getContractFactory("VoinPresale");
    presale = await Presale.deploy(
      treasury.address,
      await vesting.getAddress(),
      await bnbFeed.getAddress(),
      MAX_AGE
    );
    await presale.waitForDeployment();

    await vesting.setAllocator(await presale.getAddress(), true);
    await token.connect(treasury).transfer(await vesting.getAddress(), PRESALE_ALLOCATION);

    const Payment = await ethers.getContractFactory("MockPaymentToken");
    paymentToken = await Payment.deploy(6);
    await paymentToken.waitForDeployment();
    await presale.setPaymentTokenFeed(await paymentToken.getAddress(), await paymentFeed.getAddress(), MAX_AGE);
    await paymentToken.mint(buyer.address, 1000n * 10n ** 6n);
  });

  async function startSale() {
    await time.increaseTo(PRESALE_START + 30);
  }

  it("mints the fixed 260m supply once and exposes no mint privilege", async function () {
    expect(await token.totalSupply()).to.equal(ethers.parseUnits("260000000", 18));
    expect(await token.balanceOf(treasury.address)).to.equal(ethers.parseUnits("104000000", 18));
    expect(token.interface.fragments.some((f) => f.type === "function" && f.name === "mint")).to.equal(false);
  });

  it("uses two-step token ownership transfer", async function () {
    await token.transferOwnership(nextOwner.address);
    expect(await token.owner()).to.equal(owner.address);
    await expect(token.connect(buyer).acceptOwnership()).to.be.revertedWith("VoinToken: not pending owner");
    await token.connect(nextOwner).acceptOwnership();
    expect(await token.owner()).to.equal(nextOwner.address);
    await expect(token.transferOwnership(buyer.address)).to.be.revertedWith("VoinToken: not owner");
  });

  it("requires allocator authorization and sufficient funding", async function () {
    await expect(
      vesting.addAllocation(buyer.address, 1, ethers.parseUnits("1", 18))
    ).to.be.revertedWith("VoinVesting: not allocator");

    await vesting.setAllocator(buyer.address, true);
    await vesting.connect(buyer).addAllocation(buyer.address, 1, ethers.parseUnits("1", 18));
    expect(await vesting.totalAllocated()).to.equal(ethers.parseUnits("1", 18));
  });

  it("caps aggregate vesting allocations at the funded presale pool", async function () {
    await vesting.setAllocator(buyer.address, true);
    await vesting.connect(buyer).addAllocation(buyer.address, 1, MAX_VESTING);
    await expect(
      vesting.connect(buyer).addAllocation(buyer.address, 1, 1)
    ).to.be.revertedWith("VoinVesting: allocation cap exceeded");
  });

  it("revokes old owner allocator permission on vesting ownership acceptance", async function () {
    await vesting.setAllocator(owner.address, true);
    await vesting.transferOwnership(nextOwner.address);
    await vesting.connect(nextOwner).acceptOwnership();
    expect(await vesting.allocators(owner.address)).to.equal(false);
    await expect(
      vesting.addAllocation(buyer.address, 1, 1)
    ).to.be.revertedWith("VoinVesting: not allocator");
  });

  it("records BNB purchase using a fresh Chainlink-style USD feed", async function () {
    await startSale();
    const bnbAmount = ethers.parseEther("50") / 600n;
    await expect(presale.connect(buyer).buyWithBNB({ value: bnbAmount }))
      .to.emit(presale, "TokensPurchased");
    const schedule = await vesting.schedules(buyer.address);
    expect(schedule.totalAllocated).to.equal(ethers.parseUnits("5000", 18));
    expect(await presale.walletSpentInBatchUsd(1, buyer.address)).to.equal(ethers.parseUnits("50", 18));
  });

  it("rejects stale BNB oracle data", async function () {
    await startSale();
    await bnbFeed.setUpdatedAt(PRESALE_START - MAX_AGE - 1);
    await expect(
      presale.connect(buyer).buyWithBNB({ value: ethers.parseEther("0.1") })
    ).to.be.revertedWith("VoinPresale: stale oracle price");
  });

  it("values an allowlisted payment token through its own oracle", async function () {
    await startSale();
    const amount = 50n * 10n ** 6n;
    await paymentToken.connect(buyer).approve(await presale.getAddress(), amount);
    await expect(presale.connect(buyer).buyWithToken(await paymentToken.getAddress(), amount))
      .to.emit(presale, "TokensPurchased");
    expect(await paymentToken.balanceOf(treasury.address)).to.equal(amount);
    expect(await vesting.schedules(buyer.address)).to.include;
    expect((await vesting.schedules(buyer.address)).totalAllocated).to.equal(ethers.parseUnits("5000", 18));
  });

  it("does not permit an administrator to skip presale batches", async function () {
    expect(await presale.currentBatch()).to.equal(1n);
    expect(await presale.batches(2)).to.have.property("active", false);
    expect(presale.interface.fragments.some((f) => f.type === "function" && f.name === "setBatchActive")).to.equal(false);
  });

  it("rejects payment assets without a configured feed", async function () {
    await startSale();
    await expect(
      presale.connect(buyer).buyWithToken(owner.address, 1)
    ).to.be.revertedWith("VoinPresale: payment token not configured");
  });
});
