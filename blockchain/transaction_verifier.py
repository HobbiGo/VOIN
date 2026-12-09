from __future__ import annotations

import json
import os
import re
import urllib.error
import urllib.request
from dataclasses import dataclass
from typing import Any, Callable, Dict, List, Optional, Set


# Deliberately empty; callers must provide explicit network-specific values.
DEFAULT_TREASURY_ADDRESS = ""
DEFAULT_RPC_URL = ""

PRESALE_START_TIMESTAMP = 1796083200
PRESALE_END_TIMESTAMP = 1861919999
MIN_PURCHASE_USD_WEI = 25 * (10 ** 18)
MAX_PURCHASE_USD_PER_BATCH_WEI = 10_000 * (10 ** 18)
TOTAL_BATCHES = 10
TIMESTAMP_TOLERANCE_SECONDS = 5
ENV_TOKENS_PURCHASED_FOR_TOPIC0 = (
    os.getenv("VOIN_TOKENS_PURCHASED_FOR_TOPIC0") or ""
).strip().lower()
_ADDRESS_RE = re.compile(r"^0x[0-9a-fA-F]{40}$")
_HASH_RE = re.compile(r"^0x[0-9a-fA-F]{64}$")
_ZERO_ADDRESS = "0x" + ("0" * 40)


@dataclass
class VerificationResult:
    valid: bool
    tx_hash: str
    chain_id: Optional[int] = None
    block_number: Optional[int] = None
    buyer: Optional[str] = None  # Backward-compatible alias for payer.
    payer: Optional[str] = None
    beneficiary: Optional[str] = None
    payment_token: Optional[str] = None
    amount_paid_raw: Optional[int] = None
    usd_value_wei: Optional[int] = None
    voin_amount_wei: Optional[int] = None
    batch_id: Optional[int] = None
    timestamp: Optional[int] = None
    reason: str = ""


def normalize_address(addr: Optional[str]) -> str:
    if not isinstance(addr, str) or not _ADDRESS_RE.fullmatch(addr.strip()):
        return ""
    return addr.strip().lower()


def is_valid_tx_hash(tx_hash: str) -> bool:
    return isinstance(tx_hash, str) and bool(_HASH_RE.fullmatch(tx_hash.strip()))


def _safe_int_hex(value: Any) -> Optional[int]:
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value if value >= 0 else None
    if not isinstance(value, str) or not value.startswith("0x"):
        return None
    try:
        return int(value, 16)
    except ValueError:
        return None


