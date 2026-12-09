import hmac
import json
import os
import sys
import threading
from urllib.parse import urlparse

import requests
from eth_account import Account
from eth_account.messages import encode_defunct
from flask import Flask, jsonify, make_response, request, send_from_directory
from flask_cors import CORS

from presale_contract import PresaleService
from security.pqc_signer import generate_keypair, sign as pqc_sign
from voin import (
    REQUIRED_TX_FIELDS,
    StateStore,
    VoinChain,
    canonical_block_message,
)
from blockchain.transaction_verifier import BlockchainTransactionVerifier
from wallet.investor_portal import InvestorWalletPortal

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
API_TOKEN = (os.getenv("API_TOKEN") or "").strip()

DB_PATH = os.getenv("VOIN_DB_PATH", os.path.join(BASE_DIR, "voin.db"))
SKIP_ONCHAIN_VERIFICATION = os.getenv("SKIP_ONCHAIN_VERIFICATION", "false").lower() == "true"

MAINNET_RPC_URL = "https://bsc-dataseed.binance.org/"
MAINNET_CHAIN_ID = 56


# ============================================================
# 1. PRESALE STATE & CONTRACT
# ============================================================
# Presale service memakai verifikasi on-chain dan state persisten.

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

expected_chain_id_raw = (os.getenv("EXPECTED_CHAIN_ID") or str(MAINNET_CHAIN_ID)).strip()
expected_chain_id = int(expected_chain_id_raw) if expected_chain_id_raw else MAINNET_CHAIN_ID
if expected_chain_id != MAINNET_CHAIN_ID:
    raise RuntimeError("EXPECTED_CHAIN_ID harus 56 untuk BSC Mainnet.")

presale_contract_addr = (
    os.getenv("VOIN_PRESALE_CONTRACT") or ""
).strip()

rpc_url = (os.getenv("BSC_RPC_URL") or MAINNET_RPC_URL).strip()
treasury_addr = (os.getenv("TREASURY_ADDRESS") or "").strip()
if not treasury_addr:
    raise RuntimeError("TREASURY_ADDRESS wajib dikonfigurasi di environment server.")

# Tabel ledger presale disimpan di SQLite, bukan hanya di memori.
store.conn.executescript("""
CREATE TABLE IF NOT EXISTS processed_presale_txs (
    tx_hash TEXT PRIMARY KEY,
    buyer TEXT NOT NULL,
    batch_id INTEGER NOT NULL,
    usd_value_wei TEXT NOT NULL,
    voin_amount_wei TEXT NOT NULL,
    recorded_at_ns INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_presale_buyer_batch
ON processed_presale_txs(buyer, batch_id);
""")
store.conn.commit()

def is_presale_tx_used(tx_hash: str) -> bool:
    row = store.conn.execute(
        "SELECT 1 FROM processed_presale_txs WHERE tx_hash = ?",
        (tx_hash.lower(),),
    ).fetchone()
    return row is not None

def get_batch_spent_usd_wei(wallet: str, batch_id: int) -> int:
    # SQLite INTEGER is signed 64-bit; USD values scaled by 1e18 exceed that range.
    # Fetch decimal strings and sum with Python's arbitrary-precision integers.
    rows = store.conn.execute(
        "SELECT usd_value_wei FROM processed_presale_txs "
        "WHERE lower(buyer) = ? AND batch_id = ?",
        (wallet.lower(), int(batch_id)),
    ).fetchall()
    return sum(int(row["usd_value_wei"]) for row in rows)

verifier = BlockchainTransactionVerifier(
    rpc_url=rpc_url,
    presale_contract_address=presale_contract_addr,
    treasury_address=treasury_addr,
    expected_chain_id=MAINNET_CHAIN_ID,
    tokens_purchased_topic0=(os.getenv("VOIN_TOKENS_PURCHASED_TOPIC0") or "").strip(),
    allowed_payment_tokens={
        token.strip().lower()
        for token in (os.getenv("VOIN_ALLOWED_PAYMENT_TOKENS") or "").split(",")
        if token.strip()
    },
    is_tx_hash_used=is_presale_tx_used,
    get_batch_spent_usd_wei=get_batch_spent_usd_wei,
)
presale_service = PresaleService(
    verifier=verifier,
    state_file=os.path.join(BASE_DIR, "presale_state.json"),
    require_tx_hash=True,
)

# Investor wallet sessions are server-side and independent per browser/device.
# If the public domain is not configured, wallet-auth endpoints fail closed with 503.
VOIN_PUBLIC_DOMAIN = (os.getenv("VOIN_PUBLIC_DOMAIN") or "").strip()
investor_portal = (
    InvestorWalletPortal(DB_PATH, chain_id=MAINNET_CHAIN_ID, domain=VOIN_PUBLIC_DOMAIN)
    if VOIN_PUBLIC_DOMAIN else None
)
INVESTOR_SESSION_COOKIE = "voin_investor_session"
INVESTOR_COOKIE_SECURE = (os.getenv("INVESTOR_COOKIE_SECURE", "true").lower() == "true")
INVESTOR_COOKIE_SAMESITE = (os.getenv("INVESTOR_COOKIE_SAMESITE") or "None").strip().capitalize()
if INVESTOR_COOKIE_SAMESITE not in {"Lax", "Strict", "None"}:
    raise RuntimeError("INVESTOR_COOKIE_SAMESITE harus Lax, Strict, atau None.")
