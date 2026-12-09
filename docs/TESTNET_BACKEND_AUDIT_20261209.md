# VOIN Test Environment Backend Audit — 2026-12-09

## Scope and safety boundary

- Repository: `HobbiGo/VOIN`
- Audit baseline: `feature/wallet-customer-session-20261208`
- Isolated work branch: `audit/testnet-backend-hardening-20261209`
- This report records static source findings only. No live database, wallet, RPC, or Render environment has been accessed.
- Do not merge this branch into `main`, change Render Production, deploy contracts, accept payments, or enable the presale as part of this work.
- All integration tests must use mocks or a designated BSC Testnet deployment and test assets only. Do not use real funds.

## Confirmed findings from source review

### 1. Wallet authentication and API access

- `node.py` defines `_is_authorized()` so that it returns `True` when `API_TOKEN` is empty. This is fail-open behavior for routes that rely on this helper.
- `node.py` applies `CORS(app)` globally with default permissive behavior. The customer-auth endpoints separately validate Origin, but this does not narrow CORS behavior for the rest of the application.
- Customer wallet authentication reads `VOIN_CUSTOMER_DATABASE_URL`. The customer-center foundation document specifies `CUSTOMER_CENTER_DATABASE_URL`. The names are inconsistent and must be reconciled without printing or exposing secret values.
- Wallet challenge/verify/session code calls database functions including `resolve_customer_session`, `create_wallet_auth_challenge`, `consume_wallet_auth_attempt`, `get_wallet_auth_challenge`, `consume_wallet_auth_challenge`, `get_or_create_wallet_account`, `create_customer_session`, and `revoke_customer_session`. These function definitions are not present in the inspected `migrations/001_customer_center.sql`.
- The migration creates account, inbox, and audit tables only. Its own documentation says it is a schema foundation, not a live connected database.

### 2. Presale API and authoritative data

- `GET /api/presale-stats` reads from the process-local `presale_state` object in `node.py`, not from an authoritative persistent investor ledger.
- `POST /api/buy` is deliberately disabled and returns HTTP 503. Keep this fail-closed behavior. Do not re-enable it during this audit.
- The legacy `BlockchainState` purchase counters and history are in-memory and must not be treated as confirmed investor records.
- The current dashboard contains browser-local storage history and computes user totals from that local history. These values are not authoritative database records.

### 3. Chain / contract verification configuration

- `node.py` defaults `EXPECTED_CHAIN_ID` to 56 (BSC Mainnet) and `BSC_RPC_URL` to the BSC Mainnet RPC.
- `presale_contract.py` defaults its RPC URL to the BSC Testnet RPC, while its expected chain ID is supplied separately. This creates a Mainnet/Testnet mismatch risk unless all values are explicitly configured together.
- `contract_config.js` defines both BSC Mainnet (56) and BSC Testnet (97), but contract addresses are blank in the checked-in config.
- `presale_contract.py` permits an empty event topic configuration; when empty, its parser does not enforce the configured `TokensPurchased` event topic.
- The verifier only filters by contract address when `self.presale_contract` is truthy. An empty contract address therefore removes an essential source-authenticity check.
- The verifier accepts a parsed batch ID only when it is in range later in processing; invalid batch IDs should be rejected at verification time.
- The verifier checks a successful receipt and event fields, but the deployment-specific contract address, exact event ABI/topic, payment token, and token decimals must be pinned and validated before any result can be trusted.

## Required remediation sequence

1. Make internal API authorization fail closed when the required secret is absent; add tests for absent, incorrect, and correct tokens.
2. Replace permissive global CORS with an explicit allowlist or same-origin-only behavior. Keep the customer-auth Origin check and add tests.
3. Reconcile the Customer Center database variable name and add a startup/readiness check that reports configuration presence only, never secret values.
4. Add reviewed PostgreSQL migrations/functions for the exact wallet-auth lifecycle, with transaction-safe one-time challenge consumption, expiry, rate limiting, session hashing, revocation, and least-privilege access. Do not apply migrations to an unknown or production database.
5. Pin Testnet configuration as a single coherent profile (RPC + chain ID + contract address + event signature + payment token configuration). Fail closed if any required field is missing or points to Mainnet in the test profile.
6. Harden event verification: require exact contract address and event topic, validate ABI shape, buyer, batch range, payment token, receipt status, chain ID, and transaction uniqueness.
7. Design investor history around an authoritative append-only ledger keyed by verified transaction hash and chain ID. Browser local storage must never determine totals, ranking, balances, or entitlements.
8. Add mocked unit/integration tests first. Only then run a Testnet smoke test with test assets and a designated test contract.
9. Keep `/api/buy` disabled unless a separately reviewed and approved test-only implementation is ready. No real-money flow is in scope.

## Acceptance criteria

