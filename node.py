import hashlib
import hmac
import json
import os
import secrets
import sys
import threading
from datetime import datetime, timedelta, timezone

import requests
from eth_account import Account
from eth_account.messages import encode_defunct
from flask import Flask, jsonify, request, send_from_directory
from flask_cors import CORS
from security.signatures import VOINSignatureEngine

from presale_contract import (
    BATCH_PRICES_USD, BATCH_VOIN_ALLOCATION, TOTAL_BATCHES,
    BlockchainTransactionVerifier, TOKENS_PURCHASED_TOPIC0,
)
from security.pqc_signer import generate_keypair, sign as pqc_sign
from voin import (
    REQUIRED_TX_FIELDS,
    StateStore,
    VoinChain,
    canonical_block_message,
)

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
API_TOKEN = (os.getenv("API_TOKEN") or "").strip()
# Customer Center and verifier are deliberately Testnet-only in this branch.
TESTNET_CHAIN_ID = 97
TESTNET_RPC_URL = "https://data-seed-prebsc-1-s1.binance.org:8545/"

DB_PATH = os.getenv("VOIN_DB_PATH", os.path.join(BASE_DIR, "voin.db") if __name__ == "__main__" else ":memory:")
SKIP_ONCHAIN_VERIFICATION = os.getenv("SKIP_ONCHAIN_VERIFICATION", "false").lower() == "true"

DEFAULT_TREASURY = ""


# ============================================================
# 1. PRESALE STATE & CONTRACT
# ============================================================
class BlockchainState:
    def __init__(self):
        self.balances = {}
        self.presale_sold = 0
        self.history = []
        self.batch_sold = {i: 0 for i in range(1, 11)}
        self.current_batch = 1
        self.processed_txs = set()

    def add_balance(self, address, amount):
        self.balances[address] = self.balances.get(address, 0) + amount

    def get_batch_sold(self, batch_number):
        return self.batch_sold.get(batch_number, 0)

    def update_batch_sold(self, batch_number, amount):
        self.batch_sold[batch_number] = self.batch_sold.get(batch_number, 0) + amount
        self.presale_sold += amount

    def set_current_batch(self, batch_number):
        self.current_batch = batch_number

    def save_presale_history(self, address, paid, received, batch):
        self.history.append({
            "address": address,
            "paid": paid,
            "received": received,
            "batch": batch,
        })


presale_state = BlockchainState()
TOTAL_SUPPLY_VOIN = 260_000_000.0
PRESALE_ALLOCATION_VOIN = BATCH_VOIN_ALLOCATION * TOTAL_BATCHES


# ============================================================
# 2. BLOCKCHAIN L1 STATE
# ============================================================
store = StateStore(DB_PATH)

genesis_data = None
genesis_path = os.path.join(BASE_DIR, "genesis.json")
if os.path.exists(genesis_path) and not store.has_genesis():
    with open(genesis_path, "r", encoding="utf-8") as f:
        raw_genesis = json.load(f)
    genesis_data = {
        "allocations": raw_genesis.get("allocations", {"alice": 1000}),
        "validators": raw_genesis.get("validators", []),
    }

chain = VoinChain(genesis_data=genesis_data, difficulty=1, store=store)
PEERS = set()
LOCK = threading.Lock()

expected_chain_id_raw = (os.getenv("EXPECTED_CHAIN_ID") or str(TESTNET_CHAIN_ID)).strip()
try:
    expected_chain_id = int(expected_chain_id_raw)
except ValueError:
    expected_chain_id = None

presale_contract_addr = (os.getenv("VOIN_PRESALE_CONTRACT") or "").strip()
rpc_url = (os.getenv("BSC_RPC_URL") or TESTNET_RPC_URL).strip()
treasury_addr = (os.getenv("TREASURY_ADDRESS") or DEFAULT_TREASURY).strip()

# Refuse accidental Mainnet configuration in this isolated test branch.
if expected_chain_id != TESTNET_CHAIN_ID:
    raise RuntimeError("This branch is Testnet-only: EXPECTED_CHAIN_ID must be 97")
