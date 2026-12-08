-- VOIN Customer Center wallet authentication and server sessions.
-- Apply after migrations 001 and 002 using the database owner.
-- Requires the non-BYPASSRLS role voin_customer_api to exist first.
-- Browser clients never receive database credentials or session tokens in JS storage.

BEGIN;

CREATE TABLE IF NOT EXISTS customer_center.wallet_auth_challenges (
  challenge_id TEXT PRIMARY KEY,
  wallet_address TEXT NOT NULL CHECK (wallet_address ~ '^0x[0-9a-f]{40}$'),
  nonce TEXT NOT NULL CHECK (nonce ~ '^[0-9a-f]{64}$'),
  message TEXT NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at TIMESTAMPTZ NOT NULL,
  consumed_at TIMESTAMPTZ,
  CHECK (expires_at > created_at)
);

CREATE INDEX IF NOT EXISTS wallet_auth_challenges_wallet_created_idx
  ON customer_center.wallet_auth_challenges(wallet_address, created_at DESC);

CREATE TABLE IF NOT EXISTS customer_center.customer_sessions (
  token_hash TEXT PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
  account_id UUID NOT NULL REFERENCES customer_center.customer_accounts(id) ON DELETE CASCADE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at TIMESTAMPTZ NOT NULL,
  last_seen_at TIMESTAMPTZ,
  revoked_at TIMESTAMPTZ,
  CHECK (expires_at > created_at)
);

CREATE INDEX IF NOT EXISTS customer_sessions_account_idx
  ON customer_center.customer_sessions(account_id, created_at DESC);

