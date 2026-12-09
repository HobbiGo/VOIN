# Customer Center data foundation

**Status:** migration 001 is the profile/Inbox foundation. Migration 002 adds Testnet-only wallet challenge/session functions and an append-only verified investor ledger schema. Neither migration has been applied to a live database.

## Included
- `customer_accounts`: internal customer profile linked to an external authentication subject. No passwords or wallet secrets are stored.
- `inbox_messages`: project-wide or account-targeted messages, publication state, category, publisher label, and expiry.
- `inbox_targets`: explicit account targeting for private notices.
- `inbox_reads`: per-account read state.
- `account_audit_events`: minimal account activity audit trail.

## Database boundary
Use a dedicated PostgreSQL database for this customer-center service. Do not point it at `voin.db`, the VOIN chain-state store, or the separate VOINNECT database.

Apply `migrations/001_customer_center.sql` only after the dedicated PostgreSQL provider/project is selected and a backup/empty target is confirmed. The migration is transactional and creates the `customer_center` schema.

## Required server configuration
Set `CUSTOMER_CENTER_DATABASE_URL` only in the hosting provider's encrypted environment-variable settings. The application also accepts legacy `VOIN_CUSTOMER_DATABASE_URL` as a fallback; use the canonical `CUSTOMER_CENTER_DATABASE_URL` going forward. Never commit either value or paste it into chat. The server must use TLS and a dedicated least-privilege Testnet database role. Do not expose the URL to browser/client bundles.

For this isolated branch, configure `EXPECTED_CHAIN_ID=97`, `BSC_RPC_URL` to a BSC Testnet RPC, `VOIN_PRESALE_CONTRACT` to the verified Testnet deployment address, `VOIN_TOKENS_PURCHASED_TOPIC0` to the exact event topic derived from the deployed contract ABI, and `API_CORS_ALLOWED_ORIGINS` to a comma-separated exact origin allowlist. Never use a wildcard origin. The app refuses a non-97 expected chain ID. Do not copy Mainnet addresses or credentials into this environment.

## Authentication contract (next implementation stage)
1. Verify the existing server-issued customer session or integrate a reviewed identity provider.
2. Resolve the verified `(auth_provider, auth_subject)` pair to `customer_accounts.id`.
3. Every Inbox read and mark-read operation must derive `account_id` from the verified server session, never from a browser-supplied account ID.
4. Staff publishing must use a separate staff role and server-side authorization.
5. Use secure, HttpOnly, SameSite cookies, CSRF protection where needed, rate limits, session revocation, and audit events.

Migration 002 defines the database functions consumed by the server wallet-auth flow: challenge creation, rate-limited attempts, one-time challenge consumption, wallet account resolution, hashed session creation/resolution/revocation. It also creates the append-only investor ledger keyed by (chain_id, tx_hash, log_index). Run migrations only against a newly confirmed, dedicated Testnet Neon database, using the dedicated application role. The application does not apply migrations automatically.

## Inbox query behavior
- Return only published messages that are not expired.
- Include project-wide notices and notices targeted to the authenticated account.
- Join `inbox_reads` for the current account to compute read/unread.
- Mark-read uses an idempotent insert keyed by `(message_id, account_id)`.
- A customer cannot select another account's ID or read another customer's targeted notices.

## Explicit exclusions
No payment, wallet connection, bridge, RPC, blockchain verification, purchase history, VOIN balance, entitlement, token allocation, claim, or refund records are created by this migration. Those require a separately reviewed authoritative ledger and are not part of the Customer Center profile/Inbox database.


## Testnet investor ledger boundary

The dashboard now reads investor history and presale statistics from `customer_center.investor_ledger`, not browser local storage or process memory. The ledger is intentionally not populated by the disabled `/api/buy` route. A future ingestion path must independently verify the BSC Testnet receipt, exact contract address, exact event topic, buyer, batch range, payment/token amounts, block timestamp, and duplicate log identity before inserting a row. No browser request may insert or edit ledger records.