if "binance.org" in rpc_url.lower() and "prebsc" not in rpc_url.lower():
    raise RuntimeError("This branch is Testnet-only: BSC_RPC_URL must point to BSC Testnet")

# The legacy Presale purchase path is disabled. Do not initialize an RPC verifier at import time.

_DEV_VALIDATOR_ACCT = None
_DEV_VALIDATOR_SK = None
if __name__ == "__main__" and not chain.validators:
    _dev_acct = Account.create()
    try:
        _dev_pk, _dev_sk = generate_keypair()
        chain.register_validator(_dev_acct.address, 1_000_000, _dev_acct.address, _dev_pk.hex())
        _DEV_VALIDATOR_ACCT = _dev_acct
        _DEV_VALIDATOR_SK = _dev_sk
        print(f"[DEV] Validator default terdaftar: {_dev_acct.address}")
    except Exception as exc:
        print(f"[DEV] Gagal membuat validator default: {exc}")


# ============================================================
# 3. HELPER FUNCTIONS
# ============================================================
def _to_canonical_bytes(msg) -> bytes:
    if isinstance(msg, (bytes, bytearray)):
        return bytes(msg)
    if isinstance(msg, str):
        return msg.encode("utf-8")
    return json.dumps(msg, sort_keys=True, separators=(",", ":")).encode("utf-8")


def _normalize_hex_sig(sig) -> str:
    if isinstance(sig, (bytes, bytearray)):
        hex_str = bytes(sig).hex()
    else:
        hex_str = str(sig).strip()
        if hex_str.startswith(("0x", "0X")):
            hex_str = hex_str[2:]
    return f"0x{hex_str}"


def _is_authorized() -> bool:
    # Fail closed: an unset server-to-server token never grants access.
    if not API_TOKEN:
        return False
    auth_header = (request.headers.get("Authorization") or "").strip()
    bearer_token = auth_header[7:].strip() if auth_header.lower().startswith("bearer ") else ""
    x_token = (request.headers.get("X-API-Token") or "").strip()
    candidate = bearer_token or x_token
    return hmac.compare_digest(candidate, API_TOKEN) if candidate else False


def _broadcast_block_to_peers(block, sig_e, sig_p, skip_peer=None):
    payload = {
        "block": block,
        "sig_ecdsa": sig_e,
        "sig_mldsa": sig_p,
        "sender_node": request.host_url,
    }
    for peer in list(PEERS):
        if peer == skip_peer:
            continue
        try:
            requests.post(f"{peer.rstrip('/')}/block", json=payload, timeout=3)
        except Exception as exc:
            print(f"[P2P] Gagal broadcast ke {peer}: {exc}")


# ============================================================
# 4. FLASK APP & ROUTES
# ============================================================
app = Flask(__name__)
_ALLOWED_CORS_ORIGINS = tuple(
    origin.strip().rstrip("/")
    for origin in (os.getenv("API_CORS_ALLOWED_ORIGINS") or "").split(",")
    if origin.strip() and origin.strip() != "*"
)
if _ALLOWED_CORS_ORIGINS:
    CORS(
        app,
        resources={r"/api/*": {"origins": list(_ALLOWED_CORS_ORIGINS)}},
        supports_credentials=True,
        methods=["GET", "POST", "OPTIONS"],
        allow_headers=["Content-Type", "Authorization", "X-API-Token"],
        expose_headers=[],
        max_age=600,
    )

@app.after_request
def add_security_headers(response):
    response.headers.setdefault("X-Content-Type-Options", "nosniff")
    response.headers.setdefault("Referrer-Policy", "strict-origin-when-cross-origin")
    response.headers.setdefault("X-Frame-Options", "DENY")
    response.headers.setdefault("Cache-Control", "no-store" if request.path.startswith("/api/") else "public, max-age=300")
    return response

BLOCKED_STATIC_EXTS = {".py", ".db", ".sqlite", ".sqlite3", ".json", ".env", ".sh", ".sol"}


@app.route("/")
def serve_index():
    return send_from_directory(BASE_DIR, "index.html")


