# VOIN Testnet Backend Connection and Mainnet Readiness

Date: 2026-12-09
Working branch: `audit/testnet-backend-hardening-20261209`

## Safety boundary

- This branch and its backend are BSC Testnet-only (Chain ID 97).
- Do not point it at a Mainnet database, RPC, contract, or Treasury.
- Do not deploy this branch to the Render service currently labelled Production.
- The legacy `/api/buy` endpoint remains disabled.
- Test ledger rows must be synthetic and must never be represented as real investor purchases.

## Testnet backend environment

The dedicated Testnet backend service must have these server-side environment variables:

| Variable | Required value |
|---|---|
| `CUSTOMER_CENTER_DATABASE_URL` | Neon connection string for project `voin-customer-center`, branch `customer-center-security-test`, database `voin_customer_center` |
| `EXPECTED_CHAIN_ID` | `97` |
| `BSC_RPC_URL` | BSC Testnet RPC URL |
| `VOIN_PRESALE_CONTRACT` | Exact deployed Testnet presale contract address; leave unset until verified |
| `TREASURY_ADDRESS` | Exact Testnet Treasury address; leave unset until verified |
| `API_CORS_ALLOWED_ORIGINS` | Exact HTTPS origin(s) of the Testnet dashboard, comma-separated |
| `CUSTOMER_SESSION_COOKIE_SECURE` | `true` |

Never put the Neon connection string in frontend JavaScript, `contract_config.js`, GitHub, or browser storage. Use the Neon pooled connection string where appropriate and keep credentials in the backend service's secret environment.

The current code accepts `VOIN_CUSTOMER_DATABASE_URL` only as a compatibility fallback. Prefer `CUSTOMER_CENTER_DATABASE_URL`.

## Dashboard-to-backend routing

The dashboard reads `window.VOIN_API_BASE_URL` or `VOIN_PRESALE_CONFIG.apiBaseUrl`. The current checked-in `apiBaseUrl` is intentionally blank. Configure the dashboard build/runtime to use only the dedicated Testnet backend URL.

Do not use `https://voin-customer-auth-preview.onrender.com/` as a Testnet target until its Render environment is verified: the Render workspace previously showed that service under an environment labelled Production. Its name containing "preview" is not proof that it is isolated.

## Database verification completed

The dedicated Neon branch `customer-center-security-test` is non-default and contains the `customer_center` schema, wallet-authentication functions, `wallet_auth_attempts`, and `investor_ledger`.

A synthetic ledger insert/read/delete round-trip was executed on this branch using Chain ID 97. The inserted row was read back with the expected wallet, batch, transaction hash, and amount fields, then deleted. The verification query returned zero remaining rows for the synthetic transaction.

This validates the Neon SQL table round-trip, not the deployed Flask application's live connectivity. Runtime validation still requires the dedicated Testnet backend service to receive the Neon connection string and be restarted/redeployed in an isolated Testnet environment.

## Mainnet preparation (dormant only)

The frontend config already contains a BSC Mainnet network descriptor (Chain ID 56), Mainnet RPC/explorer metadata, and known token metadata. Contract addresses are blank. The current server branch rejects any `EXPECTED_CHAIN_ID` other than 97, and the current ledger constraint only accepts Chain ID 97.

Before any Mainnet environment is considered:
1. Create a separate Mainnet backend service and separate production change review; do not reuse the Testnet service.
2. Provision a separately controlled Neon Mainnet database/branch and design its ledger schema for Chain ID 56. Do not point Mainnet at the Testnet ledger because its database constraint is `chain_id = 97`.
3. Use the same EVM wallet address as the user's identity across networks; Chain ID, transaction hash, RPC, contract, payment token, and ledger record identify the network activity. The same address does not imply the same balance or assets.
4. Pin and independently verify Mainnet token, presale, vesting, Treasury, and event-topic addresses before any verifier is implemented.
5. Implement and test Mainnet-specific authentication domain/chain binding and transaction verification in a separate reviewed change.
6. Keep all purchase/payment routes disabled unless a separate, explicit authorization and safety review approves the scope.

No Mainnet database, credentials, contract, or live transaction path is configured by this document.