if INVESTOR_COOKIE_SAMESITE == "None" and not INVESTOR_COOKIE_SECURE:
    raise RuntimeError("Cookie SameSite=None wajib menggunakan Secure=true.")

def _investor_wallet_from_session():
    if investor_portal is None:
        return None
    return investor_portal.get_session_wallet(request.cookies.get(INVESTOR_SESSION_COOKIE, ""))

def _investor_same_origin_request() -> bool:
    if not VOIN_PUBLIC_DOMAIN:
        return False
    origin = (request.headers.get("Origin") or "").strip()
    if origin:
        parsed = urlparse(origin)
        return parsed.scheme == "https" and (parsed.hostname or "").lower() == VOIN_PUBLIC_DOMAIN
    return request.host.split(":", 1)[0].lower() == VOIN_PUBLIC_DOMAIN

def _wei_to_decimal_string(value: int, decimals: int = 18) -> str:
    value = int(value)
    scale = 10 ** decimals
    whole, fraction = divmod(value, scale)
    if fraction == 0:
        return str(whole)
    return f"{whole}.{str(fraction).rjust(decimals, '0').rstrip('0')}"

if not SKIP_ONCHAIN_VERIFICATION and not verifier.presale_contract:
    print("[WARNING] VOIN_PRESALE_CONTRACT belum diset. Verifikasi on-chain akan gagal!")

_DEV_VALIDATOR_ACCT = None
_DEV_VALIDATOR_SK = None
if not chain.validators:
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
    if not API_TOKEN:
        return True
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
# Browser dashboard API calls may be cross-origin (Pages -> API host). Restrict
# credentialed CORS to the exact HTTPS dashboard hostname; never combine cookies
# with a wildcard origin.
_dashboard_origins = [f"https://{VOIN_PUBLIC_DOMAIN}"] if VOIN_PUBLIC_DOMAIN else []
CORS(
    app,
    resources={r"/api/*": {"origins": _dashboard_origins}},
    supports_credentials=True,
    allow_headers=["Content-Type", "Authorization", "X-API-Token"],
    methods=["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"],
)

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


# ---------- PRESALE API ----------
@app.route("/api/presale-stats", methods=["GET"])
def get_stats():
    return jsonify(presale_service.get_stats())


@app.route("/api/buy", methods=["POST"])
def buy_presale():
    if not _is_authorized():
        return jsonify({"status": "error", "message": "Unauthorized"}), 401

    data = request.get_json(silent=True)
    if not isinstance(data, dict):
        return jsonify({"status": "error", "reason": "JSON object wajib dikirim."}), 400

    # Serialisasi proses mencegah dua request lokal mengklaim tx yang sama bersamaan.
    with LOCK:
        status_code, result = presale_service.process_buy(data)
        if status_code == 200:
            onchain = result.get("onchain") or {}
            tx_hash = str(onchain.get("tx_hash") or "").lower()
            if not tx_hash:
                return jsonify({"status": "error", "reason": "Hasil verifikasi tidak memiliki tx hash."}), 500
            try:
                verified = verifier.verify_presale_transaction(
                    tx_hash=tx_hash,
                    expected_buyer=str(data.get("wallet_address", "")).strip(),
                )
                if not verified.valid:
                    return jsonify({"status": "error", "reason": "Verifikasi ulang gagal."}), 409
                store.conn.execute(
                    """INSERT INTO processed_presale_txs
                    (tx_hash, buyer, batch_id, usd_value_wei, voin_amount_wei, recorded_at_ns)
                    VALUES (?, ?, ?, ?, ?, ?)""",
                    (tx_hash, verified.buyer.lower(), int(verified.batch_id),
                     str(verified.usd_value_wei), str(verified.voin_amount_wei), __import__("time").time_ns()),
                )
                store.conn.commit()
            except Exception:
                store.conn.rollback()
                return jsonify({"status": "error", "reason": "Gagal menyimpan ledger transaksi."}), 500
        return jsonify(result), status_code


