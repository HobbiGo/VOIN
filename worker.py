import io
from urllib.parse import urlparse
from js import Response

from security.gateway import VOINSecurityGateway
from security.api import VOINSecurityAPIEngine
from security.integration import VOINSecurityIntegration
from security.dashboard import VOINSecurityDashboard
from security.alert import VOINAlertEngine
from security.audit import VOINAuditEngine
from security.monitor import VOINSecurityMonitor
from security.rate_limit import VOINRateLimitEngine
from security.storage import VOINStorageEngine
from security.d1_storage import VOIND1StorageEngine
from security.d1_rate_limit import VOIND1RateLimitEngine

try:
    from blockchain.network_config import resolve_network_config
    from blockchain.transaction_verifier import (
        BlockchainTransactionVerifier,
        VerificationResult,
    )
except Exception:
    resolve_network_config = None
    BlockchainTransactionVerifier = None
    VerificationResult = None


def build_presale_verifier(
    env,
    *,
    is_tx_hash_used=None,
    get_batch_spent_usd_wei=None,
):
    if resolve_network_config is None or BlockchainTransactionVerifier is None:
        raise RuntimeError("Network configuration or transaction verifier is unavailable")

    # These callbacks must be backed by durable storage with unique tx-hash
    # constraints and atomic beneficiary/batch quota updates.
    if not callable(is_tx_hash_used) or not callable(get_batch_spent_usd_wei):
        raise RuntimeError(
            "Presale verification is disabled until durable replay and quota "
            "database callbacks are injected."
        )

    network = resolve_network_config(env)
    presale_contract = getattr(env, "VOIN_PRESALE_CONTRACT", None) or ""
    treasury_address = getattr(env, "TREASURY_ADDRESS", None) or ""
    event_topic = getattr(env, "VOIN_TOKENS_PURCHASED_FOR_TOPIC0", None) or ""
    if not presale_contract:
        raise ValueError("VOIN_PRESALE_CONTRACT wajib dikonfigurasi")
    if not treasury_address:
        raise ValueError("TREASURY_ADDRESS wajib dikonfigurasi")
    if not event_topic:
        raise ValueError("VOIN_TOKENS_PURCHASED_FOR_TOPIC0 wajib dikonfigurasi")

    raw_tokens = getattr(env, "VOIN_ALLOWED_PAYMENT_TOKENS", None) or ""
    allowed_tokens = {
        token.strip().lower()
        for token in str(raw_tokens).split(",")
        if token.strip()
    }

    return BlockchainTransactionVerifier(
        rpc_url=network.rpc_url,
        presale_contract_address=presale_contract,
        treasury_address=treasury_address,
        expected_chain_id=network.chain_id,
        tokens_purchased_for_topic0=event_topic,
        allowed_payment_tokens=allowed_tokens,
        is_tx_hash_used=is_tx_hash_used,
        get_batch_spent_usd_wei=get_batch_spent_usd_wei,
    )


def verify_presale_tx_hash(
    env,
    tx_hash: str,
    expected_buyer: str | None = None,
    expected_beneficiary: str | None = None,
    *,
    is_tx_hash_used=None,
    get_batch_spent_usd_wei=None,
) -> dict:
    try:
        verifier = build_presale_verifier(
            env,
            is_tx_hash_used=is_tx_hash_used,
            get_batch_spent_usd_wei=get_batch_spent_usd_wei,
        )
        result = verifier.verify_presale_transaction(
            tx_hash=tx_hash,
            expected_buyer=expected_buyer,
            expected_beneficiary=expected_beneficiary,
        )
    except Exception as exc:
        return {
            "valid": False,
            "tx_hash": tx_hash,
            "reason": str(exc),
        }

    return {
        "valid": result.valid,
        "tx_hash": result.tx_hash,
        "chain_id": result.chain_id,
        "block_number": result.block_number,
        "buyer": result.buyer,
        "payer": result.payer,
        "beneficiary": result.beneficiary,
        "payment_token": result.payment_token,
        "amount_paid_raw": result.amount_paid_raw,
        "usd_value_wei": result.usd_value_wei,
        "voin_amount_wei": result.voin_amount_wei,
        "batch_id": result.batch_id,
        "timestamp": result.timestamp,
        "reason": result.reason,
    }