@app.route("/<path:filename>")
def serve_static(filename):
    if not filename or filename.startswith((".", "/")):
        return jsonify({"error": "invalid path"}), 400
    _, ext = os.path.splitext(filename.lower())
    if ext in BLOCKED_STATIC_EXTS:
        return jsonify({"error": "forbidden"}), 403
    full_path = os.path.abspath(os.path.join(BASE_DIR, filename))
    if not full_path.startswith(BASE_DIR + os.sep) or not os.path.isfile(full_path):
        return jsonify({"error": "not found"}), 404
    return send_from_directory(BASE_DIR, filename)




# ---------- CUSTOMER WALLET AUTHENTICATION ----------
CUSTOMER_DATABASE_URL = (
    os.getenv("CUSTOMER_CENTER_DATABASE_URL")
    or os.getenv("VOIN_CUSTOMER_DATABASE_URL")
    or ""
).strip()
CUSTOMER_SESSION_COOKIE = "voin_customer_session"
CUSTOMER_SESSION_DAYS = 7
CUSTOMER_SESSION_SECURE = (os.getenv("CUSTOMER_SESSION_COOKIE_SECURE") or "true").lower() == "true"


def _customer_db():
    """Open the dedicated server-only Neon connection; never expose it to browsers."""
    if not CUSTOMER_DATABASE_URL:
        raise RuntimeError("Customer Center database connection is not configured")
    import psycopg
    return psycopg.connect(CUSTOMER_DATABASE_URL)


def _customer_origin_allowed():
    origin = (request.headers.get("Origin") or "").strip()
    if not origin:
        return False
    from urllib.parse import urlsplit
    parsed = urlsplit(origin)
    if not parsed.scheme or not parsed.netloc:
        return False
    expected_scheme = "https" if CUSTOMER_SESSION_SECURE else request.scheme
    if parsed.scheme.lower() != expected_scheme.lower():
        return False
    configured = {
        item.strip().rstrip("/")
        for item in (os.getenv("API_CORS_ALLOWED_ORIGINS") or os.getenv("CUSTOMER_AUTH_ALLOWED_ORIGINS") or "").split(",")
        if item.strip()
    }
    if origin.rstrip("/") in configured:
        return True
    return parsed.netloc.lower() == request.host.lower()


def _customer_cookie_response(payload, status=200, clear=False):
    response = jsonify(payload)
    response.status_code = status
    response.headers["Cache-Control"] = "no-store"
    response.headers["Pragma"] = "no-cache"
    if clear:
        response.delete_cookie(
            CUSTOMER_SESSION_COOKIE,
            path="/",
            secure=CUSTOMER_SESSION_SECURE,
            httponly=True,
            samesite="Lax",
        )
    return response


def _customer_account_payload(row):
    return {
        "id": str(row[0]),
        "auth_provider": row[1],
        "wallet_address": row[2],
        "email": row[3] or "",
        "display_name": row[4] or "",
        "status": row[5],
        "created_at": row[6].isoformat() if row[6] else None,
    }


def _resolve_customer_account(connection, raw_token):
    if not raw_token or len(raw_token) > 256:
        return None
    token_hash = hashlib.sha256(raw_token.encode("utf-8")).hexdigest()
    cursor = connection.execute(
        "SELECT customer_center.resolve_customer_session(%s)",
        (token_hash,),
    )
    result = cursor.fetchone()
    account_id = result[0] if result else None
    if not account_id:
        return None
    connection.execute(
        "SELECT set_config('app.customer_account_id', %s, true)",
        (str(account_id),),
    )
    row = connection.execute(
        """
        SELECT id, auth_provider, auth_subject, email, display_name, status, created_at
        FROM customer_center.customer_accounts
        WHERE id = %s
        """,
        (account_id,),
    ).fetchone()
    if not row or row[5] != "ACTIVE":
        return None
    return _customer_account_payload(row), token_hash