class BlockchainTransactionVerifier:
    """Read-only verifier for the canonical TokensPurchasedFor event.

    The caller must supply durable replay and beneficiary-quota readers.
    The caller's persistence layer must atomically reserve the transaction hash
    and update quota after verification; this class does not write database state.
    """

    def __init__(
        self,
        rpc_url: str = "",
        presale_contract_address: str = "",
        treasury_address: str = "",
        expected_chain_id: Optional[int] = None,
        timeout_seconds: int = 15,
        tokens_purchased_for_topic0: str = ENV_TOKENS_PURCHASED_FOR_TOPIC0,
        allowed_payment_tokens: Optional[Set[str]] = None,
        is_tx_hash_used: Optional[Callable[[str], bool]] = None,
        get_batch_spent_usd_wei: Optional[Callable[[str, int], int]] = None,
    ) -> None:
        self.presale_contract = normalize_address(presale_contract_address)
        if not self.presale_contract or self.presale_contract == _ZERO_ADDRESS:
            raise ValueError("VOIN_PRESALE_CONTRACT wajib berupa alamat kontrak valid dan non-zero")

        self.treasury_address = normalize_address(treasury_address)
        if not self.treasury_address or self.treasury_address == _ZERO_ADDRESS:
            raise ValueError("TREASURY_ADDRESS wajib berupa alamat valid dan non-zero")

        topic = (tokens_purchased_for_topic0 or "").strip().lower()
        if not _HASH_RE.fullmatch(topic):
            raise ValueError("VOIN_TOKENS_PURCHASED_FOR_TOPIC0 wajib berisi topic0 32-byte")
        self.tokens_purchased_for_topic0 = topic

        if not isinstance(rpc_url, str) or not rpc_url.startswith("https://"):
            raise ValueError("RPC wajib menggunakan URL HTTPS")
        if isinstance(expected_chain_id, bool) or expected_chain_id not in (56, 97):
            raise ValueError("expected_chain_id wajib 97 atau 56")
        if not isinstance(timeout_seconds, int) or timeout_seconds < 1 or timeout_seconds > 60:
            raise ValueError("timeout_seconds harus 1 sampai 60")
        if is_tx_hash_used is None or get_batch_spent_usd_wei is None:
            raise ValueError("Durable replay/quota database callbacks wajib tersedia")

        self.rpc_url = rpc_url
        self.expected_chain_id = expected_chain_id
        self.timeout_seconds = timeout_seconds
        self.is_tx_hash_used = is_tx_hash_used
        self.get_batch_spent_usd_wei = get_batch_spent_usd_wei

        if not allowed_payment_tokens:
            raise ValueError("VOIN_ALLOWED_PAYMENT_TOKENS wajib memuat aset pembayaran yang disetujui")
        self.allowed_payment_tokens: Set[str] = set()
        for token in allowed_payment_tokens:
            normalized = normalize_address(token)
            if not normalized:
                raise ValueError("allowed_payment_tokens berisi alamat tidak valid")
            self.allowed_payment_tokens.add(normalized)

    def _rpc_call(self, method: str, params: List[Any]) -> Any:
        payload = json.dumps({
            "jsonrpc": "2.0", "id": 1, "method": method, "params": params
        }).encode("utf-8")
        req = urllib.request.Request(
            self.rpc_url,
            data=payload,
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=self.timeout_seconds) as response:
                body = json.loads(response.read().decode("utf-8"))
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError) as exc:
            raise RuntimeError(f"RPC call failed ({method}): {exc}") from exc
        if not isinstance(body, dict) or body.get("error"):
            raise RuntimeError(f"RPC error ({method}): {body.get('error') if isinstance(body, dict) else 'invalid response'}")
        return body.get("result")

    def get_chain_id(self) -> int:
        value = _safe_int_hex(self._rpc_call("eth_chainId", []))
        if value is None:
            raise RuntimeError("RPC mengembalikan Chain ID tidak valid")
        return value

    def get_code(self, address: str) -> str:
        code = self._rpc_call("eth_getCode", [address, "latest"])
        if not isinstance(code, str) or not re.fullmatch(r"0x[0-9a-fA-F]*", code):
            raise RuntimeError("RPC mengembalikan bytecode tidak valid")
        return code

    def get_transaction_receipt(self, tx_hash: str) -> Optional[Dict[str, Any]]:
        result = self._rpc_call("eth_getTransactionReceipt", [tx_hash])
        return result if isinstance(result, dict) else None

    def get_transaction(self, tx_hash: str) -> Optional[Dict[str, Any]]:
        result = self._rpc_call("eth_getTransactionByHash", [tx_hash])
        return result if isinstance(result, dict) else None

    def get_block_timestamp(self, block_number_hex: str) -> Optional[int]:
        block = self._rpc_call("eth_getBlockByNumber", [block_number_hex, False])
        if not isinstance(block, dict):
            return None
        return _safe_int_hex(block.get("timestamp"))

    @staticmethod
    def _decode_indexed_address(topic_hex: Any) -> str:
        if not isinstance(topic_hex, str) or not _HASH_RE.fullmatch(topic_hex):
            return ""
        raw = topic_hex[2:].lower()
        if raw[:24] != "0" * 24:
            return ""
        return "0x" + raw[-40:]

    @staticmethod
    def _decode_uint256_words(data_hex: Any) -> List[int]:
        if not isinstance(data_hex, str) or not data_hex.startswith("0x"):
            raise ValueError("Invalid ABI data")
        raw = data_hex[2:]
        if not raw or len(raw) % 64 != 0 or not re.fullmatch(r"[0-9a-fA-F]+", raw):
            raise ValueError("Invalid ABI data length or encoding")
        return [int(raw[i:i + 64], 16) for i in range(0, len(raw), 64)]

    def _parse_tokens_purchased_for_log(self, log: Dict[str, Any]) -> Optional[Dict[str, Any]]:
        topics = log.get("topics")
        if not isinstance(topics, list) or len(topics) != 4:
            return None
        if not isinstance(topics[0], str) or topics[0].lower() != self.tokens_purchased_for_topic0:
            return None

        payer = self._decode_indexed_address(topics[1])
        beneficiary = self._decode_indexed_address(topics[2])
        payment_token = self._decode_indexed_address(topics[3])
        if not payer or not beneficiary or not payment_token:
            return None
        if payer == _ZERO_ADDRESS or beneficiary == _ZERO_ADDRESS:
            return None

        try:
            words = self._decode_uint256_words(log.get("data"))
        except ValueError:
            return None
        if len(words) != 5:
            return None
        amount_paid, usd_value, voin_amount, batch_id, timestamp = words
        if not (1 <= batch_id <= TOTAL_BATCHES):
            return None
        if amount_paid <= 0 or usd_value <= 0 or voin_amount <= 0:
            return None
        return {
            "payer": payer,
            "beneficiary": beneficiary,
            "payment_token": payment_token,
            "amount_paid_raw": amount_paid,
            "usd_value_wei": usd_value,
            "voin_amount_wei": voin_amount,
            "batch_id": batch_id,
            "timestamp": timestamp,
        }

    def verify_presale_transaction(
        self,
        tx_hash: str,
        expected_buyer: Optional[str] = None,
        expected_beneficiary: Optional[str] = None,
    ) -> VerificationResult:
        if not is_valid_tx_hash(tx_hash):
            return VerificationResult(valid=False, tx_hash=str(tx_hash), reason="Invalid tx_hash format")
        normalized_hash = tx_hash.strip().lower()

        try:
            if self.is_tx_hash_used(normalized_hash):
                return VerificationResult(valid=False, tx_hash=normalized_hash, reason="Transaction hash sudah pernah dipakai (replay)")
        except Exception as exc:
            return VerificationResult(valid=False, tx_hash=normalized_hash, reason=f"Gagal cek replay: {exc}")

        try:
            chain_id = self.get_chain_id()
            if chain_id != self.expected_chain_id:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason=f"Chain ID mismatch: got {chain_id}, expected {self.expected_chain_id}")

            deployed_code = self.get_code(self.presale_contract)
            if not re.fullmatch(r"0x[0-9a-fA-F]+", deployed_code) or re.fullmatch(r"0x0+", deployed_code):
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Presale address has no deployed bytecode")

            transaction = self.get_transaction(normalized_hash)
            receipt = self.get_transaction_receipt(normalized_hash)
            if not transaction or not receipt:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction receipt not found")
            if normalize_address(receipt.get("to")) != self.presale_contract or normalize_address(transaction.get("to")) != self.presale_contract:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction tidak ditujukan ke presale contract")
            if _safe_int_hex(receipt.get("status")) != 1:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Transaction reverted or receipt status invalid")

            block_number_hex = receipt.get("blockNumber")
            block_number = _safe_int_hex(block_number_hex)
            if block_number is None:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Block number tidak valid")
            block_ts = self.get_block_timestamp(block_number_hex)
            if block_ts is None or block_ts < PRESALE_START_TIMESTAMP or block_ts > PRESALE_END_TIMESTAMP:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, timestamp=block_ts, reason="Block timestamp di luar jadwal presale atau tidak tersedia")

            parsed = None
            for log in receipt.get("logs") or []:
                if normalize_address(log.get("address")) != self.presale_contract:
                    continue
                candidate = self._parse_tokens_purchased_for_log(log)
                if candidate is not None:
                    if parsed is not None:
                        return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, reason="Multiple canonical purchase events in one receipt are not supported")
                    parsed = candidate
            if parsed is None:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, timestamp=block_ts, reason="Canonical TokensPurchasedFor event not found")

            payer = parsed["payer"]
            beneficiary = parsed["beneficiary"]
            if normalize_address(receipt.get("from")) != payer or normalize_address(transaction.get("from")) != payer:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, reason="Event payer does not match transaction sender")
            if expected_buyer and normalize_address(expected_buyer) != payer:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, reason="Payer address does not match expected wallet")
            if expected_beneficiary and normalize_address(expected_beneficiary) != beneficiary:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, reason="Beneficiary address does not match expected receiving wallet")

            if abs(parsed["timestamp"] - block_ts) > TIMESTAMP_TOLERANCE_SECONDS:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, block_number=block_number, buyer=payer, payer=payer, beneficiary=beneficiary, reason="Event timestamp tidak cocok dengan block timestamp")

            payment_token = parsed["payment_token"]
            if payment_token not in self.allowed_payment_tokens:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, payment_token=payment_token, reason="Payment token tidak diizinkan")

            amount_paid_raw = parsed["amount_paid_raw"]
            if payment_token == _ZERO_ADDRESS:
                tx_value = _safe_int_hex(transaction.get("value"))
                if tx_value != amount_paid_raw:
                    return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, payment_token=payment_token, reason="BNB transaction value does not match purchase event")
            else:
                transfer_topic0 = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
                matching_transfer = False
                for payment_log in receipt.get("logs") or []:
                    topics = payment_log.get("topics") or []
                    if normalize_address(payment_log.get("address")) != payment_token or len(topics) != 3:
                        continue
                    if str(topics[0]).lower() != transfer_topic0:
                        continue
                    transfer_from = self._decode_indexed_address(topics[1])
                    transfer_to = self._decode_indexed_address(topics[2])
                    try:
                        transfer_amount = self._decode_uint256_words(payment_log.get("data"))[0]
                    except (ValueError, IndexError):
                        continue
                    if transfer_from == payer and transfer_to == self.treasury_address and transfer_amount == amount_paid_raw:
                        matching_transfer = True
                        break
                if not matching_transfer:
                    return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, payment_token=payment_token, reason="Treasury ERC20 Transfer event does not match purchase event")

            usd_value = parsed["usd_value_wei"]
            if usd_value < MIN_PURCHASE_USD_WEI:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, usd_value_wei=usd_value, reason="Purchase below $25 minimum")

            # Solidity fixes each batch price at batchId * 0.01 USD.
            expected_voin_amount = (usd_value * (10 ** 18)) // (parsed["batch_id"] * (10 ** 16))
            if parsed["voin_amount_wei"] != expected_voin_amount:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, usd_value_wei=usd_value, voin_amount_wei=parsed["voin_amount_wei"], reason="VOIN entitlement does not match the configured batch price")

            try:
                spent = self.get_batch_spent_usd_wei(beneficiary, parsed["batch_id"])
                if isinstance(spent, bool) or not isinstance(spent, int) or spent < 0:
                    raise ValueError("DB returned invalid spent amount")
            except Exception as exc:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, reason=f"Gagal hitung total batch beneficiary dari DB: {exc}")

            if spent + usd_value > MAX_PURCHASE_USD_PER_BATCH_WEI:
                return VerificationResult(valid=False, tx_hash=normalized_hash, chain_id=chain_id, buyer=payer, payer=payer, beneficiary=beneficiary, usd_value_wei=usd_value, reason="Purchase exceeds $10,000 max per beneficiary per batch")

            return VerificationResult(
                valid=True,
                tx_hash=normalized_hash,
                chain_id=chain_id,
                block_number=block_number,
                buyer=payer,
                payer=payer,
                beneficiary=beneficiary,
                payment_token=payment_token,
                amount_paid_raw=amount_paid_raw,
                usd_value_wei=usd_value,
                voin_amount_wei=parsed["voin_amount_wei"],
                batch_id=parsed["batch_id"],
                timestamp=block_ts,
                reason="Verified on-chain",
            )
        except Exception as exc:
            return VerificationResult(valid=False, tx_hash=normalized_hash, reason=str(exc))