def build_gateway(env):
    api_token = getattr(env, "API_TOKEN", None) or ""
    host = getattr(env, "GATEWAY_HOST", None) or "0.0.0.0"
    port = int(getattr(env, "GATEWAY_PORT", None) or 5000)

    max_attempts = int(getattr(env, "MAX_ATTEMPTS", None) or 10)
    window_seconds = int(getattr(env, "WINDOW_SECONDS", None) or 60)
    cooldown_seconds = int(getattr(env, "COOLDOWN_SECONDS", None) or 300)
    expiry_seconds = int(getattr(env, "EXPIRY_SECONDS", None) or 300)

    d1_db = getattr(env, "DB", None)
    if d1_db is not None:
        storage = VOIND1StorageEngine(database=d1_db)
        rate_limit_engine = VOIND1RateLimitEngine(
            database=d1_db,
            max_attempts=max_attempts,
            window_seconds=window_seconds,
            cooldown_seconds=cooldown_seconds,
        )
    else:
        db_path = getattr(env, "DATABASE_PATH", None) or "/tmp/voin_security.db"
        storage = VOINStorageEngine(database_path=db_path)
        rate_limit_engine = VOINRateLimitEngine(
            storage=storage,
            max_attempts=max_attempts,
            window_seconds=window_seconds,
            cooldown_seconds=cooldown_seconds,
        )

    audit_engine = VOINAuditEngine(storage=storage)
    alert_engine = VOINAlertEngine(storage=storage)
    monitor_engine = VOINSecurityMonitor(audit_engine=audit_engine)

    dashboard = VOINSecurityDashboard(
        storage=storage,
        audit_engine=audit_engine,
        monitor_engine=monitor_engine,
        alert_engine=alert_engine,
        rate_limit_engine=rate_limit_engine,
    )

    api_engine = VOINSecurityAPIEngine(
        dashboard=dashboard,
        api_token=api_token,
        alert_engine=alert_engine,
        monitor_engine=monitor_engine,
        rate_limit_engine=rate_limit_engine,
    )

    security_integration = VOINSecurityIntegration(
        expiry_seconds=expiry_seconds,
        max_attempts=max_attempts,
        window_seconds=window_seconds,
        cooldown_seconds=cooldown_seconds,
    )

    return VOINSecurityGateway(
        api_engine=api_engine,
        security_integration=security_integration,
        host=host,
        port=port,
    )


async def _read_request_body_bytes(request) -> bytes:
    method = (request.method or "GET").upper()
    if method in ("GET", "HEAD"):
        return b""
    text_body = await request.text()
    if not text_body:
        return b""
    return text_body.encode("utf-8")


async def on_fetch(request, env, ctx):
    gateway = build_gateway(env)

    parsed = urlparse(str(request.url))
    method = (request.method or "GET").upper()
    path = parsed.path or "/"
    query_string = parsed.query or ""

    auth_header = request.headers.get("Authorization") or ""
    content_type = request.headers.get("Content-Type") or ""
    body_bytes_in = await _read_request_body_bytes(request)

    environ = {
        "REQUEST_METHOD": method,
        "PATH_INFO": path,
        "QUERY_STRING": query_string,
        "HTTP_AUTHORIZATION": auth_header,
        "CONTENT_TYPE": content_type,
        "CONTENT_LENGTH": str(len(body_bytes_in)),
        "wsgi.input": io.BytesIO(body_bytes_in),
        "wsgi.url_scheme": parsed.scheme or "https",
        "SERVER_NAME": parsed.hostname or "localhost",
        "SERVER_PORT": str(parsed.port or (443 if (parsed.scheme or "https") == "https" else 80)),
    }

    response_data = {
        "status": "500 Internal Server Error",
        "headers": [],
    }

    def start_response(status, headers, exc_info=None):
        response_data["status"] = status
        response_data["headers"] = headers

    body_chunks = gateway.application(environ, start_response)
    body_bytes_out = b"".join(body_chunks)
    status_code = int(str(response_data["status"]).split(" ")[0])

    return Response.new(
        body_bytes_out,
        status=status_code,
        headers=dict(response_data["headers"]),
    )
