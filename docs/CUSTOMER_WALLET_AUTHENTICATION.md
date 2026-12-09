# VOIN Customer Wallet Authentication

This change replaces browser-stored wallet identity with a server-verified login session.

## Authentication flow

1. The browser requests a short-lived challenge from `POST /api/customer-auth/challenge`.
2. The server stores the challenge in Neon and returns a domain-bound message.
3. The wallet signs that message with EIP-191 `personal_sign`. The message explicitly says it does not authorize a transaction, token approval, or transfer.
4. The server verifies the recovered signer against the requested wallet address, enforces challenge expiry and one-time use, then provisions/loads the wallet account.
5. The server creates a cryptographically random session token, stores only its SHA-256 hash in Neon, and sets the raw token in an HttpOnly, SameSite=Lax cookie.
6. Customer Account Center calls the session endpoint. The server resolves the cookie, sets `app.customer_account_id` transaction-locally, and reads only the current account under RLS.

No wallet address in browser storage is accepted as authentication. Manual address entry remains a form value only. The frontend does not store the session token or private wallet material.

## Files

- `node.py`: challenge, signature verification, session, logout, and current-account endpoints.
- `index.html`: wallet sign-in by message signature; removes localStorage wallet identity and fake local purchase records.
- `customer-account-center.html`: requires a verified server session before showing the account workspace.
- `migrations/003_customer_wallet_sessions.sql`: challenge and session storage plus narrowly scoped database functions.
- `requirements.txt`: adds psycopg 3.

The existing signature recovery implementation in `security/signatures.py` is reused. The browser never submits a transaction, token approval, or transfer request as part of login.

## Database setup

Apply migrations in order on the intended VOIN Customer Center branch:

1. `migrations/001_customer_center.sql`
2. `migrations/002_customer_center_security.sql`
3. `migrations/003_customer_wallet_sessions.sql`

Before migration 002/003, create the dedicated `voin_customer_api` database role on that branch. It must be a non-superuser, non-owner, non-`BYPASSRLS` role. Do not reuse `voin_app` if its `rolbypassrls` flag is true. The role receives only schema usage, customer-scoped SELECT, inbox-read INSERT, and EXECUTE on the authentication functions.

Migration 003 was applied to the isolated Neon test branch `customer-center-security-test` for schema validation. It has **not** been applied to the VOIN project's default branch.

## Server environment

Configure these values privately in the hosting provider's encrypted environment settings:

- `VOIN_CUSTOMER_DATABASE_URL`: connection string for the dedicated `voin_customer_api` role on the intended branch. Never use a browser-visible variable or commit this value.
- `CUSTOMER_SESSION_COOKIE_SECURE=true`: required for HTTPS production.
- `CUSTOMER_AUTH_ALLOWED_ORIGINS`: optional comma-separated exact website origins, for example `https://your-voin-domain.example`. Wildcards are not supported.

For local HTTP-only development, `CUSTOMER_SESSION_COOKIE_SECURE=false` may be used in a local environment only. Do not carry that setting into production.

The API fails closed when `VOIN_CUSTOMER_DATABASE_URL` is missing. The database password and raw session token must never appear in logs or client JSON.

## Security boundaries and remaining work

- Challenge lifetime: 5 minutes.
- Challenge creation limit: 10 per wallet per 5 minutes.
- Signature verification attempts: maximum 5 per challenge.
- Session lifetime: 7 days; logout revokes the server-side session.
- Session cookie: HttpOnly, SameSite=Lax, Secure in production.
- Challenge and session tables have no direct grants to the application role; narrowly scoped SECURITY DEFINER functions perform required operations.
- Customer profile reads remain subject to row-level security. Account context is set transaction-locally only after resolving a valid server-side session.
- The `voin_customer_api` role must not own the customer tables or bypass RLS.

Not yet implemented: live Inbox retrieval/read receipts, authoritative purchase history, reconciled entitlement/allocation records, claims, staff/admin tools, MFA, and account recovery. Those sections remain clearly marked as preview and must not be interpreted as financial records.

## Verification status

- Static review of the changed routes and frontend flow: completed.
- Migration execution on isolated Neon test branch: completed.
- End-to-end browser wallet signing and cookie session test: pending.
- Production environment configuration: pending.
- Default branch migration and production deployment: intentionally not performed.

Use a test wallet/account only for the browser sign-in check. Never share a seed phrase or private key, and never sign a transaction to test login.
