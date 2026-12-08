# VOIN Customer Center Security Baseline

This document describes the database security baseline introduced by
`002_customer_center_security.sql`.

## Controls

- PostgreSQL row-level security (RLS) is enabled and forced on every
  Customer Center table.
- The `voin_customer_api` application role is provisioned as a least-privilege `read_write` role with `NOBYPASSRLS` (not an admin role).
- Customer reads are scoped to the authenticated account ID.
- Published Inbox messages are visible only while published and not expired.
- Customers can create their own read receipts, but cannot write account
  records, publish notices, change targeting, or write audit events.
- Customer-facing grants are limited to schema usage, SELECT, and INSERT
  on read receipts.
- Audit events are readable only by their account owner through the app role.

## Required server-side identity handling

The server must authenticate the session first, resolve the verified identity
to exactly one `customer_center.customer_accounts.id`, and set the context
inside the same database transaction:

```sql
SELECT set_config('app.customer_account_id', $1, true);
```

The third argument `true` makes the setting transaction-local. All subsequent
queries for that request must run in that same transaction.

**Never** accept an account ID from a browser request as the identity source.
Never ship `CUSTOMER_CENTER_DATABASE_URL` or database credentials to browser
code. Use parameterized SQL and server-side authorization on every endpoint.

The custom PostgreSQL setting is an application context, not an independent
authentication system. These policies protect against accidental cross-account
queries when the trusted server sets context correctly; they do not protect
against a compromised backend or leaked database credentials. Strong isolation
requires keeping the database role and context-setting path server-only.

## Not included

This migration does not implement login, session issuance, staff/admin
authorization, account recovery, MFA, rate limiting, or any payment, purchase,
token-balance, allocation, or claim workflow. Staff operations require a
separate narrowly scoped role and authorization design before implementation.

## Verification

Run tests on an isolated Neon branch before applying this migration to the
project's default branch. Test missing identity, cross-account reads, own
account reads, published/expired notices, and read-receipt ownership.
