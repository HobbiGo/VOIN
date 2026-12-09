"""Server-side wallet authentication and investor ledger access.

This module deliberately does not submit blockchain transactions. It authenticates
wallet ownership and exposes only already-verified ledger rows to that wallet.
"""
from __future__ import annotations

import hashlib
import secrets
import sqlite3
import threading
import time
from typing import Any, Dict, List, Optional, Tuple

from eth_account import Account
from eth_account.messages import encode_defunct
from web3 import Web3


class InvestorWalletPortal:
    CHALLENGE_TTL_SECONDS = 300
    SESSION_TTL_SECONDS = 60 * 60 * 12

    def __init__(
        self,
        db_path: str,
        *,
        chain_id: int = 56,
        domain: str,
        session_ttl_seconds: int = SESSION_TTL_SECONDS,
    ) -> None:
        if chain_id != 56:
            raise ValueError("VOIN investor wallet authentication is restricted to BSC Mainnet (56).")
        if not isinstance(domain, str) or not domain.strip():
            raise ValueError("VOIN_PUBLIC_DOMAIN must be configured.")
        self.chain_id = chain_id
        self.domain = domain.strip().lower()
        self.session_ttl_seconds = int(session_ttl_seconds)
        self._lock = threading.RLock()
        self._db = sqlite3.connect(db_path, check_same_thread=False, isolation_level=None)
        self._db.row_factory = sqlite3.Row
        self._db.execute("PRAGMA foreign_keys = ON")
        self._db.executescript("""
            CREATE TABLE IF NOT EXISTS investor_wallet_challenges (
                nonce TEXT PRIMARY KEY,
                wallet TEXT NOT NULL,
                message TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                consumed_at INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_wallet_challenge_wallet
                ON investor_wallet_challenges(wallet, created_at);
            CREATE TABLE IF NOT EXISTS investor_wallet_sessions (
                token_hash TEXT PRIMARY KEY,
                wallet TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                revoked_at INTEGER,
                last_seen_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_wallet_sessions_wallet
                ON investor_wallet_sessions(wallet, expires_at);
            CREATE TABLE IF NOT EXISTS investor_wallet_challenge_limits (
                client_key TEXT PRIMARY KEY,
                window_started_at INTEGER NOT NULL,
                attempt_count INTEGER NOT NULL DEFAULT 0,
                blocked_until INTEGER NOT NULL DEFAULT 0
            );
        """)

    @staticmethod
    def _normalize_wallet(wallet: str) -> str:
        if not isinstance(wallet, str) or not Web3.is_address(wallet.strip()):
            raise ValueError("Invalid EVM wallet address.")
        return Web3.to_checksum_address(wallet.strip())

    @staticmethod
    def _token_hash(token: str) -> str:
        return hashlib.sha256(token.encode("utf-8")).hexdigest()

    def consume_challenge_rate_limit(
        self,
        client_key: str,
        *,
        max_attempts: int = 5,
        window_seconds: int = 300,
        now: Optional[int] = None,
    ) -> Dict[str, Any]:
        if not isinstance(client_key, str) or not client_key.strip():
            raise ValueError("Rate-limit client key is required.")
        if max_attempts < 1 or window_seconds < 1:
            raise ValueError("Rate-limit settings must be positive.")
        key = hashlib.sha256(client_key.strip().encode("utf-8")).hexdigest()
        timestamp = int(time.time() if now is None else now)
        with self._lock:
            self._db.execute("BEGIN IMMEDIATE")
            try:
                row = self._db.execute(
                    "SELECT window_started_at, attempt_count, blocked_until "
                    "FROM investor_wallet_challenge_limits WHERE client_key = ?",
                    (key,),
                ).fetchone()
                if row is None:
                    started, attempts, blocked_until = timestamp, 0, 0
                else:
                    started = int(row["window_started_at"])
                    attempts = int(row["attempt_count"])
                    blocked_until = int(row["blocked_until"])
                if blocked_until > timestamp:
                    self._db.execute("COMMIT")
                    return {"allowed": False, "retry_after": blocked_until - timestamp, "remaining": 0}
                if timestamp - started >= window_seconds:
                    started, attempts, blocked_until = timestamp, 0, 0
                if attempts >= max_attempts:
                    blocked_until = timestamp + window_seconds
                    self._db.execute(
                        "INSERT INTO investor_wallet_challenge_limits "
                        "(client_key, window_started_at, attempt_count, blocked_until) VALUES (?, ?, ?, ?) "
                        "ON CONFLICT(client_key) DO UPDATE SET window_started_at=excluded.window_started_at, "
                        "attempt_count=excluded.attempt_count, blocked_until=excluded.blocked_until",
                        (key, started, attempts, blocked_until),
                    )
                    self._db.execute("COMMIT")
                    return {"allowed": False, "retry_after": window_seconds, "remaining": 0}
                attempts += 1
                self._db.execute(
                    "INSERT INTO investor_wallet_challenge_limits "
                    "(client_key, window_started_at, attempt_count, blocked_until) VALUES (?, ?, ?, 0) "
                    "ON CONFLICT(client_key) DO UPDATE SET window_started_at=excluded.window_started_at, "
                    "attempt_count=excluded.attempt_count, blocked_until=0",
                    (key, started, attempts),
                )
                self._db.execute("COMMIT")
                return {"allowed": True, "retry_after": 0, "remaining": max_attempts - attempts}
            except Exception:
                self._db.execute("ROLLBACK")
                raise

    def create_challenge(self, wallet: str, now: Optional[int] = None) -> Dict[str, str]:
        checksum = self._normalize_wallet(wallet)
        timestamp = int(time.time() if now is None else now)
        nonce = secrets.token_hex(24)
        message = (
            f"{self.domain} wants you to sign in with your BSC wallet:\n"
            f"{checksum}\n\n"
            "Sign this message to authenticate with the VOIN Investor Dashboard. "
            "This request will not trigger a blockchain transaction.\n\n"
            f"URI: https://{self.domain}\n"
            "Version: 1\n"
            f"Chain ID: {self.chain_id}\n"
            f"Nonce: {nonce}\n"
            f"Issued At: {time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(timestamp))}\n"
            f"Expiration Time: {time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(timestamp + self.CHALLENGE_TTL_SECONDS))}"
        )
        with self._lock:
            self._db.execute(
                "INSERT INTO investor_wallet_challenges(nonce,wallet,message,created_at) VALUES(?,?,?,?)",
                (nonce, checksum.lower(), message, timestamp),
            )
            self._db.execute(
                "DELETE FROM investor_wallet_challenges WHERE created_at < ? OR consumed_at IS NOT NULL",
                (timestamp - self.CHALLENGE_TTL_SECONDS,),
            )
        return {"nonce": nonce, "message": message}

    def verify_challenge(
        self, wallet: str, nonce: str, signature: str, now: Optional[int] = None
    ) -> Tuple[str, str]:
        checksum = self._normalize_wallet(wallet)
        if not isinstance(nonce, str) or not nonce or not isinstance(signature, str) or not signature.strip():
            raise ValueError("Wallet, nonce, and signature are required.")
        timestamp = int(time.time() if now is None else now)
        with self._lock:
            row = self._db.execute(
                "SELECT message, wallet, created_at, consumed_at FROM investor_wallet_challenges WHERE nonce = ?",
                (nonce,),
            ).fetchone()
            if row is None or row["consumed_at"] is not None:
                raise ValueError("Challenge is invalid or already used.")
            if row["wallet"] != checksum.lower() or timestamp - int(row["created_at"]) > self.CHALLENGE_TTL_SECONDS:
                raise ValueError("Challenge expired or wallet mismatch.")
            try:
                recovered = Account.recover_message(
                    encode_defunct(text=row["message"]), signature=signature.strip()
                )
            except Exception as exc:
                raise ValueError("Wallet signature could not be verified.") from exc
            if recovered.lower() != checksum.lower():
                raise ValueError("Signature does not belong to the connected wallet.")

            raw_token = secrets.token_urlsafe(48)
            token_hash = self._token_hash(raw_token)
            self._db.execute("BEGIN IMMEDIATE")
            try:
                changed = self._db.execute(
                    "UPDATE investor_wallet_challenges SET consumed_at = ? "
                    "WHERE nonce = ? AND consumed_at IS NULL",
                    (timestamp, nonce),
                ).rowcount
                if changed != 1:
                    raise ValueError("Challenge was already consumed.")
                self._db.execute(
                    "INSERT INTO investor_wallet_sessions(token_hash,wallet,created_at,expires_at,last_seen_at) "
                    "VALUES(?,?,?,?,?)",
                    (token_hash, checksum.lower(), timestamp,
                     timestamp + self.session_ttl_seconds, timestamp),
                )
                self._db.execute("COMMIT")
            except Exception:
                self._db.execute("ROLLBACK")
                raise
            return raw_token, checksum

    def get_session_wallet(self, token: str, now: Optional[int] = None) -> Optional[str]:
        if not isinstance(token, str) or not token:
            return None
        timestamp = int(time.time() if now is None else now)
        with self._lock:
            row = self._db.execute(
                "SELECT wallet, expires_at, revoked_at FROM investor_wallet_sessions WHERE token_hash = ?",
                (self._token_hash(token),),
            ).fetchone()
            if row is None or row["revoked_at"] is not None or int(row["expires_at"]) <= timestamp:
                return None
            self._db.execute(
                "UPDATE investor_wallet_sessions SET last_seen_at = ? WHERE token_hash = ?",
                (timestamp, self._token_hash(token)),
            )
            return str(row["wallet"])

    def revoke_session(self, token: str, now: Optional[int] = None) -> bool:
        if not isinstance(token, str) or not token:
            return False
        timestamp = int(time.time() if now is None else now)
        with self._lock:
            result = self._db.execute(
                "UPDATE investor_wallet_sessions SET revoked_at = ? "
                "WHERE token_hash = ? AND revoked_at IS NULL",
                (timestamp, self._token_hash(token)),
            )
            return result.rowcount == 1

    def revoke_all_wallet_sessions(self, wallet: str, now: Optional[int] = None) -> int:
        checksum = self._normalize_wallet(wallet)
        timestamp = int(time.time() if now is None else now)
        with self._lock:
            result = self._db.execute(
                "UPDATE investor_wallet_sessions SET revoked_at = ? "
                "WHERE wallet = ? AND revoked_at IS NULL",
                (timestamp, checksum.lower()),
            )
            return int(result.rowcount)

    def get_verified_purchase_totals(self, wallet: str) -> Dict[str, Any]:
        checksum = self._normalize_wallet(wallet)
        with self._lock:
            rows = self._db.execute(
                "SELECT usd_value_wei, voin_amount_wei FROM processed_presale_txs "
                "WHERE lower(buyer) = ?",
                (checksum.lower(),),
            ).fetchall()
        # Wei values can exceed SQLite's signed 64-bit integer range; sum as Python ints.
        return {
            "purchase_count": len(rows),
            "total_usd_wei": str(sum(int(row["usd_value_wei"]) for row in rows)),
            "total_voin_wei": str(sum(int(row["voin_amount_wei"]) for row in rows)),
        }

    def get_verified_purchases(
        self, wallet: str, limit: int = 100, offset: int = 0
    ) -> List[Dict[str, Any]]:
        checksum = self._normalize_wallet(wallet)
        safe_limit = max(1, min(int(limit), 100))
        safe_offset = max(0, int(offset))
        with self._lock:
            rows = self._db.execute(
                "SELECT tx_hash, buyer, batch_id, usd_value_wei, voin_amount_wei, recorded_at_ns "
                "FROM processed_presale_txs WHERE lower(buyer) = ? "
                "ORDER BY recorded_at_ns DESC LIMIT ? OFFSET ?",
                (checksum.lower(), safe_limit, safe_offset),
            ).fetchall()
        return [
            {
                "tx_hash": row["tx_hash"],
                "wallet_address": row["buyer"],
                "batch_id": int(row["batch_id"]),
                "usd_value_wei": str(row["usd_value_wei"]),
                "voin_amount_wei": str(row["voin_amount_wei"]),
                "recorded_at_ns": int(row["recorded_at_ns"]),
                "verification_status": "verified",
            }
            for row in rows
        ]

    def close(self) -> None:
        with self._lock:
            self._db.close()
