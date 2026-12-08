# Customer Center data foundation

**Status:** schema foundation only. It is not connected to a live database or customer authentication.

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
Set `CUSTOMER_CENTER_DATABASE_URL` only in the hosting provider's encrypted environment-variable settings. Never commit it or paste it into chat. The server must use TLS, a least-privilege database role, and a connection pool. Do not expose this variable to browser/client bundles.

## Authentication contract (next implementation stage)
1. Verify the existing server-issued customer session or integrate a reviewed identity provider.
2. Resolve the verified `(auth_provider, auth_subject)` pair to `customer_accounts.id`.
3. Every Inbox read and mark-read operation must derive `account_id` from the verified server session, never from a browser-supplied account ID.
4. Staff publishing must use a separate staff role and server-side authorization.
5. Use secure, HttpOnly, SameSite cookies, CSRF protection where needed, rate limits, session revocation, and audit events.

The current wallet-authentication module is not automatically a customer web session. Do not connect it to this schema until its identity lifecycle, persistence, session handling, and authorization have been independently reviewed.

## Inbox query behavior
- Return only published messages that are not expired.
- Include project-wide notices and notices targeted to the authenticated account.
- Join `inbox_reads` for the current account to compute read/unread.
- Mark-read uses an idempotent insert keyed by `(message_id, account_id)`.
- A customer cannot select another account's ID or read another customer's targeted notices.

## Explicit exclusions
No payment, wallet connection, bridge, RPC, blockchain verification, purchase history, VOIN balance, entitlement, token allocation, claim, or refund records are created by this migration. Those require a separately reviewed authoritative ledger and are not part of the Customer Center profile/Inbox database.
