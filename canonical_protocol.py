"""VOIN canonical binary protocol v1; JSON is transport only, never hashed."""
from __future__ import annotations
import hashlib
from collections.abc import Mapping

MAGIC = b"VOIN"
VERSION = 1
U64_MAX = (1 << 64) - 1

class CanonicalEncodingError(ValueError):
    pass

def _uint(value: int, bits: int, field: str) -> bytes:
    if type(value) is not int or not 0 <= value < (1 << bits):
        raise CanonicalEncodingError(f"{field} must be an unsigned {bits}-bit integer")
    return value.to_bytes(bits // 8, "big")

def _string(value: str, field: str, allow_empty: bool = True) -> bytes:
    if not isinstance(value, str) or (not allow_empty and not value.strip()):
        raise CanonicalEncodingError(f"{field} must be a non-empty string")
    raw = value.encode("utf-8", errors="strict")
    if len(raw) > 0xFFFF:
        raise CanonicalEncodingError(f"{field} exceeds 65535 UTF-8 bytes")
    return len(raw).to_bytes(2, "big") + raw

def _hash32(value: str, field: str) -> bytes:
    if not isinstance(value, str):
        raise CanonicalEncodingError(f"{field} must be hex")
    try:
        raw = bytes.fromhex(value)
    except ValueError as exc:
        raise CanonicalEncodingError(f"{field} must be hex") from exc
    if len(raw) != 32:
        raise CanonicalEncodingError(f"{field} must be exactly 32 bytes")
    return raw

def encode_transaction(tx: Mapping) -> bytes:
    required = {"chain_id", "sender", "recipient", "amount", "fee", "nonce", "data"}
    if not isinstance(tx, Mapping) or set(tx) != required:
        raise CanonicalEncodingError("transaction fields must exactly match protocol schema")
    data = tx["data"]
    if not isinstance(data, Mapping) or any(not isinstance(k, str) or not isinstance(v, str) for k, v in data.items()):
        raise CanonicalEncodingError("transaction data must be a string-to-string map")
    if len(data) > 0xFFFF:
        raise CanonicalEncodingError("too many transaction data entries")
    out = bytearray(MAGIC + b"\x01" + _uint(VERSION, 16, "version"))
    out += _uint(tx["chain_id"], 64, "chain_id")
    out += _string(tx["sender"], "sender", allow_empty=False)
    out += _string(tx["recipient"], "recipient", allow_empty=False)
    out += _uint(tx["amount"], 64, "amount")
    out += _uint(tx["fee"], 64, "fee")
    out += _uint(tx["nonce"], 64, "nonce")
    entries = sorted(data.items(), key=lambda item: item[0].encode("utf-8"))
    out += _uint(len(entries), 16, "data_count")
    for key, value in entries:
        out += _string(key, "data key") + _string(value, "data value")
    return bytes(out)

def transaction_id(tx: Mapping) -> str:
    return hashlib.sha256(b"VOIN:TXID:v1\0" + encode_transaction(tx)).hexdigest()

def transaction_merkle_root(transaction_ids: list[str]) -> str:
    if not transaction_ids:
        return hashlib.sha256(b"VOIN:MERKLE:EMPTY:v1\0").hexdigest()
    level = []
    for item in transaction_ids:
        raw = _hash32(item, "transaction id")
        level.append(hashlib.sha256(b"\x00" + raw).digest())
    while len(level) > 1:
        if len(level) % 2:
            level.append(level[-1])
        level = [hashlib.sha256(b"\x01" + level[i] + level[i + 1]).digest()
                 for i in range(0, len(level), 2)]
    return level[0].hex()

def encode_block_header(header: Mapping) -> bytes:
    required = {"chain_id", "protocol_version", "height", "parent_hash", "timestamp_ms",
                "proposer", "transactions_root", "state_root"}
    if not isinstance(header, Mapping) or set(header) != required:
        raise CanonicalEncodingError("block header fields must exactly match protocol schema")
    proposer = _string(header["proposer"], "proposer", allow_empty=False)
    return (MAGIC + b"\x02" + _uint(VERSION, 16, "version")
            + _uint(header["chain_id"], 64, "chain_id")
            + _uint(header["protocol_version"], 16, "protocol_version")
            + _uint(header["height"], 64, "height")
            + _hash32(header["parent_hash"], "parent_hash")
            + _uint(header["timestamp_ms"], 64, "timestamp_ms")
            + proposer
            + _hash32(header["transactions_root"], "transactions_root")
            + _hash32(header["state_root"], "state_root"))

def block_hash(header: Mapping) -> str:
    return hashlib.sha256(b"VOIN:BLOCK:v1\0" + encode_block_header(header)).hexdigest()

def encode_account_state(chain_id: int, protocol_version: int, total_supply: int,
                         accounts: Mapping[str, Mapping[str, int]]) -> bytes:
    if not isinstance(accounts, Mapping) or len(accounts) > 0xFFFFFFFF:
        raise CanonicalEncodingError("invalid accounts map")
    entries = sorted(accounts.items(), key=lambda item: item[0].encode("utf-8"))
    out = bytearray(MAGIC + b"\x03" + _uint(VERSION, 16, "version"))
    out += _uint(chain_id, 64, "chain_id")
    out += _uint(protocol_version, 16, "protocol_version")
    out += _uint(total_supply, 64, "total_supply")
    out += _uint(len(entries), 32, "account_count")
    for address, state in entries:
        if not isinstance(state, Mapping) or set(state) != {"balance", "nonce"}:
            raise CanonicalEncodingError("account must contain balance and nonce")
        out += _string(address, "account address", allow_empty=False)
        out += _uint(state["balance"], 64, "balance")
        out += _uint(state["nonce"], 64, "nonce")
    return bytes(out)

def account_state_root(chain_id: int, protocol_version: int, total_supply: int,
                       accounts: Mapping[str, Mapping[str, int]]) -> str:
    return hashlib.sha256(b"VOIN:STATE:v1\0" + encode_account_state(
        chain_id, protocol_version, total_supply, accounts)).hexdigest()