# ---------- INVESTOR WALLET & DASHBOARD SYNC API ----------
@app.route("/api/wallet/challenge", methods=["POST"])
def create_investor_wallet_challenge():
    if not _investor_same_origin_request():
        return jsonify({"status": "error", "reason": "Same-origin request required."}), 403
    if investor_portal is None:
        return jsonify({"status": "error", "reason": "Investor wallet authentication is not configured."}), 503
    body = request.get_json(silent=True) or {}
    client_key = request.remote_addr or "unknown-client"
    rate = investor_portal.consume_challenge_rate_limit(
        f"challenge:{client_key}", max_attempts=5, window_seconds=300
    )
    if not rate["allowed"]:
        response = jsonify({
            "status": "error",
            "reason": "Too many wallet challenge requests. Try again later.",
            "retry_after": rate["retry_after"],
        })
        response.headers["Retry-After"] = str(rate["retry_after"])
        return response, 429
    try:
        challenge = investor_portal.create_challenge(body.get("wallet_address", ""))
        return jsonify({"status": "ok", **challenge})
    except (TypeError, ValueError) as exc:
        return jsonify({"status": "error", "reason": str(exc)}), 400


@app.route("/api/wallet/verify", methods=["POST"])
def verify_investor_wallet_challenge():
    if not _investor_same_origin_request():
        return jsonify({"status": "error", "reason": "Same-origin request required."}), 403
    if investor_portal is None:
        return jsonify({"status": "error", "reason": "Investor wallet authentication is not configured."}), 503
    body = request.get_json(silent=True) or {}
    try:
        token, wallet = investor_portal.verify_challenge(
            body.get("wallet_address", ""), body.get("nonce", ""), body.get("signature", "")
        )
        response = make_response(jsonify({"status": "ok", "wallet_address": wallet, "chain_id": MAINNET_CHAIN_ID}))
        response.set_cookie(
            INVESTOR_SESSION_COOKIE, token, max_age=investor_portal.session_ttl_seconds,
            httponly=True, secure=INVESTOR_COOKIE_SECURE, samesite=INVESTOR_COOKIE_SAMESITE, path="/"
        )
        return response
    except (TypeError, ValueError) as exc:
        return jsonify({"status": "error", "reason": str(exc)}), 401


@app.route("/api/wallet/session", methods=["GET"])
def get_investor_wallet_session():
    wallet = _investor_wallet_from_session()
    if not wallet:
        return jsonify({"authenticated": False, "chain_id": MAINNET_CHAIN_ID}), 401
    return jsonify({"authenticated": True, "wallet_address": wallet, "chain_id": MAINNET_CHAIN_ID})


@app.route("/api/wallet/logout", methods=["POST"])
def logout_investor_wallet():
    if not _investor_same_origin_request():
        return jsonify({"status": "error", "reason": "Same-origin request required."}), 403
    token = request.cookies.get(INVESTOR_SESSION_COOKIE, "")
    if investor_portal is not None:
        investor_portal.revoke_session(token)
    response = make_response(jsonify({"status": "ok", "authenticated": False}))
    response.delete_cookie(INVESTOR_SESSION_COOKIE, path="/", secure=INVESTOR_COOKIE_SECURE,
                           httponly=True, samesite=INVESTOR_COOKIE_SAMESITE)
    return response


@app.route("/api/wallet/logout-all", methods=["POST"])
def logout_all_investor_wallet_sessions():
    if not _investor_same_origin_request():
        return jsonify({"status": "error", "reason": "Same-origin request required."}), 403
    wallet = _investor_wallet_from_session()
    if not wallet:
        return jsonify({"status": "error", "reason": "Authentication required."}), 401
    revoked = investor_portal.revoke_all_wallet_sessions(wallet)
    response = make_response(jsonify({"status": "ok", "revoked_sessions": revoked}))
    response.delete_cookie(INVESTOR_SESSION_COOKIE, path="/", secure=INVESTOR_COOKIE_SECURE,
                           httponly=True, samesite=INVESTOR_COOKIE_SAMESITE)
    return response


@app.route("/api/investor/summary", methods=["GET"])
def get_investor_dashboard_summary():
    wallet = _investor_wallet_from_session()
    if not wallet:
        return jsonify({"status": "error", "reason": "Authentication required."}), 401
    try:
        try:
            offset = max(0, int(request.args.get("offset", "0")))
        except (TypeError, ValueError):
            return jsonify({"status": "error", "reason": "offset must be a non-negative integer."}), 400
        limit = 100
        totals = investor_portal.get_verified_purchase_totals(wallet)
        purchases = investor_portal.get_verified_purchases(wallet, limit=limit, offset=offset)
        total_usd_wei = int(totals["total_usd_wei"])
        total_voin_wei = int(totals["total_voin_wei"])
        purchase_count = int(totals["purchase_count"])
        return jsonify({
            "status": "ok",
            "wallet_address": wallet,
            "chain_id": MAINNET_CHAIN_ID,
            "purchase_count": purchase_count,
            "total_usd_wei": str(total_usd_wei),
            "total_voin_wei": str(total_voin_wei),
            "total_usd": _wei_to_decimal_string(total_usd_wei),
            "total_voin": _wei_to_decimal_string(total_voin_wei),
            "limit": limit,
            "offset": offset,
            "has_more": offset + len(purchases) < purchase_count,
            "purchases": purchases,
        })
    except Exception:
        app.logger.exception("Failed to load investor dashboard summary")
        return jsonify({"status": "error", "reason": "Investor data temporarily unavailable."}), 500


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