@app.route("/api/customer-auth/challenge", methods=["POST"])
def customer_auth_challenge():
    if not _customer_origin_allowed():
        return jsonify({"ok": False, "error": "Request origin rejected"}), 403
    body = request.get_json(silent=True) or {}
    wallet = body.get("wallet_address")
    if not VOINSignatureEngine.validate_address(wallet):
        return jsonify({"ok": False, "error": "Valid EVM wallet address required"}), 400

    wallet = wallet.strip().lower()
    now = datetime.now(timezone.utc)
    expires = now + timedelta(minutes=5)
    challenge_id = secrets.token_hex(32)
    nonce = secrets.token_hex(32)
    domain = request.host
    uri = request.host_url.rstrip("/")
    message = (
        "VOIN CUSTOMER CENTER SIGN-IN\n"
        f"Domain: {domain}\n"
        f"Address: {wallet}\n"
        "Statement: Sign in to VOIN Customer Center. This message does not authorize a transaction, token approval, or transfer.\n"
        f"URI: {uri}\n"
        "Version: 1\n"
        f"Chain ID: {TESTNET_CHAIN_ID}\n"
        f"Nonce: {nonce}\n"
        f"Issued At: {now.isoformat()}\n"
        f"Expiration Time: {expires.isoformat()}\n"
        f"Challenge ID: {challenge_id}"
    )
    try:
        with _customer_db() as connection:
            connection.execute(
                """
                SELECT customer_center.create_wallet_auth_challenge(%s, %s, %s, %s, %s)
                """,
                (challenge_id, wallet, nonce, message, expires),
            )
        return jsonify({
            "ok": True,
            "challenge_id": challenge_id,
            "message": message,
            "expires_at": expires.isoformat(),
        })
    except Exception as exc:
        app.logger.warning("Customer challenge creation rejected: %s", type(exc).__name__)
        if "AUTH_RATE_LIMITED" in str(exc):
            return jsonify({"ok": False, "error": "Too many login requests. Please wait and try again."}), 429
        return jsonify({"ok": False, "error": "Customer authentication is temporarily unavailable"}), 503


@app.route("/api/customer-auth/verify", methods=["POST"])
def customer_auth_verify():
    if not _customer_origin_allowed():
        return jsonify({"ok": False, "error": "Request origin rejected"}), 403
    body = request.get_json(silent=True) or {}
    wallet = body.get("wallet_address")
    challenge_id = body.get("challenge_id")
    signature = body.get("signature")
    if (
        not VOINSignatureEngine.validate_address(wallet)
        or not isinstance(challenge_id, str)
        or not 32 <= len(challenge_id) <= 128
        or not isinstance(signature, str)
        or len(signature) > 256
    ):
        return jsonify({"ok": False, "error": "Invalid authentication request"}), 400

    wallet = wallet.strip().lower()
    try:
        with _customer_db() as connection:
            allowed = connection.execute(
                "SELECT customer_center.consume_wallet_auth_attempt(%s, %s)",
                (challenge_id, wallet),
            ).fetchone()[0]
            if not allowed:
                return jsonify({"ok": False, "error": "Challenge expired, used, or rate limit reached"}), 401

            challenge = connection.execute(
                "SELECT message, nonce, expires_at, consumed FROM customer_center.get_wallet_auth_challenge(%s, %s)",
                (challenge_id, wallet),
            ).fetchone()
            if not challenge or challenge[3] or challenge[2] <= datetime.now(timezone.utc):
                return jsonify({"ok": False, "error": "Challenge expired or invalid"}), 401

            verified = VOINSignatureEngine.verify_signature(
                message=challenge[0],
                signature=signature,
                expected_address=wallet,
            )
            if not verified["success"]:
                return jsonify({"ok": False, "error": "Wallet signature could not be verified"}), 401

            consumed = connection.execute(
                "SELECT customer_center.consume_wallet_auth_challenge(%s, %s, %s)",
                (challenge_id, wallet, challenge[1]),
            ).fetchone()[0]
            if not consumed:
                return jsonify({"ok": False, "error": "Challenge has already been used"}), 401

            account = connection.execute(
                "SELECT id, status, display_name FROM customer_center.get_or_create_wallet_account(%s)",
                (wallet,),
            ).fetchone()
            if not account or account[1] != "ACTIVE":
                return jsonify({"ok": False, "error": "Customer account is not active"}), 403

            raw_token = secrets.token_urlsafe(48)
            token_hash = hashlib.sha256(raw_token.encode("utf-8")).hexdigest()
            session_expires = datetime.now(timezone.utc) + timedelta(days=CUSTOMER_SESSION_DAYS)
            connection.execute(
                "SELECT customer_center.create_customer_session(%s, %s, %s)",
                (token_hash, account[0], session_expires),
            )
            connection.execute(
                "SELECT set_config('app.customer_account_id', %s, true)",
                (str(account[0]),),
            )
            profile = connection.execute(
                """
                SELECT id, auth_provider, auth_subject, email, display_name, status, created_at
                FROM customer_center.customer_accounts WHERE id = %s
                """,
                (account[0],),
            ).fetchone()

        response = jsonify({"ok": True, "authenticated": True, "account": _customer_account_payload(profile)})
        response.headers["Cache-Control"] = "no-store"
        response.headers["Pragma"] = "no-cache"
        response.set_cookie(
            CUSTOMER_SESSION_COOKIE,
            raw_token,
            max_age=CUSTOMER_SESSION_DAYS * 24 * 60 * 60,
            httponly=True,
            secure=CUSTOMER_SESSION_SECURE,
            samesite="Lax",
            path="/",
        )
        return response
    except Exception:
        app.logger.exception("Customer wallet authentication failed")
        return jsonify({"ok": False, "error": "Wallet authentication could not be completed"}), 503


