import hmac
import json
import os
import sys
import threading

import requests
from eth_account import Account
from eth_account.messages import encode_defunct
from flask import Flask, jsonify, request, send_from_directory
from flask_cors import CORS

from security.pqc_signer import generate_keypair, sign as pqc_sign
from voin import (
    REQUIRED_TX_FIELDS,
    StateStore,
    VoinChain,
    canonical_block_message,
)
from blockchain.transaction_verifier import BlockchainTransactionVerifier

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
API_TOKEN = (os.getenv("API_TOKEN") or "").strip()

DB_PATH = os.getenv("VOIN_DB_PATH", os.path.join(BASE_DIR, "voin.db"))
SKIP_ONCHAIN_VERIFICATION = os.getenv("SKIP_ONCHAIN_VERIFICATION", "false").lower() == "true"

MAINNET_RPC_URL = "https://bsc-dataseed.binance.org/"
MAINNET_CHAIN_ID = 56
DEFAULT_TREASURY = "0xAEb22359588A50e6F746004E66418Eb2c978dAA2"


def _load_deployed_mainnet_fallback() -> dict:
    for fname in ("deployed_voin_mainnet.json", "deployed_voin_addresses.json"):
        fpath = os.path.join(BASE_DIR, fname)
        if os.path.isfile(fpath):
            try:
                with open(fpath, "r", encoding="utf-8") as f:
                    data = json.load(f)
                if isinstance(data, dict):
                    return data
            except Exception:
                pass
    return {}


_DEPLOYED_FALLBACK = _load_deployed_mainnet_fallback()


# ============================================================
# 1. PRESALE CONFIGURATION (FAIL-CLOSED UNTIL CONTRACT + DB ARE WIRED)
# ============================================================
# The old in-memory presale implementation was not an on-chain source of truth.
# Do not accept purchases or report fabricated sales while deployment/DB
# configuration is incomplete. The public API returns an explicit unavailable
# status until a DB-backed verifier is integrated.
PRESALE_TOTAL_SUPPLY = 260_000_000
PRESALE_ALLOCATION = 156_000_000
PRESALE_BATCH_ALLOCATION = 15_600_000
PRESALE_BATCH_PRICES_USD = {
    1: 0.01, 2: 0.02, 3: 0.03, 4: 0.04, 5: 0.05,
    6: 0.06, 7: 0.07, 8: 0.08, 9: 0.09, 10: 0.10,
}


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
expected_chain_id = int(expected_chain_id_raw) if expected_chain_id_raw else None

presale_contract_addr = (
    os.getenv("VOIN_PRESALE_CONTRACT")
    or _DEPLOYED_FALLBACK.get("VOIN_PRESALE_CONTRACT")
    or _DEPLOYED_FALLBACK.get("voinPresale")
    or ""
).strip()

rpc_url = (os.getenv("BSC_RPC_URL") or MAINNET_RPC_URL).strip()
treasury_addr = (os.getenv("TREASURY_ADDRESS") or DEFAULT_TREASURY).strip()

# Do not instantiate the strict verifier with missing event/DB callbacks.
# Presale purchases remain disabled until all required on-chain settings and
# durable replay/limit storage are implemented and validated.
verifier = None
PRESALE_RUNTIME_READY = False
PRESALE_RUNTIME_REASON = (
    "Presale runtime belum siap: kontrak terverifikasi, event topic, "
    "dan penyimpanan transaksi/limit yang persisten belum dikonfigurasi."
)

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
    # Fail closed: an unset API_TOKEN must never grant mutation access.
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
CORS_ALLOWED_ORIGINS = [
    origin.strip()
    for origin in (os.getenv("CORS_ALLOWED_ORIGINS") or "").split(",")
    if origin.strip()
]
CORS(app, resources={r"/*": {"origins": CORS_ALLOWED_ORIGINS}})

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
    if not PRESALE_RUNTIME_READY:
        return jsonify({
            "status": "unavailable",
            "message": PRESALE_RUNTIME_REASON,
            "total_supply": PRESALE_TOTAL_SUPPLY,
            "presale_allocation": PRESALE_ALLOCATION,
            "tokens_sold": None,
            "tokens_remaining": None,
            "current_batch": None,
            "batch_details": {},
            "batch_prices_usd": PRESALE_BATCH_PRICES_USD,
        }), 503

    return jsonify({"status": "error", "message": "Presale stats provider is not implemented."}), 503


@app.route("/api/buy", methods=["POST"])
def buy_presale():
    if not _is_authorized():
        return jsonify({"status": "error", "message": "Unauthorized"}), 401

    # Intentionally fail closed. Client-supplied amount_paid must never create
    # a purchase record or token allocation without verified chain evidence.
    return jsonify({
        "status": "unavailable",
        "message": PRESALE_RUNTIME_REASON,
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
