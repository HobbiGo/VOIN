from __future__ import annotations

import json
import os
import urllib.error
import urllib.request
from dataclasses import dataclass
from typing import Any, Callable, Dict, List, Optional, Set

from web3 import Web3


DEFAULT_TREASURY_ADDRESS = os.getenv("TREASURY_ADDRESS", "").strip()
DEFAULT_RPC_URL = os.getenv("BSC_RPC_URL", "https://bsc-dataseed.binance.org/")

PRESALE_START_TIMESTAMP = 1796083200  # 2026-12-01 00:00:00 UTC
PRESALE_END_TIMESTAMP = 1861919999    # 2028-12-31 23:59:59 UTC

MIN_PURCHASE_USD_WEI = 25 * (10 ** 18)
MAX_PURCHASE_USD_PER_BATCH_WEI = 10_000 * (10 ** 18)
TOTAL_BATCHES = 10
TIMESTAMP_TOLERANCE_SECONDS = 5

ENV_TOKENS_PURCHASED_TOPIC0 = (os.getenv("VOIN_TOKENS_PURCHASED_TOPIC0") or "").strip()
ENV_PRESALE_CODE_HASH = (os.getenv("VOIN_PRESALE_CODE_HASH") or "").strip().lower()
ERC20_TRANSFER_TOPIC0 = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
ZERO_ADDRESS = "0x0000000000000000000000000000000000000000"


@dataclass
class VerificationResult:
    valid: bool
    tx_hash: str
    chain_id: Optional[int] = None
    block_number: Optional[int] = None
    buyer: Optional[str] = None
    payment_token: Optional[str] = None
    amount_paid_raw: Optional[int] = None
    usd_value_wei: Optional[int] = None
    voin_amount_wei: Optional[int] = None
    batch_id: Optional[int] = None
    timestamp: Optional[int] = None
    reason: str = ""


def normalize_address(addr: Optional[str]) -> str:
    if not addr or not isinstance(addr, str):
        return ""
    cleaned = addr.strip()
    if not cleaned.startswith("0x") or len(cleaned) != 42:
        return ""
    try:
        int(cleaned[2:], 16)
    except ValueError:
        return ""
    return cleaned.lower()


def is_valid_tx_hash(tx_hash: str) -> bool:
    if not isinstance(tx_hash, str):
        return False
    h = tx_hash.strip()
    if not h.startswith("0x") or len(h) != 66:
        return False
    try:
        int(h[2:], 16)
        return True
    except ValueError:
        return False


def _safe_int_hex(value: Any, default: int = 0) -> Optional[int]:
    try:
        if isinstance(value, int):
            return value
        if isinstance(value, str):
            return int(value, 16)
    except (ValueError, TypeError):
        return None
    return default