@app.route("/api/customer-auth/session", methods=["GET"])
def customer_auth_session():
    raw_token = request.cookies.get(CUSTOMER_SESSION_COOKIE, "")
    try:
        with _customer_db() as connection:
            resolved = _resolve_customer_account(connection, raw_token)
        if not resolved:
            return _customer_cookie_response({"ok": True, "authenticated": False}, clear=bool(raw_token))
        response = jsonify({"ok": True, "authenticated": True, "account": resolved[0]})
        response.headers["Cache-Control"] = "no-store"
        return response
    except Exception:
        app.logger.exception("Customer session lookup failed")
        return jsonify({"ok": False, "error": "Customer session is temporarily unavailable"}), 503


@app.route("/api/customer-auth/logout", methods=["POST"])
def customer_auth_logout():
    if not _customer_origin_allowed():
        return jsonify({"ok": False, "error": "Request origin rejected"}), 403
    raw_token = request.cookies.get(CUSTOMER_SESSION_COOKIE, "")
    try:
        if raw_token and len(raw_token) <= 256:
            token_hash = hashlib.sha256(raw_token.encode("utf-8")).hexdigest()
            with _customer_db() as connection:
                connection.execute(
                    "SELECT customer_center.revoke_customer_session(%s)",
                    (token_hash,),
                )
        return _customer_cookie_response({"ok": True, "authenticated": False}, clear=True)
    except Exception:
        app.logger.exception("Customer logout failed")
        return jsonify({"ok": False, "error": "Logout could not be completed"}), 503


@app.route("/api/customer-center/me", methods=["GET"])
def customer_center_me():
    raw_token = request.cookies.get(CUSTOMER_SESSION_COOKIE, "")
    try:
        with _customer_db() as connection:
            resolved = _resolve_customer_account(connection, raw_token)
        if not resolved:
            return _customer_cookie_response({"ok": False, "error": "Authentication required"}, 401, clear=bool(raw_token))
        response = jsonify({"ok": True, "account": resolved[0]})
        response.headers["Cache-Control"] = "no-store"
        return response
    except Exception:
        app.logger.exception("Customer profile lookup failed")
        return jsonify({"ok": False, "error": "Customer profile is temporarily unavailable"}), 503