- Missing or invalid API credentials are rejected.
- Unapproved browser origins cannot read or invoke protected APIs.
- Customer auth fails safely and clearly when the database or required SQL functions are absent.
- A wallet session is created only after a valid signature for a fresh, unexpired, one-time challenge.
- Session tokens are stored hashed in the database; cookies are HttpOnly, Secure, SameSite, and revocable.
- Testnet verifier rejects wrong chain, missing contract address, missing/wrong event topic, wrong buyer, invalid batch, failed receipt, and duplicate transaction.
- Investor totals and history are computed from persistent verified ledger rows, not browser storage or process memory.
- No purchase endpoint accepts payment or claims a successful purchase in this audit branch.
- `main` and Render Production remain unchanged.

## Environment verification still required

The following cannot be confirmed from repository source alone and must be checked in the designated test environment without exposing secret values:

- Render service's actual deployed commit and branch.
- Presence (not value) of `VOIN_CUSTOMER_DATABASE_URL` / `CUSTOMER_CENTER_DATABASE_URL`, `API_TOKEN`, `BSC_RPC_URL`, `EXPECTED_CHAIN_ID`, `VOIN_PRESALE_CONTRACT`, and event topic configuration.
- Neon project/branch identity and whether it is an isolated test database.
- Actual PostgreSQL schema/functions installed.
- Runtime RPC chain ID and deployed Testnet contract bytecode/address.


## Implementation status — isolated branch

- `_is_authorized()` fails closed when `API_TOKEN` is absent.
- Global CORS is replaced by an exact `API_CORS_ALLOWED_ORIGINS` allowlist; an empty list does not enable cross-origin access. Wallet-auth Origin checks use the same allowlist (with the legacy variable as fallback).
- `CUSTOMER_CENTER_DATABASE_URL` is the canonical Neon variable; `VOIN_CUSTOMER_DATABASE_URL` remains a compatibility fallback.
- Node startup rejects a non-97 expected chain ID and a known BSC Mainnet RPC URL. No checked-in Mainnet contract fallback is used.
- `presale_contract.py` fails closed unless chain ID 97, a configured contract address, and the exact event topic are present. It checks contract source, event topic/layout, log index, buyer, batch range, nonzero amounts, receipt status, and block timestamp.
- Migration `002_testnet_auth_and_investor_ledger.sql` defines the wallet-auth challenge/session lifecycle and the append-only Testnet ledger.
- Authenticated endpoints expose ledger-backed investor history and aggregate stats. A separate Testnet-only endpoint can verify an already-existing transaction hash against the authenticated wallet before recording its verified event. It does not initiate a transaction or accept payment.
- The dashboard uses signed wallet authentication, checks the browser wallet is on chain ID 97, and reads history from the server ledger. Browser local storage is not treated as investor evidence.
- `/api/buy` remains disabled.

## Automated validation

GitHub Actions completed successfully for code commit `9c74355978d902efcda39738a3107717abf3c5ef`: push run 886 and draft-PR run 887 both passed. The workflow completed the three Node simulator checks and the full Python pytest suite, including the new fail-closed auth and Testnet verifier tests. This is automated repository validation only; it does not replace Neon/RPC runtime integration.

## Remaining blockers before runtime integration

- No Neon database has been inspected or migrated. The operator must first confirm a dedicated Testnet Neon project/branch and run migrations 001 and 002 there.
- `VOIN_PRESALE_CONTRACT` and `VOIN_TOKENS_PURCHASED_TOPIC0` must be set from the actual deployed Testnet contract and its verified ABI. The checked-in Testnet contract address remains blank by design.
- `BSC_RPC_URL` and `EXPECTED_CHAIN_ID=97` must be configured in the dedicated Testnet backend.
- `API_CORS_ALLOWED_ORIGINS` must contain the exact dashboard preview origin. `contract_config.js` has `apiBaseUrl` intentionally blank until a dedicated Testnet backend exists. Do not point it at the Render service currently labelled Production.
- No Render deploy, Neon migration, wallet login against a live DB, RPC receipt lookup, or Testnet smoke test has been performed.

The branch and draft PR are not deployment approval. Keep the PR in draft and do not merge until runtime environment identity and all integration checks are verified.


## Neon Testnet branch verification — 2026-12-09

Neon access was confirmed through the connected Neon integration.

- Project: `voin-customer-center` (`jolly-cloud-20783319`), AWS Singapore region.
- Test branch: `customer-center-security-test` (`br-proud-band-biieqm0t`), non-default branch, parent `main`.
- Database: `voin_customer_center`.
- The default Neon `main` branch was inspected read-only and left unchanged. It contains only the `public` schema.
- The Test branch already contained the customer account, wallet challenge, and session tables/functions. Its challenge table used `consumed_at` and `verify_attempts`, not the column names in the first draft of migration 002. Migration 002 was reconciled to the actual schema before execution.
- The reconciled migration 002 was applied transactionally to `customer-center-security-test` only. Post-migration catalog checks confirm the new `wallet_auth_attempts` and `investor_ledger` tables and all eight wallet-auth/session functions.
- Post-migration row counts: investor ledger 0, auth attempts 0, challenges 0, sessions 0. No investor or wallet data was inserted.
- No Render service, Neon default branch, or Production database was modified.

Runtime API-to-Neon integration remains pending because the dedicated Testnet backend URL and its environment variables have not been configured or verified. The ledger is provisioned but intentionally empty. No purchase/payment endpoint was enabled.