class BlockchainTransactionVerifier:
    def __init__(
        self,
        rpc_url: str = DEFAULT_RPC_URL,
        presale_contract_address: str = "",
        treasury_address: str = DEFAULT_TREASURY_ADDRESS,
        expected_chain_id: Optional[int] = 56,
        timeout_seconds: int = 15,
        tokens_purchased_topic0: str = ENV_TOKENS_PURCHASED_TOPIC0,
        allowed_payment_tokens: Optional[Set[str]] = None,
        is_tx_hash_used: Optional[Callable[[str], bool]] = None,
        get_batch_spent_usd_wei: Optional[Callable[[str, int], int]] = None,
    ) -> None:
        self.presale_contract = normalize_address(presale_contract_address)
        if not self.presale_contract:
            raise ValueError("presale_contract_address wajib diisi dan harus alamat EVM yang valid")

        self.tokens_purchased_topic0 = (tokens_purchased_topic0 or "").strip().lower()
        if not self.tokens_purchased_topic0.startswith("0x") or len(self.tokens_purchased_topic0) != 66:
            raise ValueError("VOIN_TOKENS_PURCHASED_TOPIC0 wajib diisi (keccak topic0 32 bytes, 0x + 64 hex)")

        self.treasury_address = normalize_address(treasury_address)
        if not self.treasury_address:
            raise ValueError("treasury_address wajib diisi dan harus alamat EVM yang valid")

        self.rpc_url = rpc_url
        self.expected_chain_id = expected_chain_id
        self.timeout_seconds = timeout_seconds
        self.expected_presale_code_hash = ENV_PRESALE_CODE_HASH

        self.allowed_payment_tokens: Set[str] = set()
        if allowed_payment_tokens:
            for tok in allowed_payment_tokens:
                norm = normalize_address(tok)
                if norm:
                    self.allowed_payment_tokens.add(norm)

        if is_tx_hash_used is None or get_batch_spent_usd_wei is None:
            raise ValueError("is_tx_hash_used dan get_batch_spent_usd_wei wajib diisi (baca dari DB)")
        self.is_tx_hash_used = is_tx_hash_used
        self.get_batch_spent_usd_wei = get_batch_spent_usd_wei

    def _rpc_call(self, method: str, params: List[Any]) -> Any:
        payload = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode("utf-8")
        req = urllib.request.Request(self.rpc_url, data=payload, headers={"Content-Type": "application/json"}, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=self.timeout_seconds) as resp:
                body = json.loads(resp.read().decode("utf-8"))
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
            raise RuntimeError(f"RPC call failed ({method}): {exc}") from exc
        if "error" in body and body["error"] is not None:
            raise RuntimeError(f"RPC error ({method}): {body['error']}")
        return body.get("result")

    def get_chain_id(self) -> int:
        res = self._rpc_call("eth_chainId", [])
        parsed = _safe_int_hex(res)
        if parsed is None:
            raise RuntimeError(f"Invalid chainId dari RPC: {res!r}")
        return parsed

    def get_transaction_receipt(self, tx_hash: str) -> Optional[Dict[str, Any]]:
        return self._rpc_call("eth_getTransactionReceipt", [tx_hash])

    def get_transaction(self, tx_hash: str) -> Optional[Dict[str, Any]]:
        return self._rpc_call("eth_getTransactionByHash", [tx_hash])

    def _verify_contract_and_treasury(self, block_number_hex: str) -> bool:
        # Require a pinned runtime bytecode hash so the reviewed source is tied to
        # the deployed contract, rather than trusting an address alone.
        if not self.expected_presale_code_hash.startswith("0x") or len(self.expected_presale_code_hash) != 66:
            raise RuntimeError("VOIN_PRESALE_CODE_HASH belum dikonfigurasi; verifikasi pembayaran ditolak.")
        code = self._rpc_call("eth_getCode", [self.presale_contract, block_number_hex])
        if not isinstance(code, str) or code in ("0x", "0x0"):
            raise RuntimeError("Presale contract bytecode tidak ditemukan pada block transaksi.")
        actual_hash = "0x" + Web3.keccak(hexstr=code).hex().removeprefix("0x")
        if actual_hash.lower() != self.expected_presale_code_hash:
            raise RuntimeError("Runtime bytecode presale contract tidak cocok dengan hash yang disetujui.")

        selector = "0x" + Web3.keccak(text="treasury()")[:4].hex().removeprefix("0x")
        treasury_word = self._rpc_call(
            "eth_call",
            [{"to": self.presale_contract, "data": selector}, block_number_hex],
        )
        actual_treasury = self._decode_indexed_address(treasury_word)
        if normalize_address(actual_treasury) != self.treasury_address:
            raise RuntimeError("Alamat Treasury pada storage kontrak tidak cocok dengan Treasury server.")
        return True

    def _is_payment_token_allowed(self, payment_token: str) -> bool:
        # Empty or malformed configuration intentionally rejects every token.
        return normalize_address(payment_token) in self.allowed_payment_tokens

    def _verify_payment_transfer(
        self,
        tx: Dict[str, Any],
        receipt: Dict[str, Any],
        buyer: str,
        payment_token: str,
        amount_paid_raw: int,
    ) -> bool:
        tx_from = normalize_address(tx.get("from"))
        if tx_from != normalize_address(buyer):
            raise RuntimeError("Pengirim transaksi tidak cocok dengan buyer pada event.")
        tx_value = _safe_int_hex(tx.get("value", "0x0"))
        if tx_value is None:
            raise RuntimeError("Nilai transaksi tidak valid.")
        if normalize_address(payment_token) == ZERO_ADDRESS:
            if tx_value != int(amount_paid_raw):
                raise RuntimeError("Nilai BNB pada transaksi tidak cocok dengan amountPaidRaw.")
            return True
        if tx_value != 0:
            raise RuntimeError("Transaksi ERC20 tidak boleh membawa native BNB.")
        for log in receipt.get("logs") or []:
            if normalize_address(log.get("address")) != normalize_address(payment_token):
                continue
            topics = log.get("topics") or []
            if len(topics) < 3 or str(topics[0]).lower() != ERC20_TRANSFER_TOPIC0:
                continue
            sender = self._decode_indexed_address(topics[1])
            recipient = self._decode_indexed_address(topics[2])
            try:
                transferred = self._decode_uint256_words(log.get("data", "0x"))[0]
            except (ValueError, IndexError):
                continue
            if (
                normalize_address(sender) == normalize_address(buyer)
                and normalize_address(recipient) == self.treasury_address
                and transferred == int(amount_paid_raw)
            ):
                return True
        raise RuntimeError("Log ERC20 Transfer ke Treasury tidak ditemukan atau jumlahnya tidak cocok.")

    def get_block_timestamp(self, block_number_hex: str) -> Optional[int]:
        block = self._rpc_call("eth_getBlockByNumber", [block_number_hex, False])
        if not block or "timestamp" not in block:
            return None
        return _safe_int_hex(block["timestamp"])

    @staticmethod
    def _decode_indexed_address(topic_hex: str) -> str:
        if not topic_hex or len(topic_hex) < 42:
            return ""
        return "0x" + topic_hex[-40:].lower()

    @staticmethod
    def _decode_uint256_words(data_hex: str) -> List[int]:
        raw = data_hex[2:] if isinstance(data_hex, str) and data_hex.startswith("0x") else data_hex
        if not isinstance(raw, str) or len(raw) % 64 != 0 or len(raw) == 0:
            raise ValueError("Invalid ABI data length")
        words: List[int] = []
        for i in range(0, len(raw), 64):
            words.append(int(raw[i : i + 64], 16))
        return words

    def _parse_tokens_purchased_log(self, log: Dict[str, Any]) -> Optional[Dict[str, Any]]:
        topics = log.get("topics") or []
        if len(topics) < 4:
            return None
        if topics[0].lower() != self.tokens_purchased_topic0:
            return None
        buyer = self._decode_indexed_address(topics[1])
        payment_token = self._decode_indexed_address(topics[2])
        batch_id = _safe_int_hex(topics[3])
        if batch_id is None or not (1 <= batch_id <= TOTAL_BATCHES):
            return None
        if not normalize_address(buyer) or not normalize_address(payment_token):
            return None
        try:
            words = self._decode_uint256_words(log.get("data", "0x"))
        except ValueError:
            return None
        if len(words) < 4:
            return None
        return {
            "buyer": buyer,
            "payment_token": payment_token,
            "batch_id": batch_id,
            "amount_paid_raw": words[0],
            "usd_value_wei": words[1],
            "voin_amount_wei": words[2],
            "timestamp": words[3],
        }

    def verify_presale_transaction(self, tx_hash: str, expected_buyer: Optional[str] = None) -> VerificationResult:
        if not is_valid_tx_hash(tx_hash):
            return VerificationResult(valid=False, tx_hash=tx_hash, reason="Invalid tx_hash format")
        normalized_hash = tx_hash.strip().lower()
        try:
            if self.is_tx_hash_used(normalized_hash):
                return VerificationResult(valid=False, tx_hash=normalized_hash, reason="Transaction hash sudah pernah dipakai (replay)")
        except Exception as exc:
            return VerificationResult(valid=False, tx_hash=normalized_hash, reason=f"Gagal cek replay: {exc}")
        try:
            chain_id = self.get_chain_id()
            if self.expected_chain_id is not None and chain_id != self.expected_chain_id:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason=f"Chain ID mismatch: got {chain_id}, expected {self.expected_chain_id}")
            receipt = self.get_transaction_receipt(normalized_hash)
            if not receipt:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction receipt not found (pending or nonexistent)")
            receipt_to = normalize_address(receipt.get("to"))
            if receipt_to != self.presale_contract:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction tidak ditujukan ke presale contract")
            status = _safe_int_hex(receipt.get("status", "0x0"))
            if status is None:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Status transaksi tidak valid dari RPC")
            if status != 1:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction reverted on-chain")
            block_num_hex = receipt.get("blockNumber", "0x0")
            block_number = _safe_int_hex(block_num_hex)
            if block_number is None:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Block number tidak valid dari RPC")
            self._verify_contract_and_treasury(block_num_hex)
            tx = self.get_transaction(normalized_hash)
            if not tx:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, reason="Transaction details not found")
            block_ts = self.get_block_timestamp(block_num_hex)
            if block_ts is None:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, reason="Block timestamp tidak ditemukan")
            if block_ts < PRESALE_START_TIMESTAMP:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, timestamp=block_ts, reason="Transaction timestamp is before presale start (2026-12-01 UTC)")
            if block_ts > PRESALE_END_TIMESTAMP:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, timestamp=block_ts, reason="Transaction timestamp is after presale end (2028-12-31 UTC)")
            logs = receipt.get("logs") or []
            parsed_event: Optional[Dict[str, Any]] = None
            for log in logs:
                log_addr = normalize_address(log.get("address"))
                if log_addr != self.presale_contract:
                    continue
                candidate = self._parse_tokens_purchased_log(log)
                if candidate is not None:
                    parsed_event = candidate
                    break
            if not parsed_event:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, timestamp=block_ts, reason="No valid TokensPurchased event found for presale contract")
            buyer = parsed_event["buyer"]
            if expected_buyer and normalize_address(expected_buyer) != buyer:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, reason="Buyer address does not match expected wallet")
            event_ts = parsed_event["timestamp"]
            if event_ts is not None and abs(event_ts - block_ts) > TIMESTAMP_TOLERANCE_SECONDS:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, timestamp=block_ts, reason="Event timestamp tidak cocok dengan block timestamp")
            payment_token = parsed_event["payment_token"]
            self._verify_payment_transfer(
                tx, receipt, buyer, payment_token, parsed_event["amount_paid_raw"]
            )
            if not self._is_payment_token_allowed(payment_token):
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, payment_token=payment_token, reason="Payment token tidak diizinkan atau allowlist belum dikonfigurasi")
            usd_value_wei = parsed_event["usd_value_wei"]
            voin_amount_wei = parsed_event["voin_amount_wei"]
            batch_id = parsed_event["batch_id"]
            if usd_value_wei < MIN_PURCHASE_USD_WEI:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, usd_value_wei=usd_value_wei, reason="Purchase below $25 minimum")
            if voin_amount_wei <= 0:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, usd_value_wei=usd_value_wei, voin_amount_wei=voin_amount_wei, reason="VOIN amount harus lebih dari 0")
            try:
                existing_batch_spent = self.get_batch_spent_usd_wei(buyer, batch_id)
            except Exception as exc:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, usd_value_wei=usd_value_wei, reason=f"Gagal hitung total batch dari DB: {exc}")
            if existing_batch_spent + usd_value_wei > MAX_PURCHASE_USD_PER_BATCH_WEI:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, usd_value_wei=usd_value_wei, reason="Purchase exceeds $10,000 max per wallet per batch")
            return VerificationResult(valid=True, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=buyer, payment_token=payment_token, amount_paid_raw=parsed_event["amount_paid_raw"], usd_value_wei=usd_value_wei, voin_amount_wei=voin_amount_wei, batch_id=batch_id, timestamp=block_ts, reason="Verified on-chain")
        except Exception as exc:
            return VerificationResult(valid=False, tx_hash=normalized_hash, reason=str(exc))