# ---------- PRESALE API ----------
@app.route("/api/investor/verify-testnet-transaction", methods=["POST"])
def verify_testnet_investor_transaction():
    if not _customer_origin_allowed():
        return jsonify({"ok": False, "error": "Request origin rejected"}), 403
    body = request.get_json(silent=True) or {}
    tx_hash = body.get("tx_hash")
    if not isinstance(tx_hash, str) or len(tx_hash) != 66:
        return jsonify({"ok": False, "error": "A valid Testnet transaction hash is required"}), 400

    try:
        with _customer_db() as connection:
            resolved = _resolve_customer_account(
                connection, request.cookies.get(CUSTOMER_SESSION_COOKIE, "")
            )
            if not resolved:
                return _customer_cookie_response({"ok": False, "error": "Authentication required"}, 401)
            wallet = (resolved[0].get("wallet_address") or "").lower()
            if not wallet:
                return jsonify({"ok": False, "error": "Authenticated wallet identity is missing"}), 403

            verifier = BlockchainTransactionVerifier(
                rpc_url=rpc_url,
                presale_contract_address=presale_contract_addr,
                expected_chain_id=expected_chain_id,
            )
            verification = verifier.verify_presale_transaction(
                tx_hash=tx_hash,
                expected_buyer=wallet,
            )
            if not verification.valid:
                return jsonify({
                    "ok": False,
                    "verified": False,
                    "reason": verification.reason,
                }), 422

            if (
                verification.chain_id != TESTNET_CHAIN_ID
                or verification.log_index is None
                or not verification.presale_contract_address
                or not verification.event_topic0
                or not verification.payment_token
                or verification.timestamp is None
            ):
                return jsonify({"ok": False, "error": "Verified event is missing required ledger fields"}), 422

            connection.execute(
                """
                INSERT INTO customer_center.investor_ledger (
                    chain_id, tx_hash, log_index, wallet_address,
                    presale_contract_address, payment_token_address,
                    amount_paid_raw, usd_value_wei, voin_amount_wei,
                    batch_id, block_number, block_timestamp, event_topic0
                ) VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
                """,
                (
                    verification.chain_id, verification.tx_hash, verification.log_index,
                    wallet, verification.presale_contract_address, verification.payment_token,
                    str(verification.amount_paid_raw), str(verification.usd_value_wei),
                    str(verification.voin_amount_wei), verification.batch_id,
                    verification.block_number,
                    datetime.fromtimestamp(verification.timestamp, timezone.utc),
                    verification.event_topic0,
                ),
            )

        return jsonify({
            "ok": True,
            "verified": True,
            "recorded": True,
            "source": "verified_testnet_ledger",
            "chain_id": TESTNET_CHAIN_ID,
            "tx_hash": verification.tx_hash,
            "batch": verification.batch_id,
            "block_number": verification.block_number,
        }), 201
    except Exception as exc:
        # Do not disclose SQL/RPC internals. Duplicate (chain, tx, log) is rejected.
        if type(exc).__name__ == "UniqueViolation":
            return jsonify({"ok": False, "error": "This Testnet event is already recorded"}), 409
        app.logger.warning("Testnet transaction verification unavailable: %s", type(exc).__name__)
        return jsonify({"ok": False, "error": "Testnet verification or ledger recording is temporarily unavailable"}), 503


@app.route("/api/investor/history", methods=["GET"])
def investor_history():
    raw_token = request.cookies.get(CUSTOMER_SESSION_COOKIE, "")
    try:
        with _customer_db() as connection:
            resolved = _resolve_customer_account(connection, raw_token)
            if not resolved:
                return _customer_cookie_response({"ok": False, "error": "Authentication required"}, 401, clear=bool(raw_token))
            wallet = (resolved[0].get("wallet_address") or "").lower()
            rows = connection.execute(
                """
                SELECT tx_hash, batch_id, payment_token_address,
                       amount_paid_raw::text, usd_value_wei::text,
                       voin_amount_wei::text, block_number, block_timestamp,
                       log_index, chain_id
                FROM customer_center.investor_ledger
                WHERE wallet_address = %s
                ORDER BY block_number DESC, log_index DESC
                LIMIT 500
                """,
                (wallet,),
            ).fetchall()
        entries = [{
            "tx_hash": row[0], "batch": row[1], "payment_token": row[2],
            "amount_paid_raw": row[3], "usd_value_wei": row[4],
            "voin_amount_wei": row[5], "block_number": row[6],
            "timestamp": row[7].isoformat() if row[7] else None,
            "log_index": row[8], "chain_id": row[9], "status": "Verified on BSC Testnet",
        } for row in rows]
        return _customer_cookie_response({"ok": True, "source": "verified_testnet_ledger", "wallet_address": wallet, "entries": entries})
    except Exception:
        app.logger.exception("Investor ledger history lookup failed")
        return jsonify({"ok": False, "error": "Investor history is temporarily unavailable"}), 503


