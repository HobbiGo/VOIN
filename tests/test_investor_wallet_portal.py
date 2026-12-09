import sqlite3

import pytest
from eth_account import Account
from eth_account.messages import encode_defunct

from wallet.investor_portal import InvestorWalletPortal


def make_portal(tmp_path):
    path = str(tmp_path / "investor.db")
    portal = InvestorWalletPortal(path, domain="preview.voin.example")
    return portal, path


def test_wallet_challenge_creates_and_consumes_server_session(tmp_path):
    portal, _ = make_portal(tmp_path)
    account = Account.create()
    challenge = portal.create_challenge(account.address, now=1_700_000_000)
    signature = Account.sign_message(
        encode_defunct(text=challenge["message"]), private_key=account.key
    ).signature.hex()

    token, wallet = portal.verify_challenge(
        account.address, challenge["nonce"], signature, now=1_700_000_010
    )

    assert wallet.lower() == account.address.lower()
    assert portal.get_session_wallet(token, now=1_700_000_011).lower() == account.address.lower()
    with pytest.raises(ValueError):
        portal.verify_challenge(account.address, challenge["nonce"], signature, now=1_700_000_012)
    assert portal.revoke_session(token, now=1_700_000_013) is True
    assert portal.get_session_wallet(token, now=1_700_000_014) is None
    portal.close()


def test_wallet_challenge_rejects_wrong_signer_and_expired_nonce(tmp_path):
    portal, _ = make_portal(tmp_path)
    owner = Account.create()
    other = Account.create()
    challenge = portal.create_challenge(owner.address, now=1_700_000_000)
    wrong_signature = Account.sign_message(
        encode_defunct(text=challenge["message"]), private_key=other.key
    ).signature.hex()
    with pytest.raises(ValueError):
        portal.verify_challenge(owner.address, challenge["nonce"], wrong_signature, now=1_700_000_001)
    with pytest.raises(ValueError):
        portal.verify_challenge(owner.address, challenge["nonce"], "0x1234", now=1_700_000_400)
    portal.close()


def test_investor_ledger_is_scoped_to_authenticated_wallet(tmp_path):
    portal, path = make_portal(tmp_path)
    owner = Account.create()
    other = Account.create()
    conn = sqlite3.connect(path)
    conn.execute("""
        CREATE TABLE processed_presale_txs (
            tx_hash TEXT PRIMARY KEY, buyer TEXT NOT NULL, batch_id INTEGER NOT NULL,
            usd_value_wei TEXT NOT NULL, voin_amount_wei TEXT NOT NULL, recorded_at_ns INTEGER NOT NULL
        )
    """)
    conn.executemany(
        "INSERT INTO processed_presale_txs VALUES (?, ?, ?, ?, ?, ?)",
        [
            ("0x" + "1" * 64, owner.address.lower(), 1, "25000000000000000000", "500000000000000000000", 10),
            ("0x" + "2" * 64, other.address.lower(), 1, "25000000000000000000", "500000000000000000000", 20),
        ],
    )
    conn.commit()
    conn.close()

    history = portal.get_verified_purchases(owner.address)
    assert len(history) == 1
    assert history[0]["wallet_address"].lower() == owner.address.lower()
    assert history[0]["verification_status"] == "verified"
    portal.close()


def test_wallet_challenge_rate_limit_is_persistent_and_expires(tmp_path):
    portal, _ = make_portal(tmp_path)
    for _ in range(5):
        result = portal.consume_challenge_rate_limit("ip:203.0.113.10", now=1_700_000_000)
        assert result["allowed"] is True
    blocked = portal.consume_challenge_rate_limit("ip:203.0.113.10", now=1_700_000_001)
    assert blocked["allowed"] is False
    assert blocked["retry_after"] > 0
    reset = portal.consume_challenge_rate_limit("ip:203.0.113.10", now=1_700_000_301)
    assert reset["allowed"] is True
    portal.close()


def test_investor_totals_include_rows_beyond_dashboard_page_limit(tmp_path):
    portal, path = make_portal(tmp_path)
    owner = Account.create()
    conn = sqlite3.connect(path)
    conn.execute("""
        CREATE TABLE processed_presale_txs (
            tx_hash TEXT PRIMARY KEY, buyer TEXT NOT NULL, batch_id INTEGER NOT NULL,
            usd_value_wei TEXT NOT NULL, voin_amount_wei TEXT NOT NULL, recorded_at_ns INTEGER NOT NULL
        )
    """)
    conn.executemany(
        "INSERT INTO processed_presale_txs VALUES (?, ?, ?, ?, ?, ?)",
        [
            ("0x" + format(i, "064x"), owner.address.lower(), 1, "100", "200", i)
            for i in range(1, 106)
        ],
    )
    conn.commit()
    conn.close()
    page = portal.get_verified_purchases(owner.address, limit=100, offset=0)
    totals = portal.get_verified_purchase_totals(owner.address)
    assert len(page) == 100
    assert totals["purchase_count"] == 105
    assert totals["total_usd_wei"] == "10500"
    assert totals["total_voin_wei"] == "21000"
    portal.close()


def test_wallet_sessions_are_independent_per_device_and_revoke_all(tmp_path):
    portal, _ = make_portal(tmp_path)
    owner = Account.create()
    tokens = []
    for _ in range(2):
        challenge = portal.create_challenge(owner.address, now=1_700_000_000)
        signature = Account.sign_message(
            encode_defunct(text=challenge["message"]), private_key=owner.key
        ).signature.hex()
        token, _ = portal.verify_challenge(
            owner.address, challenge["nonce"], signature, now=1_700_000_001
        )
        tokens.append(token)
    assert portal.revoke_session(tokens[0], now=1_700_000_002) is True
    assert portal.get_session_wallet(tokens[0], now=1_700_000_003) is None
    assert portal.get_session_wallet(tokens[1], now=1_700_000_003).lower() == owner.address.lower()
    assert portal.revoke_all_wallet_sessions(owner.address, now=1_700_000_004) == 1
    assert portal.get_session_wallet(tokens[1], now=1_700_000_005) is None
    portal.close()
