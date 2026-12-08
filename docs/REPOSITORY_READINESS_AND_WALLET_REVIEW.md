# VOIN Repository Readiness & Wallet Review

Status: static source review only. This document is a defensive engineering checklist, not approval to open a sale, accept payments, or deploy to a production network.

Reviewed refs:
- Main project: `HobbiGo/VOIN`, branch `feature/docs-tokenomics-dec06`
- Security prototype: `HobbiGo/voin-newproject-security`, branch `main`
- Review date: 8 December 2026

## 1. Scope and safety boundary

This review records consistency and security issues visible in repository files. It does not execute contracts, connect to a wallet, send transactions, inspect private deployment settings, or prove the state of any live network.

For now, changes should remain documentation and non-transactional local/Testnet test planning. Do not use this checklist as a launch authorization. No real funds or wallet secrets should be used during testing.

## 2. Main VOIN repository: high-priority consistency findings

### 2.1 Presale contract vs deployment script

The constructor in `voinpresale.sol` currently accepts three arguments:
- treasury address;
- vesting contract address;
- initial BNB/USD value.

The current `scripts/deploy.js` passes five arguments, including a token address and a batch-price array. The script also calls `vesting.setPresaleContract(...)` and `presale.configurePaymentToken(...)`; those function names are not present in the reviewed `voinvesting.sol` and `voinpresale.sol`. The reviewed contracts instead expose different interfaces.

**Status: BLOCKER — deployment script and Solidity interfaces are inconsistent.** Do not run the deployment script. Resolve this mismatch in a separate reviewed change and validate it with local compilation/tests only.

### 2.2 Automated contract tests

The current `tests/VOINPresale.test.js` references a `MockERC20` factory and constructor/function shapes that do not match the reviewed repository contract interfaces. The test also expects revert messages that differ from the current Solidity source.

**Status: BLOCKER — current test file is not reliable evidence that these contracts compile or behave as expected.** First align test fixtures and interfaces, then run the suite locally. Do not infer success from test names or comments.

### 2.3 Vesting implementation vs agreed three-Term concept

The reviewed `voinvesting.sol` implements one global linear vesting schedule, not three independently claimable Terms. It has no overall 12-month three-Term enforcement, no official distribution-start finalization, and no dedicated reconciliation lifecycle.

The current `voinpresale.sol` records allocations in Vesting during purchases. That is not equivalent to final reconciliation after the sale period.

**Status: BLOCKER — current contracts do not implement the agreed three-Term specification.** Term percentages and schedule remain intentionally unspecified. No contract change should encode assumed values.

### 2.4 Website wallet connection — static code findings

The reviewed `index.html` wallet flow has several issues:
- Wallet buttons share a generic `window.ethereum` account request; provider-specific selection is not actually implemented for each displayed provider.
- The WalletConnect label does not establish a WalletConnect session in the reviewed code.
- If no injected provider/account is available, the code can accept a manually typed address or fall back to a fixed example address, then display a success/“Connected” state.
- The selected address/provider is stored in `localStorage`; this is a UI preference, not proof of an authenticated wallet session.
- The reviewed flow does not demonstrate a chain-ID check or a verified chain-switch flow before declaring the wallet connected.
- The presale page's `buyTokens()` submits a request to a backend `/api/buy` endpoint. Static inspection alone does not prove that this endpoint creates a valid on-chain transaction or reconciles its receipt safely.

**Status: BLOCKER — the current UI “Connected” state must not be treated as proof of a real wallet connection or signed ownership.** Wallet connection testing must distinguish:
1. address typed manually (display-only, never authenticated);
2. injected provider account access;
3. signed-message ownership verification, if the application requires authentication;
4. expected chain ID;
5. actual transaction receipt and on-chain event verification.

A real WalletConnect integration, if desired, needs its own supported provider/session implementation and explicit disconnect/session lifecycle. Do not request seed phrases or private keys.

### 2.5 Contract configuration

The reviewed `contract_config.js` has empty VOIN contract addresses for both BSC Mainnet and BSC Testnet. The configuration alone cannot prove that any contract has been deployed or verified.

The configuration also contains a presale schedule beginning 1 December 2026, while the repository README still describes the project as development/Testnet and explicitly says it is not an active sale announcement.

**Status: NOT VERIFIED — no live contract address or live sale state is established by these files.** Keep the project status clearly labelled as development/testing until independently verified.

## 3. Separate security prototype repository

The security prototype `HobbiGo/voin-newproject-security` is not interchangeable with the main VOIN contracts and should not be merged or used as a replacement without a full compatibility review.

Static review of `server.js` found:
- a hard-coded JWT signing secret;
- a deterministic demo wallet key and fixed demo PIN;
- permissive wildcard CORS;
- static serving from the repository root, which risks exposing repository files such as the committed database file;
- a server-side demo wallet used to sign transactions rather than a user's independently controlled wallet.

**Status: CRITICAL SECURITY BLOCKERS — do not expose this prototype as a production service or connect it to real funds.** Keep it isolated. A future hardening review should remove embedded credentials, use managed secrets, restrict CORS, serve only an explicit public directory, remove demo signing credentials, and review authentication/authorization and database access.

The repository also contains a committed `node_modules/` directory and a database file. These should be assessed for repository hygiene and data exposure; do not delete or rewrite them as part of this documentation-only pass.

## 4. Wallet and website test plan (non-transactional)

Run only in a local browser or a dedicated Testnet environment with a test wallet and no real funds.

- [ ] No injected wallet: UI must remain disconnected; no sample address may be represented as connected.
- [ ] Manual address entry: clearly label as an address-only display; it must not grant authenticated access or enable transaction actions.
- [ ] User rejects connection: remain disconnected and show a neutral cancellation state.
- [ ] Injected wallet connects: display the provider-returned address only after successful provider response.
- [ ] Account changes: update the displayed address and invalidate any stale session state.
- [ ] Provider disconnects: clear connected state and disable wallet-dependent actions.
- [ ] Wrong network: show the actual chain and a clear unsupported-network state; do not imply readiness.
- [ ] WalletConnect selection: only show connected after a real WalletConnect session is established.
- [ ] Page refresh: re-check provider/session state; do not trust localStorage as proof of connection.
- [ ] Transaction receipt: test-only flow must distinguish submitted, pending, confirmed, reverted, and not-found states.
- [ ] Backend response: verify server-side validation and transaction/event reconciliation; never trust client-submitted wallet address or amount by itself.

No purchase, approval, transfer, claim, or other token-moving action is part of this checklist.

## 5. Safe order of remaining engineering work

1. Keep the three-Term percentages and exact calendar schedule unset until the authoritative specification is approved.
2. Reconcile the README, tokenomics source, Presale/Vesting specification, and website wording.
3. Align deployment scripts, contract ABIs, Solidity interfaces, and test fixtures without running deployment.
4. Repair the wallet connection state machine and add non-transactional browser tests.
5. Review backend API validation, authentication, event/receipt verification, and security controls.
6. Run local compile, static analysis, and unit tests; record exact results and failures.
7. Obtain independent smart-contract security and legal review before any production decision.

## 6. Explicitly not completed

- No Solidity code or payment logic changed.
- No deployment script was run.
- No wallet was connected or authenticated.
- No contract address was verified on-chain.
- No purchase, approval, transfer, or claim transaction was sent.
- No Mainnet deployment or sale activation was performed.
- No security prototype files were modified.