@app.route("/api/presale-stats", methods=["GET"])
def get_stats():
    try:
        with _customer_db() as connection:
            rows = connection.execute(
                """
                SELECT batch_id, COALESCE(SUM(voin_amount_wei), 0)::text
                FROM customer_center.investor_ledger
                WHERE chain_id = %s
                GROUP BY batch_id
                """,
                (TESTNET_CHAIN_ID,),
            ).fetchall()
        batch_details = {str(i): 0.0 for i in range(1, TOTAL_BATCHES + 1)}
        for batch_id, total_wei in rows:
            if 1 <= int(batch_id) <= TOTAL_BATCHES:
                batch_details[str(batch_id)] = int(total_wei) / 1e18
        sold = sum(batch_details.values())
        current_batch = next((i for i in range(1, TOTAL_BATCHES + 1) if batch_details[str(i)] < BATCH_VOIN_ALLOCATION), TOTAL_BATCHES)
        return jsonify({
            "status": "verified_testnet_ledger",
            "source": "customer_center.investor_ledger",
            "chain_id": TESTNET_CHAIN_ID,
            "total_supply": TOTAL_SUPPLY_VOIN,
            "presale_allocation": PRESALE_ALLOCATION_VOIN,
            "tokens_sold": sold,
            "tokens_remaining": max(0, PRESALE_ALLOCATION_VOIN - sold),
            "current_batch": current_batch,
            "batch_details": batch_details,
            "batch_prices_usd": dict(BATCH_PRICES_USD),
        })
    except Exception as exc:
        app.logger.warning("Testnet ledger stats unavailable: %s", type(exc).__name__)
        return jsonify({
            "status": "unverified",
            "source": "no_authoritative_testnet_ledger_configured",
            "chain_id": TESTNET_CHAIN_ID,
            "total_supply": TOTAL_SUPPLY_VOIN,
            "presale_allocation": PRESALE_ALLOCATION_VOIN,
            "tokens_sold": None,
            "tokens_remaining": None,
            "current_batch": None,
            "batch_details": {},
            "batch_prices_usd": dict(BATCH_PRICES_USD),
        }), 503

@app.route("/api/buy", methods=["POST"])
def buy_presale():
    # Fail closed: the legacy Python Presale adapter is absent and must not
    # accept claimed payments or simulate token delivery.
    return jsonify({
        "status": "disabled",
        "message": "Presale purchase endpoint is disabled pending an independently reviewed implementation."
    }), 503


# ---------- BLOCKCHAIN L1 API ----------
@app.route("/info", methods=["GET"])
def info():
    return jsonify({
        "network": "VOIN",
        "height": len(chain.chain) - 1,
        "difficulty": chain.difficulty,
        "validators": list(chain.validators.keys()),
        "peers": list(PEERS),
        "genesis_hash": chain.chain[0]["hash"],
    })


@app.route("/sync", methods=["GET"])
def sync():
    return jsonify({"height": len(chain.chain) - 1, "chain": chain.chain})


@app.route("/balance/<address>", methods=["GET"])
def balance(address):
    balances = chain.balances()
    return jsonify({
        "address": address,
        "balance": balances.get(address, 0),
        "nonce": chain.store.get_account(address).get("nonce", 0),
    })


