const { expect } = require("chai");
const { ethers, network } = require("hardhat");
const { time } = require("@nomicfoundation/hardhat-network-helpers");

describe("VOIN security suite", function () {
  const PRESALE_START = 1796083200;
  const PRESALE_ALLOCATION = ethers.parseUnits("156000000", 18);
  const MAX_VESTING = ethers.parseUnits("156000000", 18);
  const MAX_AGE = 24 * 60 * 60;
  const USD_BNB_ANSWER = 600n * 10n ** 8n;

  let owner, nextOwner, buyer, treasury;
  let token, vesting, presale, bnbFeed, paymentFeed, paymentToken;

  beforeEach(async function () {
    await network.provider.send("hardhat_reset");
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
    vesting = await Vesting.deploy(await token.getAddress());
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
    await time.increase(60);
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

  it("blocks BNB and ERC20 purchases while paused and resumes after unpause", async function () {
    await startSale();
    const bnbAmount = ethers.parseEther("0.1");
    const tokenAmount = 50n * 10n ** 6n;

    await expect(presale.connect(buyer).setPaused(true))
      .to.be.revertedWith("VoinPresale: not owner");

    await presale.setPaused(true);
    expect(await presale.paused()).to.equal(true);

    await expect(
      presale.connect(buyer).buyWithBNB({ value: bnbAmount })
    ).to.be.revertedWith("VoinPresale: paused");

    await paymentToken.connect(buyer).approve(await presale.getAddress(), tokenAmount);
    await expect(
      presale.connect(buyer).buyWithToken(await paymentToken.getAddress(), tokenAmount)
    ).to.be.revertedWith("VoinPresale: paused");

    expect(await paymentToken.balanceOf(treasury.address)).to.equal(0n);
    expect(await vesting.totalAllocated()).to.equal(0n);

    await presale.setPaused(false);
    expect(await presale.paused()).to.equal(false);
    await expect(
      presale.connect(buyer).buyWithBNB({ value: bnbAmount })
    ).to.emit(presale, "TokensPurchased");
  });

  it("records BNB purchase using a fresh Chainlink-style USD feed", async function () {
    await startSale();
    const bnbAmount = ethers.parseEther("0.1");
    await expect(presale.connect(buyer).buyWithBNB({ value: bnbAmount }))
      .to.emit(presale, "TokensPurchased");
    const schedule = await vesting.schedules(buyer.address);
    expect(schedule.totalAllocated).to.equal(ethers.parseUnits("6000", 18));
    expect(await presale.walletSpentInBatchUsd(1, buyer.address)).to.equal(ethers.parseUnits("60", 18));
  });

  it("allows a separate BNB payer and beneficiary and records both addresses", async function () {
    await startSale();
    const bnbAmount = ethers.parseEther("0.1");
    const expectedVoin = ethers.parseUnits("6000", 18);

    const tx = await presale.connect(buyer).buyWithBNBFor(nextOwner.address, { value: bnbAmount });
    const receipt = await tx.wait();
    const purchaseLog = receipt.logs
      .map((log) => { try { return presale.interface.parseLog(log); } catch { return null; } })
      .find((log) => log && log.name === "TokensPurchasedFor");
    expect(purchaseLog.args.payer).to.equal(buyer.address);
    expect(purchaseLog.args.beneficiary).to.equal(nextOwner.address);
    expect(purchaseLog.args.paymentToken).to.equal(ethers.ZeroAddress);
    expect(purchaseLog.args.amountPaidRaw).to.equal(bnbAmount);
    expect(purchaseLog.args.usdValue).to.equal(ethers.parseUnits("60", 18));
    expect(purchaseLog.args.voinAmount).to.equal(expectedVoin);
    expect(purchaseLog.args.batchId).to.equal(1n);

    expect((await vesting.schedules(nextOwner.address)).totalAllocated).to.equal(expectedVoin);
    expect((await vesting.schedules(buyer.address)).totalAllocated).to.equal(0n);
    expect(await presale.walletSpentInBatchUsd(1, nextOwner.address)).to.equal(ethers.parseUnits("60", 18));
    expect(await presale.walletSpentInBatchUsd(1, buyer.address)).to.equal(0n);
    expect(await presale.totalPurchasedVoinByWallet(nextOwner.address)).to.equal(expectedVoin);
    expect(await presale.totalPurchasedVoinByWallet(buyer.address)).to.equal(0n);
  });

  it("applies purchase limits to the beneficiary across different payer wallets", async function () {
    await startSale();
    const firstPayment = ethers.parseEther("10"); // $6,000 at the test feed price
    const secondPayment = ethers.parseEther("7"); // $4,200; cumulative exceeds the $10,000 limit
    await presale.connect(buyer).buyWithBNBFor(nextOwner.address, { value: firstPayment });
    await expect(
      presale.connect(treasury).buyWithBNBFor(nextOwner.address, { value: secondPayment })
    ).to.be.revertedWith("VoinPresale: wallet batch limit exceeded");
    expect(await presale.walletSpentInBatchUsd(1, nextOwner.address)).to.equal(ethers.parseUnits("6000", 18));
    expect(await vesting.schedules(nextOwner.address).then(s => s.totalAllocated)).to.equal(ethers.parseUnits("600000", 18));
  });

  it("allows an ERC20 payer to assign allocation to another beneficiary", async function () {
    await startSale();
    const amount = 50n * 10n ** 6n;
    await paymentToken.connect(buyer).approve(await presale.getAddress(), amount);
    const tx = await presale.connect(buyer).buyWithTokenFor(await paymentToken.getAddress(), amount, nextOwner.address);
    const receipt = await tx.wait();
    const purchaseLog = receipt.logs
      .map((log) => { try { return presale.interface.parseLog(log); } catch { return null; } })
      .find((log) => log && log.name === "TokensPurchasedFor");
    expect(purchaseLog.args.payer).to.equal(buyer.address);
    expect(purchaseLog.args.beneficiary).to.equal(nextOwner.address);
    expect(purchaseLog.args.paymentToken).to.equal(await paymentToken.getAddress());
    expect(purchaseLog.args.amountPaidRaw).to.equal(amount);
    expect(purchaseLog.args.usdValue).to.equal(ethers.parseUnits("50", 18));
    expect(purchaseLog.args.voinAmount).to.equal(ethers.parseUnits("5000", 18));
    expect(purchaseLog.args.batchId).to.equal(1n);
    expect((await vesting.schedules(nextOwner.address)).totalAllocated).to.equal(ethers.parseUnits("5000", 18));
    expect((await vesting.schedules(buyer.address)).totalAllocated).to.equal(0n);
  });

  it("rejects zero, presale, and vesting contract beneficiaries", async function () {
    await startSale();
    await expect(presale.connect(buyer).buyWithBNBFor(ethers.ZeroAddress, { value: ethers.parseEther("0.1") }))
      .to.be.revertedWith("VoinPresale: zero beneficiary");
    await expect(presale.connect(buyer).buyWithBNBFor(await presale.getAddress(), { value: ethers.parseEther("0.1") }))
      .to.be.revertedWith("VoinPresale: invalid beneficiary");
    await expect(presale.connect(buyer).buyWithBNBFor(await vesting.getAddress(), { value: ethers.parseEther("0.1") }))
      .to.be.revertedWith("VoinPresale: invalid beneficiary");
  });

  it("rejects oracle configurations above the one-day maximum age", async function () {
    await expect(
      presale.setPaymentTokenFeed(
        await paymentToken.getAddress(),
        await paymentFeed.getAddress(),
        MAX_AGE + 1
      )
    ).to.be.revertedWith("VoinPresale: max age too high");

    const Presale = await ethers.getContractFactory("VoinPresale");
    await expect(
      Presale.deploy(
        treasury.address,
        await vesting.getAddress(),
        await bnbFeed.getAddress(),
        MAX_AGE + 1
      )
    ).to.be.revertedWith("VoinPresale: max age too high");
  });

  it("rejects oracle addresses without deployed contract code", async function () {
    const Presale = await ethers.getContractFactory("VoinPresale");
    await expect(
      Presale.deploy(
        treasury.address,
        await vesting.getAddress(),
        owner.address,
        MAX_AGE
      )
    ).to.be.revertedWith("VoinPresale: feed is not contract");
  });

  it("rejects oracle rounds with zero roundId or an incomplete answeredInRound", async function () {
    await startSale();
    await bnbFeed.setRoundData(2, 1);
    await expect(
      presale.connect(buyer).buyWithBNB({ value: ethers.parseEther("0.1") })
    ).to.be.revertedWith("VoinPresale: invalid oracle round");

    await bnbFeed.setRoundData(0, 0);
    await expect(
      presale.connect(buyer).buyWithBNB({ value: ethers.parseEther("0.1") })
    ).to.be.revertedWith("VoinPresale: invalid oracle round");
  });

  it("rejects a Presale vesting address without deployed contract code", async function () {
    const Presale = await ethers.getContractFactory("VoinPresale");
    await expect(
      Presale.deploy(treasury.address, owner.address, await bnbFeed.getAddress(), MAX_AGE)
    ).to.be.revertedWith("VoinPresale: vesting is not contract");
  });

  it("rejects a Vesting token address without deployed contract code", async function () {
    const Vesting = await ethers.getContractFactory("VoinVesting");
    await expect(
      Vesting.deploy(owner.address)
    ).to.be.revertedWith("VoinVesting: token is not contract");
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
    expect((await vesting.schedules(buyer.address)).totalAllocated).to.equal(ethers.parseUnits("5000", 18));
  });

  it("does not permit an administrator to skip presale batches", async function () {
    expect(await presale.currentBatch()).to.equal(1n);
    expect((await presale.batches(2))[3]).to.equal(false);
    expect(presale.interface.fragments.some((f) => f.type === "function" && f.name === "setBatchActive")).to.equal(false);
  });


  it("distributes buyer allocation in immutable 40/30/30 terms within 12 months", async function () {
    await startSale();
    await presale.connect(buyer).buyWithBNB({ value: ethers.parseEther("0.1") });
    const total = ethers.parseUnits("6000", 18);

    await time.increaseTo(1861919999 + 1);
    const start = 1861919999 + 100;
    const term2 = start + 120 * 24 * 60 * 60;
    const term3 = start + 365 * 24 * 60 * 60;

    await expect(vesting.configureTermSchedule(start, start, term2, term3))
      .to.emit(vesting, "TermScheduleConfigured");
    expect(await vesting.termScheduleConfigured()).to.equal(true);
    expect(await vesting.termAllocation(buyer.address, 1)).to.equal(total * 40n / 100n);
    expect(await vesting.termAllocation(buyer.address, 2)).to.equal(total * 30n / 100n);
    expect(await vesting.termAllocation(buyer.address, 3)).to.equal(total * 30n / 100n);
    expect(await vesting.termAllocation(buyer.address, 1)
      + await vesting.termAllocation(buyer.address, 2)
      + await vesting.termAllocation(buyer.address, 3)).to.equal(total);

    await expect(vesting.connect(buyer).claimTerm(1))
      .to.be.revertedWith("VoinVesting: term locked");
    await time.increaseTo(start);
    await expect(vesting.connect(buyer).claimTerm(1))
      .to.emit(vesting, "TermClaimed")
      .withArgs(buyer.address, 1, ethers.parseUnits("2400", 18));
    expect(await token.balanceOf(buyer.address)).to.equal(ethers.parseUnits("2400", 18));
    await expect(vesting.connect(buyer).claimTerm(1))
      .to.be.revertedWith("VoinVesting: term already claimed");
    await expect(vesting.connect(buyer).claimTerm(2))
      .to.be.revertedWith("VoinVesting: term locked");

    await time.increaseTo(term2);
    await vesting.connect(buyer).claimTerm(2);
    expect(await token.balanceOf(buyer.address)).to.equal(ethers.parseUnits("4200", 18));

    await time.increaseTo(term3);
    await vesting.connect(buyer).claimTerm(3);
    expect(await token.balanceOf(buyer.address)).to.equal(total);
    expect((await vesting.schedules(buyer.address)).claimed).to.equal(total);
    expect(await vesting.releasableAmount(buyer.address)).to.equal(0);
  });

  it("does not allow term schedule changes or new allocations after finalization", async function () {
    await startSale();
    await presale.connect(buyer).buyWithBNB({ value: ethers.parseEther("0.1") });
    await time.increaseTo(1861919999 + 1);
    const start = 1861919999 + 100;
    const term2 = start + 100 * 24 * 60 * 60;
    const term3 = start + 200 * 24 * 60 * 60;
    await vesting.setAllocator(owner.address, true);
    await vesting.configureTermSchedule(start, start, term2, term3);

    await expect(vesting.configureTermSchedule(start, start, term2, term3))
      .to.be.revertedWith("VoinVesting: schedule already configured");
    await expect(vesting.addAllocation(buyer.address, 1, 1))
      .to.be.revertedWith("VoinVesting: allocations finalized");
  });

  it("rejects a third term beyond the 12-month distribution limit", async function () {
    await time.increaseTo(1861919999 + 1);
    const start = 1861919999 + 100;
    await expect(
      vesting.configureTermSchedule(
        start,
        start,
        start + 100 * 24 * 60 * 60,
        start + 366 * 24 * 60 * 60
      )
    ).to.be.revertedWith("VoinVesting: exceeds 12 months");
  });

  it("does not permit vesting configuration before presale closes", async function () {
    const start = (await time.latest()) + 1000;
    await expect(
      vesting.configureTermSchedule(start, start, start + 1000, start + 2000)
    ).to.be.revertedWith("VoinVesting: presale not closed");
  });

  it("rejects payment assets without a configured feed", async function () {
    await startSale();
    await expect(
      presale.connect(buyer).buyWithToken(owner.address, 1)
    ).to.be.revertedWith("VoinPresale: payment token not configured");
  });
});
