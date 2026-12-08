-- VOIN Customer Center security baseline
-- Apply after 001_customer_center.sql.
-- Customer identity must be verified by the trusted server before setting
-- app.customer_account_id in a transaction-local context. Never expose DB
-- credentials or this context-setting capability to browser clients.

BEGIN;

-- The application role must not bypass row-level security.
-- The dedicated voin_customer_api role is created with NOBYPASSRLS.

ALTER TABLE customer_center.customer_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.customer_accounts FORCE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_messages ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_messages FORCE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_targets ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_targets FORCE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.inbox_reads FORCE ROW LEVEL SECURITY;
ALTER TABLE customer_center.account_audit_events ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.account_audit_events FORCE ROW LEVEL SECURITY;

-- A trusted server sets this transaction-locally only after validating its
-- authenticated session and resolving it to a customer_accounts.id.
CREATE POLICY customer_accounts_read_own
  ON customer_center.customer_accounts
  FOR SELECT TO voin_customer_api
  USING (id = NULLIF(current_setting('app.customer_account_id', true), '')::uuid);

CREATE POLICY inbox_messages_read_published
  ON customer_center.inbox_messages
  FOR SELECT TO voin_customer_api
  USING (
    is_published = TRUE
    AND (published_at IS NULL OR published_at <= now())
    AND (expires_at IS NULL OR expires_at > now())
  );

CREATE POLICY inbox_targets_read_own
  ON customer_center.inbox_targets
  FOR SELECT TO voin_customer_api
  USING (
    audience_account_id =
      NULLIF(current_setting('app.customer_account_id', true), '')::uuid
  );

CREATE POLICY inbox_reads_read_own
  ON customer_center.inbox_reads
  FOR SELECT TO voin_customer_api
  USING (account_id = NULLIF(current_setting('app.customer_account_id', true), '')::uuid);

CREATE POLICY inbox_reads_insert_own
  ON customer_center.inbox_reads
  FOR INSERT TO voin_customer_api
  WITH CHECK (account_id = NULLIF(current_setting('app.customer_account_id', true), '')::uuid);

CREATE POLICY account_audit_read_own
  ON customer_center.account_audit_events
  FOR SELECT TO voin_customer_api
  USING (account_id = NULLIF(current_setting('app.customer_account_id', true), '')::uuid);

-- No customer-facing INSERT/UPDATE/DELETE policies for accounts, messages,
-- targeting, or audit events. Administrative writes stay in trusted backend
-- operations and must be separately authorized and audited.

REVOKE ALL ON SCHEMA customer_center FROM PUBLIC;
REVOKE ALL ON ALL TABLES IN SCHEMA customer_center FROM PUBLIC;
GRANT USAGE ON SCHEMA customer_center TO voin_customer_api;
GRANT SELECT ON
  customer_center.customer_accounts,
  customer_center.inbox_messages,
  customer_center.inbox_targets,
  customer_center.inbox_reads,
  customer_center.account_audit_events
TO voin_customer_api;
GRANT INSERT ON customer_center.inbox_reads TO voin_customer_api;

COMMIT;