@app.route("/transaction", methods=["POST"])
def submit_transaction():
    if not _is_authorized():
        return jsonify({"ok": False, "error": "Unauthorized"}), 401

    body = request.get_json(silent=True) or {}
    tx_raw = body.get("tx")
    if not isinstance(tx_raw, dict):
        return jsonify({"ok": False, "error": "tx harus object"}), 400

    tx = dict(tx_raw)
    if "sig_ecdsa" not in tx and body.get("sig_ecdsa"):
        tx["sig_ecdsa"] = body["sig_ecdsa"]
    if "sig_mldsa" not in tx and body.get("sig_mldsa"):
        tx["sig_mldsa"] = body["sig_mldsa"]

    if set(tx) != REQUIRED_TX_FIELDS:
        missing = REQUIRED_TX_FIELDS - set(tx)
        extra = set(tx) - REQUIRED_TX_FIELDS
        return jsonify({
            "ok": False,
            "error": "field tx tidak sesuai",
            "missing": sorted(missing),
            "extra": sorted(extra),
        }), 400

    validator_id = (body.get("validator_id") or "").strip()
    if not validator_id:
        if _DEV_VALIDATOR_ACCT is not None:
            validator_id = _DEV_VALIDATOR_ACCT.address
        elif chain.validators:
            validator_id = next(iter(chain.validators.keys()))

    if not validator_id or validator_id not in chain.validators:
        return jsonify({"ok": False, "error": "validator_id tidak terdaftar"}), 400

    with LOCK:
        try:
            block = chain.prepare_block([tx], validator_id)
        except ValueError as exc:
            return jsonify({"ok": False, "error": str(exc)}), 400

        sig_e = body.get("validator_sig_ecdsa")
        sig_p = body.get("validator_sig_mldsa")

        if not sig_e or not sig_p:
            if _DEV_VALIDATOR_ACCT and _DEV_VALIDATOR_SK and validator_id == _DEV_VALIDATOR_ACCT.address:
                block_bytes = _to_canonical_bytes(canonical_block_message(block))
                sig_e = _normalize_hex_sig(
                    _DEV_VALIDATOR_ACCT.sign_message(encode_defunct(primitive=block_bytes)).signature
                )
                sig_p = _normalize_hex_sig(pqc_sign(block_bytes, _DEV_VALIDATOR_SK))
            else:
                return jsonify({"ok": False, "error": "validator_sig wajib dikirim untuk validator eksternal"}), 400

        try:
            added = chain.add_block(block, sig_e, sig_p)
        except ValueError as exc:
            return jsonify({"ok": False, "error": str(exc)}), 400

        _broadcast_block_to_peers(added, sig_e, sig_p)

    return jsonify({
        "ok": True,
        "block_index": added["index"],
        "block_hash": added["hash"],
        "tx_count": len(added["transactions"]),
    })


@app.route("/block", methods=["POST"])
def receive_block():
    body = request.get_json(silent=True) or {}
    block, sig_e, sig_p = body.get("block"), body.get("sig_ecdsa"), body.get("sig_mldsa")
    if not isinstance(block, dict) or not sig_e or not sig_p:
        return jsonify({"ok": False, "error": "payload tidak lengkap"}), 400

    with LOCK:
        if block["index"] <= len(chain.chain) - 1:
            return jsonify({"ok": True, "message": "block sudah ada"})
        if block["index"] != len(chain.chain) or block["previous_hash"] != chain.chain[-1]["hash"]:
            return jsonify({"ok": False, "error": "index/previous_hash tidak cocok"}), 400
        try:
            added = chain.add_block(block, sig_e, sig_p)
        except ValueError as exc:
            return jsonify({"ok": False, "error": str(exc)}), 400
        _broadcast_block_to_peers(added, sig_e, sig_p, skip_peer=body.get("sender_node"))

    return jsonify({"ok": True, "block_index": added["index"]})


# ---------- P2P API ----------
@app.route("/peers/register", methods=["POST"])
def register_peer():
    if not _is_authorized():
        return jsonify({"ok": False, "error": "Unauthorized"}), 401
    peer = (request.get_json(silent=True) or {}).get("peer_address", "").strip().rstrip("/")
    if not peer:
        return jsonify({"ok": False, "error": "peer_address kosong"}), 400
    PEERS.add(peer)
    return jsonify({"ok": True, "peers": list(PEERS)})


@app.route("/peers", methods=["GET"])
def list_peers():
    return jsonify({"peers": list(PEERS)})


# ============================================================
# 5. MAIN
# ============================================================
if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else int(os.environ.get("PORT", 5000))
    print(f"Node VOIN berjalan di port {port}...")
    print(f"DB: {DB_PATH}")
    print(f"Chain ID: {expected_chain_id} | RPC: {rpc_url}")
    print(f"Presale Contract: {presale_contract_addr or '(belum diset)'}")
    print(f"On-chain Verification: {'DISABLED (Bypass)' if SKIP_ONCHAIN_VERIFICATION else 'ENABLED'}")
    app.run(host="0.0.0.0", port=port, threaded=True)
