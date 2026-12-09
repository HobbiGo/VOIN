-- VOIN Testnet-only wallet auth lifecycle and append-only investor verification ledger.
-- Apply ONLY to a dedicated, disposable Testnet Neon database after identity is confirmed.
BEGIN;

CREATE TABLE IF NOT EXISTS customer_center.wallet_auth_challenges (
  challenge_id TEXT PRIMARY KEY CHECK (challenge_id ~ '^[0-9a-f]{64}$'),
  wallet_address TEXT NOT NULL CHECK (wallet_address ~ '^0x[0-9a-f]{40}$'),
  nonce TEXT NOT NULL CHECK (nonce ~ '^[0-9a-f]{64}$'),
  message TEXT NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL,
  consumed BOOLEAN NOT NULL DEFAULT FALSE,
  attempt_count INTEGER NOT NULL DEFAULT 0 CHECK (attempt_count BETWEEN 0 AND 5),
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS wallet_auth_challenges_wallet_created_idx
  ON customer_center.wallet_auth_challenges(wallet_address, created_at DESC);

CREATE TABLE IF NOT EXISTS customer_center.wallet_auth_attempts (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  wallet_address TEXT NOT NULL,
  attempted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS wallet_auth_attempts_wallet_time_idx
  ON customer_center.wallet_auth_attempts(wallet_address, attempted_at DESC);

CREATE TABLE IF NOT EXISTS customer_center.customer_sessions (
  token_hash TEXT PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
  account_id UUID NOT NULL REFERENCES customer_center.customer_accounts(id) ON DELETE CASCADE,
  expires_at TIMESTAMPTZ NOT NULL,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS customer_sessions_account_expiry_idx
  ON customer_center.customer_sessions(account_id, expires_at DESC);

CREATE TABLE IF NOT EXISTS customer_center.investor_ledger (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  chain_id BIGINT NOT NULL CHECK (chain_id = 97),
  tx_hash TEXT NOT NULL CHECK (tx_hash ~ '^0x[0-9a-f]{64}$'),
  log_index INTEGER NOT NULL CHECK (log_index >= 0),
  wallet_address TEXT NOT NULL CHECK (wallet_address ~ '^0x[0-9a-f]{40}$'),
  presale_contract_address TEXT NOT NULL CHECK (presale_contract_address ~ '^0x[0-9a-f]{40}$'),
  payment_token_address TEXT NOT NULL CHECK (payment_token_address ~ '^0x[0-9a-f]{40}$'),
  amount_paid_raw NUMERIC(78,0) NOT NULL CHECK (amount_paid_raw > 0),
  usd_value_wei NUMERIC(78,0) NOT NULL CHECK (usd_value_wei > 0),
  voin_amount_wei NUMERIC(78,0) NOT NULL CHECK (voin_amount_wei > 0),
  batch_id INTEGER NOT NULL CHECK (batch_id BETWEEN 1 AND 10),
  block_number BIGINT NOT NULL CHECK (block_number > 0),
  block_timestamp TIMESTAMPTZ NOT NULL,
  event_topic0 TEXT NOT NULL CHECK (event_topic0 ~ '^0x[0-9a-f]{64}$'),
  verified_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  UNIQUE (chain_id, tx_hash, log_index)
);
CREATE INDEX IF NOT EXISTS investor_ledger_wallet_time_idx
  ON customer_center.investor_ledger(wallet_address, block_timestamp DESC);
CREATE INDEX IF NOT EXISTS investor_ledger_batch_idx
  ON customer_center.investor_ledger(batch_id, block_number);

CREATE OR REPLACE FUNCTION customer_center.create_wallet_auth_challenge(
  p_challenge_id TEXT, p_wallet TEXT, p_nonce TEXT, p_message TEXT, p_expires TIMESTAMPTZ
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
BEGIN
  IF p_wallet !~ '^0x[0-9a-f]{40}$' OR p_challenge_id !~ '^[0-9a-f]{64}$'
     OR p_nonce !~ '^[0-9a-f]{64}$' OR p_expires <= now()
     OR p_expires > now() + interval '10 minutes' THEN
    RAISE EXCEPTION 'INVALID_AUTH_CHALLENGE';
  END IF;
  PERFORM pg_advisory_xact_lock(hashtextextended(p_wallet, 0));
  IF (SELECT count(*) FROM customer_center.wallet_auth_challenges
      WHERE wallet_address = p_wallet AND created_at > now() - interval '15 minutes') >= 10 THEN
    RAISE EXCEPTION 'AUTH_RATE_LIMITED';
  END IF;
  INSERT INTO customer_center.wallet_auth_challenges
    (challenge_id, wallet_address, nonce, message, expires_at)
  VALUES (p_challenge_id, p_wallet, p_nonce, p_message, p_expires);
  RETURN TRUE;
END $$;

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_attempt(
  p_challenge_id TEXT, p_wallet TEXT
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_row customer_center.wallet_auth_challenges%ROWTYPE;
BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(p_wallet, 0));
  SELECT * INTO v_row FROM customer_center.wallet_auth_challenges
   WHERE challenge_id = p_challenge_id AND wallet_address = p_wallet FOR UPDATE;
  IF NOT FOUND OR v_row.consumed OR v_row.expires_at <= now() OR v_row.attempt_count >= 5 THEN
    RETURN FALSE;
  END IF;
  INSERT INTO customer_center.wallet_auth_attempts(wallet_address) VALUES (p_wallet);
  IF (SELECT count(*) FROM customer_center.wallet_auth_attempts
      WHERE wallet_address = p_wallet AND attempted_at > now() - interval '15 minutes') > 10 THEN
    RETURN FALSE;
  END IF;
  UPDATE customer_center.wallet_auth_challenges
     SET attempt_count = attempt_count + 1 WHERE challenge_id = p_challenge_id;
  RETURN TRUE;
END $$;

CREATE OR REPLACE FUNCTION customer_center.get_wallet_auth_challenge(
  p_challenge_id TEXT, p_wallet TEXT
) RETURNS TABLE(message TEXT, nonce TEXT, expires_at TIMESTAMPTZ, consumed BOOLEAN)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
  SELECT c.message, c.nonce, c.expires_at, c.consumed
    FROM customer_center.wallet_auth_challenges c
   WHERE c.challenge_id = p_challenge_id AND c.wallet_address = p_wallet
$$;

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_challenge(
  p_challenge_id TEXT, p_wallet TEXT, p_nonce TEXT
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_count INTEGER;
BEGIN
  UPDATE customer_center.wallet_auth_challenges
     SET consumed = TRUE
   WHERE challenge_id = p_challenge_id AND wallet_address = p_wallet
     AND nonce = p_nonce AND consumed = FALSE AND expires_at > now();
  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END $$;

CREATE OR REPLACE FUNCTION customer_center.get_or_create_wallet_account(
  p_wallet TEXT
) RETURNS TABLE(id UUID, status TEXT, display_name TEXT)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
BEGIN
  IF p_wallet !~ '^0x[0-9a-f]{40}$' THEN RAISE EXCEPTION 'INVALID_WALLET'; END IF;
  RETURN QUERY
    INSERT INTO customer_center.customer_accounts(auth_provider, auth_subject, display_name)
    VALUES ('evm_wallet_testnet', lower(p_wallet), '')
    ON CONFLICT (auth_provider, auth_subject)
    DO UPDATE SET updated_at = now()
    RETURNING customer_accounts.id, customer_accounts.status, customer_accounts.display_name;
END $$;

CREATE OR REPLACE FUNCTION customer_center.create_customer_session(
  p_token_hash TEXT, p_account_id UUID, p_expires TIMESTAMPTZ
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
BEGIN
  IF p_token_hash !~ '^[0-9a-f]{64}$' OR p_expires <= now()
     OR p_expires > now() + interval '8 days' THEN
    RAISE EXCEPTION 'INVALID_CUSTOMER_SESSION';
  END IF;
  INSERT INTO customer_center.customer_sessions(token_hash, account_id, expires_at)
  VALUES (p_token_hash, p_account_id, p_expires);
  RETURN TRUE;
END $$;

CREATE OR REPLACE FUNCTION customer_center.resolve_customer_session(p_token_hash TEXT)
RETURNS UUID LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
  SELECT s.account_id
    FROM customer_center.customer_sessions s
    JOIN customer_center.customer_accounts a ON a.id = s.account_id
   WHERE s.token_hash = p_token_hash AND s.revoked_at IS NULL
     AND s.expires_at > now() AND a.status = 'ACTIVE'
$$;

CREATE OR REPLACE FUNCTION customer_center.revoke_customer_session(p_token_hash TEXT)
RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_count INTEGER;
BEGIN
  UPDATE customer_center.customer_sessions SET revoked_at = now()
   WHERE token_hash = p_token_hash AND revoked_at IS NULL;
  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END $$;

-- The ledger is append-only for the application role. Ingestion must be performed
-- only by a separately reviewed server verifier after validating the Testnet receipt.
REVOKE ALL ON customer_center.wallet_auth_challenges FROM PUBLIC;
REVOKE ALL ON customer_center.wallet_auth_attempts FROM PUBLIC;
REVOKE ALL ON customer_center.customer_sessions FROM PUBLIC;
REVOKE ALL ON customer_center.investor_ledger FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.create_wallet_auth_challenge(TEXT,TEXT,TEXT,TEXT,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_attempt(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_wallet_auth_challenge(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_challenge(TEXT,TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_or_create_wallet_account(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.create_customer_session(TEXT,UUID,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.resolve_customer_session(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.revoke_customer_session(TEXT) FROM PUBLIC;

-- The role running this migration receives the minimum read/execute access
-- required by node.py. Run as the dedicated Testnet application role.
GRANT USAGE ON SCHEMA customer_center TO CURRENT_USER;
GRANT SELECT ON customer_center.customer_accounts, customer_center.investor_ledger TO CURRENT_USER;
GRANT INSERT ON customer_center.investor_ledger TO CURRENT_USER;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA customer_center TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.create_wallet_auth_challenge(TEXT,TEXT,TEXT,TEXT,TIMESTAMPTZ) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.consume_wallet_auth_attempt(TEXT,TEXT) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.get_wallet_auth_challenge(TEXT,TEXT) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.consume_wallet_auth_challenge(TEXT,TEXT,TEXT) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.get_or_create_wallet_account(TEXT) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.create_customer_session(TEXT,UUID,TIMESTAMPTZ) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.resolve_customer_session(TEXT) TO CURRENT_USER;
GRANT EXECUTE ON FUNCTION customer_center.revoke_customer_session(TEXT) TO CURRENT_USER;
COMMIT;
