-- VOIN Testnet-only migration, reconciled with the existing customer-center schema.
-- Apply only to the dedicated Neon branch customer-center-security-test.
BEGIN;

CREATE TABLE IF NOT EXISTS customer_center.wallet_auth_attempts (
  id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  wallet_address TEXT NOT NULL CHECK (wallet_address ~ '^0x[0-9a-f]{40}$'),
  attempted_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS wallet_auth_attempts_wallet_time_idx
  ON customer_center.wallet_auth_attempts(wallet_address, attempted_at DESC);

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
  p_challenge_id TEXT, p_wallet_address TEXT, p_nonce TEXT, p_message TEXT, p_expires_at TIMESTAMPTZ
) RETURNS VOID LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_recent INTEGER;
BEGIN
  IF lower(p_wallet_address) !~ '^0x[0-9a-f]{40}$'
     OR p_challenge_id !~ '^[0-9a-f]{64}$'
     OR p_nonce !~ '^[0-9a-f]{64}$'
     OR p_expires_at <= now()
     OR p_expires_at > now() + interval '10 minutes' THEN
    RAISE EXCEPTION 'INVALID_AUTH_CHALLENGE';
  END IF;
  PERFORM pg_advisory_xact_lock(hashtextextended(lower(p_wallet_address), 0));
  SELECT count(*) INTO v_recent FROM customer_center.wallet_auth_challenges
   WHERE wallet_address = lower(p_wallet_address)
     AND created_at > now() - interval '15 minutes';
  IF v_recent >= 10 THEN RAISE EXCEPTION 'AUTH_RATE_LIMITED'; END IF;
  INSERT INTO customer_center.wallet_auth_challenges
    (challenge_id, wallet_address, nonce, message, expires_at)
  VALUES (p_challenge_id, lower(p_wallet_address), lower(p_nonce), p_message, p_expires_at);
END $$;

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_attempt(
  p_challenge_id TEXT, p_wallet_address TEXT
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_row customer_center.wallet_auth_challenges%ROWTYPE;
BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(lower(p_wallet_address), 0));
  SELECT * INTO v_row FROM customer_center.wallet_auth_challenges
   WHERE challenge_id = p_challenge_id AND wallet_address = lower(p_wallet_address) FOR UPDATE;
  IF NOT FOUND OR v_row.consumed_at IS NOT NULL OR v_row.expires_at <= now()
     OR v_row.verify_attempts >= 5 THEN RETURN FALSE; END IF;
  IF (SELECT count(*) FROM customer_center.wallet_auth_attempts
      WHERE wallet_address = lower(p_wallet_address)
        AND attempted_at > now() - interval '15 minutes') >= 10 THEN RETURN FALSE; END IF;
  UPDATE customer_center.wallet_auth_challenges
     SET verify_attempts = verify_attempts + 1 WHERE challenge_id = p_challenge_id;
  INSERT INTO customer_center.wallet_auth_attempts(wallet_address)
    VALUES (lower(p_wallet_address));
  RETURN TRUE;
END $$;

CREATE OR REPLACE FUNCTION customer_center.get_wallet_auth_challenge(
  p_challenge_id TEXT, p_wallet_address TEXT
) RETURNS TABLE(message TEXT, nonce TEXT, expires_at TIMESTAMPTZ, consumed BOOLEAN)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
  SELECT c.message, c.nonce, c.expires_at, (c.consumed_at IS NOT NULL)
    FROM customer_center.wallet_auth_challenges c
   WHERE c.challenge_id = p_challenge_id AND c.wallet_address = lower(p_wallet_address)
$$;

CREATE OR REPLACE FUNCTION customer_center.consume_wallet_auth_challenge(
  p_challenge_id TEXT, p_wallet_address TEXT, p_nonce TEXT
) RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_count INTEGER;
BEGIN
  UPDATE customer_center.wallet_auth_challenges
     SET consumed_at = now()
   WHERE challenge_id = p_challenge_id AND wallet_address = lower(p_wallet_address)
     AND nonce = lower(p_nonce) AND consumed_at IS NULL AND expires_at > now();
  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END $$;

CREATE OR REPLACE FUNCTION customer_center.get_or_create_wallet_account(
  p_wallet_address TEXT
) RETURNS TABLE(id UUID, status TEXT, display_name TEXT)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
BEGIN
  IF lower(p_wallet_address) !~ '^0x[0-9a-f]{40}$' THEN RAISE EXCEPTION 'INVALID_WALLET'; END IF;
  RETURN QUERY
    INSERT INTO customer_center.customer_accounts(auth_provider, auth_subject, display_name)
    VALUES ('evm_wallet', lower(p_wallet_address), 'Wallet ' || right(lower(p_wallet_address), 6))
    ON CONFLICT (auth_provider, auth_subject)
    DO UPDATE SET updated_at = now()
    RETURNING customer_accounts.id, customer_accounts.status, customer_accounts.display_name;
END $$;

CREATE OR REPLACE FUNCTION customer_center.create_customer_session(
  p_token_hash TEXT, p_account_id UUID, p_expires_at TIMESTAMPTZ
) RETURNS VOID LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
BEGIN
  IF p_token_hash !~ '^[0-9a-f]{64}$' OR p_expires_at <= now()
     OR p_expires_at > now() + interval '8 days' THEN
    RAISE EXCEPTION 'INVALID_CUSTOMER_SESSION';
  END IF;
  INSERT INTO customer_center.customer_sessions(token_hash, account_id, expires_at)
  SELECT p_token_hash, a.id, p_expires_at FROM customer_center.customer_accounts a
   WHERE a.id = p_account_id AND a.status = 'ACTIVE';
  IF NOT FOUND THEN RAISE EXCEPTION 'CUSTOMER_ACCOUNT_NOT_ACTIVE'; END IF;
END $$;

CREATE OR REPLACE FUNCTION customer_center.resolve_customer_session(p_token_hash TEXT)
RETURNS UUID LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_account_id UUID;
BEGIN
  UPDATE customer_center.customer_sessions s SET last_seen_at = now()
    FROM customer_center.customer_accounts a
   WHERE s.token_hash = p_token_hash AND s.account_id = a.id
     AND s.revoked_at IS NULL AND s.expires_at > now() AND a.status = 'ACTIVE'
  RETURNING s.account_id INTO v_account_id;
  RETURN v_account_id;
END $$;

CREATE OR REPLACE FUNCTION customer_center.revoke_customer_session(p_token_hash TEXT)
RETURNS BOOLEAN LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, customer_center AS $$
DECLARE v_count INTEGER;
BEGIN
  UPDATE customer_center.customer_sessions SET revoked_at = now()
   WHERE token_hash = p_token_hash AND revoked_at IS NULL;
  GET DIAGNOSTICS v_count = ROW_COUNT;
  RETURN v_count = 1;
END $$;

REVOKE ALL ON customer_center.wallet_auth_attempts FROM PUBLIC;
REVOKE ALL ON customer_center.investor_ledger FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.create_wallet_auth_challenge(TEXT,TEXT,TEXT,TEXT,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_attempt(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_wallet_auth_challenge(TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.consume_wallet_auth_challenge(TEXT,TEXT,TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.get_or_create_wallet_account(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.create_customer_session(TEXT,UUID,TIMESTAMPTZ) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.resolve_customer_session(TEXT) FROM PUBLIC;
REVOKE ALL ON FUNCTION customer_center.revoke_customer_session(TEXT) FROM PUBLIC;

GRANT USAGE ON SCHEMA customer_center TO CURRENT_USER;
GRANT SELECT, INSERT ON customer_center.investor_ledger TO CURRENT_USER;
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