-- Only the server role may execute these narrowly scoped functions.
-- Functions are SECURITY DEFINER and pin search_path to prevent object-shadowing.
CREATE OR REPLACE FUNCTION customer_center.create_wallet_auth_challenge(
  p_challenge_id TEXT,
  p_wallet_address TEXT,
  p_nonce TEXT,
  p_message TEXT,
  p_expires_at TIMESTAMPTZ
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
DECLARE
  v_recent INTEGER;
BEGIN
  SELECT count(*) INTO v_recent
  FROM customer_center.wallet_auth_challenges
  WHERE wallet_address = lower(p_wallet_address)
    AND created_at > now() - interval '5 minutes';

  IF v_recent >= 10 THEN
    RAISE EXCEPTION 'AUTH_RATE_LIMITED' USING ERRCODE = 'P0001';
  END IF;

  INSERT INTO customer_center.wallet_auth_challenges
    (challenge_id, wallet_address, nonce, message, expires_at)
  VALUES
    (p_challenge_id, lower(p_wallet_address), lower(p_nonce), p_message, p_expires_at);
END;
$$;

CREATE OR REPLACE FUNCTION customer_center.get_wallet_auth_challenge(
  p_challenge_id TEXT,
  p_wallet_address TEXT
) RETURNS TABLE(message TEXT, nonce TEXT, expires_at TIMESTAMPTZ, consumed BOOLEAN)
LANGUAGE sql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
  SELECT c.message, c.nonce, c.expires_at, (c.consumed_at IS NOT NULL)
  FROM customer_center.wallet_auth_challenges AS c
  WHERE c.challenge_id = p_challenge_id
    AND c.wallet_address = lower(p_wallet_address)
  LIMIT 1;
$$;


ALTER TABLE customer_center.wallet_auth_challenges
  ADD COLUMN IF NOT EXISTS verify_attempts INTEGER NOT NULL DEFAULT 0
  CHECK (verify_attempts BETWEEN 0 AND 5);

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_attempt(
  p_challenge_id TEXT,
  p_wallet_address TEXT
) RETURNS BOOLEAN
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $attempt$
DECLARE
  v_count INTEGER;
BEGIN
  UPDATE customer_center.wallet_auth_challenges
  SET verify_attempts = verify_attempts + 1
  WHERE challenge_id = p_challenge_id
    AND wallet_address = lower(p_wallet_address)
    AND consumed_at IS NULL
    AND expires_at > now()
    AND verify_attempts < 5;

  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END;
$attempt$;

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_challenge(
  p_challenge_id TEXT,
  p_wallet_address TEXT,
  p_nonce TEXT
) RETURNS BOOLEAN
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
DECLARE
  v_count INTEGER;
BEGIN
  UPDATE customer_center.wallet_auth_challenges
  SET consumed_at = now()
  WHERE challenge_id = p_challenge_id
    AND wallet_address = lower(p_wallet_address)
    AND nonce = lower(p_nonce)
    AND consumed_at IS NULL
    AND expires_at > now();

  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END;
$$;

CREATE OR REPLACE FUNCTION customer_center.get_or_create_wallet_account(
  p_wallet_address TEXT
) RETURNS TABLE(id UUID, status TEXT, display_name TEXT)
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
BEGIN
  RETURN QUERY
  INSERT INTO customer_center.customer_accounts
    (auth_provider, auth_subject, display_name)
  VALUES
    ('evm_wallet', lower(p_wallet_address),
     'Wallet ' || right(lower(p_wallet_address), 6))
  ON CONFLICT (auth_provider, auth_subject)
  DO UPDATE SET updated_at = now()
  RETURNING customer_accounts.id, customer_accounts.status, customer_accounts.display_name;
END;
$$;

CREATE OR REPLACE FUNCTION customer_center.create_customer_session(
  p_token_hash TEXT,
  p_account_id UUID,
  p_expires_at TIMESTAMPTZ
) RETURNS VOID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
BEGIN
  INSERT INTO customer_center.customer_sessions(token_hash, account_id, expires_at)
  SELECT p_token_hash, a.id, p_expires_at
  FROM customer_center.customer_accounts AS a
  WHERE a.id = p_account_id AND a.status = 'ACTIVE';

  IF NOT FOUND THEN
    RAISE EXCEPTION 'CUSTOMER_ACCOUNT_NOT_ACTIVE' USING ERRCODE = 'P0001';
  END IF;
END;
$$;

CREATE OR REPLACE FUNCTION customer_center.resolve_customer_session(
  p_token_hash TEXT
) RETURNS UUID
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
DECLARE
  v_account_id UUID;
BEGIN
  UPDATE customer_center.customer_sessions AS s
  SET last_seen_at = now()
  FROM customer_center.customer_accounts AS a
  WHERE s.token_hash = p_token_hash
    AND s.account_id = a.id
    AND a.status = 'ACTIVE'
    AND s.revoked_at IS NULL
    AND s.expires_at > now()
  RETURNING s.account_id INTO v_account_id;

  RETURN v_account_id;
END;
$$;

CREATE OR REPLACE FUNCTION customer_center.revoke_customer_session(
  p_token_hash TEXT
) RETURNS BOOLEAN
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, customer_center
AS $$
DECLARE
  v_count INTEGER;
BEGIN
  UPDATE customer_center.customer_sessions
  SET revoked_at = now()
  WHERE token_hash = p_token_hash AND revoked_at IS NULL;

  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END;
$$;

-- Auth tables are not directly accessible to the application role.
-- The table owner runs the SECURITY DEFINER account-provisioning function.
-- The API role remains subject to the existing account RLS policies and has no direct write grants.
ALTER TABLE customer_center.customer_accounts NO FORCE ROW LEVEL SECURITY;
ALTER TABLE customer_center.wallet_auth_challenges ENABLE ROW LEVEL SECURITY;
ALTER TABLE customer_center.customer_sessions ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON customer_center.wallet_auth_challenges,
              customer_center.customer_sessions FROM PUBLIC, voin_customer_api;
REVOKE ALL ON FUNCTION customer_center.create_wallet_auth_challenge(TEXT,TEXT,TEXT,TEXT,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_wallet_auth_challenge(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_challenge(TEXT,TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_attempt(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_or_create_wallet_account(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.create_customer_session(TEXT,UUID,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.resolve_customer_session(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.revoke_customer_session(TEXT) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION customer_center.create_wallet_auth_challenge(TEXT,TEXT,TEXT,TEXT,TIMESTAMPTZ) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.get_wallet_auth_challenge(TEXT,TEXT) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.consume_wallet_auth_challenge(TEXT,TEXT,TEXT) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.consume_wallet_auth_attempt(TEXT,TEXT) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.get_or_create_wallet_account(TEXT) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.create_customer_session(TEXT,UUID,TIMESTAMPTZ) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.resolve_customer_session(TEXT) TO voin_customer_api;
GRANT EXECUTE ON FUNCTION customer_center.revoke_customer_session(TEXT) TO voin_customer_api;

COMMIT;
