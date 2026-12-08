-- VOIN Customer Center database foundation
-- PostgreSQL 15+. Server-side customer profile and Inbox only.
-- Excludes purchases, balances, allocations, claims, payments, wallet keys,
-- and blockchain transaction verification.

BEGIN;
CREATE SCHEMA IF NOT EXISTS customer_center;

CREATE TABLE IF NOT EXISTS customer_center.customer_accounts (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  auth_provider TEXT NOT NULL,
  auth_subject TEXT NOT NULL,
  email TEXT,
  display_name TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE','SUSPENDED','CLOSED')),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT customer_accounts_provider_subject_unique UNIQUE (auth_provider, auth_subject)
);
CREATE UNIQUE INDEX IF NOT EXISTS customer_accounts_email_lower_unique
  ON customer_center.customer_accounts (lower(email))
  WHERE email IS NOT NULL AND email <> '';

CREATE TABLE IF NOT EXISTS customer_center.inbox_messages (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  category TEXT NOT NULL CHECK (category IN ('ANNOUNCEMENT','ACCOUNT','SECURITY','SYSTEM')),
  title TEXT NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 180),
  body TEXT NOT NULL CHECK (length(trim(body)) BETWEEN 1 AND 12000),
  publisher_label TEXT NOT NULL DEFAULT 'VOIN',
  is_published BOOLEAN NOT NULL DEFAULT FALSE,
  published_at TIMESTAMPTZ,
  expires_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  CHECK (expires_at IS NULL OR published_at IS NULL OR expires_at > published_at)
);

CREATE TABLE IF NOT EXISTS customer_center.inbox_targets (
  message_id UUID NOT NULL REFERENCES customer_center.inbox_messages(id) ON DELETE CASCADE,
  audience_account_id UUID NOT NULL REFERENCES customer_center.customer_accounts(id) ON DELETE CASCADE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (message_id, audience_account_id)
);

CREATE TABLE IF NOT EXISTS customer_center.inbox_reads (
  message_id UUID NOT NULL REFERENCES customer_center.inbox_messages(id) ON DELETE CASCADE,
  account_id UUID NOT NULL REFERENCES customer_center.customer_accounts(id) ON DELETE CASCADE,
  read_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (message_id, account_id)
);

CREATE TABLE IF NOT EXISTS customer_center.account_audit_events (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  account_id UUID REFERENCES customer_center.customer_accounts(id) ON DELETE SET NULL,
  actor_type TEXT NOT NULL CHECK (actor_type IN ('CUSTOMER','STAFF','SYSTEM')),
  event_type TEXT NOT NULL CHECK (length(trim(event_type)) BETWEEN 1 AND 100),
  event_summary TEXT NOT NULL CHECK (length(event_summary) <= 1000),
  request_id TEXT,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS inbox_messages_published_idx
  ON customer_center.inbox_messages (published_at DESC) WHERE is_published = TRUE;
CREATE INDEX IF NOT EXISTS inbox_targets_account_idx
  ON customer_center.inbox_targets (audience_account_id, message_id);
CREATE INDEX IF NOT EXISTS inbox_reads_account_idx
  ON customer_center.inbox_reads (account_id, read_at DESC);
CREATE INDEX IF NOT EXISTS account_audit_events_account_idx
  ON customer_center.account_audit_events (account_id, created_at DESC);
COMMIT;
