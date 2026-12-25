# VOIN Canonical Binary Protocol v1

Status: proposed implementation; CI validation required. This specification is the only source for protocol bytes and hashes. JSON is transport/debug representation only and MUST NOT be hashed.

## Encoding envelope

All integers are unsigned, fixed-width, big-endian. Strings are UTF-8 preceded by a u16 byte length (not character count); strings longer than 65,535 bytes are invalid. Maps are sorted by raw UTF-8 key bytes. No implicit Unicode normalization is performed: producers MUST submit identical UTF-8 byte sequences. Unknown, missing, or extra schema fields are rejected.

Every encoded object begins with ASCII VOIN, a one-byte object kind, and a big-endian u16 encoding version (currently 1).

## Transaction (object kind 1)

Field order:
1. chain_id: u64
2. sender: length-prefixed UTF-8
3. recipient: length-prefixed UTF-8
4. amount: u64
5. fee: u64
6. nonce: u64
7. data_count: u16
8. each data entry in ascending UTF-8 key-byte order: key string, value string

Sender and recipient MUST be non-empty. Data is a map of string keys to string values. Transaction ID is SHA-256 of VOIN:TXID:v1 followed by a zero byte and the encoded transaction.

## Block header (object kind 2)

Field order:
1. chain_id: u64
2. protocol_version: u16
3. height: u64
4. parent_hash: exactly 32 raw bytes
5. timestamp_ms: u64
6. proposer: length-prefixed UTF-8, non-empty
7. transactions_root: exactly 32 raw bytes
8. state_root: exactly 32 raw bytes

Hash strings decode to exactly 32 bytes. Block hash is SHA-256 of VOIN:BLOCK:v1, a zero byte, and encoded header.

## Transaction Merkle root

For each transaction ID (32 bytes), leaf = SHA-256(0x00 || tx_id_bytes). Internal node = SHA-256(0x01 || left_32 || right_32). If a level has an odd number of nodes, duplicate its final node. Empty-tree root = SHA-256 of VOIN:MERKLE:EMPTY:v1 followed by a zero byte. Transaction order is block order and MUST NOT be sorted.

## Account state root (object kind 3)

Field order:
1. chain_id: u64
2. protocol_version: u16
3. total_supply: u64
4. account_count: u32
5. accounts sorted by UTF-8 address bytes: address string, balance u64, nonce u64

Account address MUST be non-empty. State root = SHA-256 of VOIN:STATE:v1, a zero byte, and encoded account state.

## Invalid input rules

Reject missing/extra fields, wrong types (including booleans where integers are expected), negative values, values above the target unsigned integer width, empty addresses/proposer, malformed hashes, overlong strings, too many map/account entries, and non-string transaction data. There is no wrapping, truncation, float conversion, or implicit defaulting for protocol-required transaction fields.

## Cross-language conformance

tests/vectors/canonical_v1.json is the shared golden vector set. Rust is the reference implementation in crates/voin-core/src/canonical.rs; Python compatibility implementation is canonical_protocol.py. Both CI suites MUST verify identical encoded bytes and hashes. Any protocol change requires a new encoding version and a new vector set; do not silently alter v1.

## Migration boundary

The old Python chain's JSON hashing and existing persisted block hashes are legacy formats. This change does not rewrite or silently reinterpret historical Python ledger records. Export/reconciliation must identify legacy hash version and convert only through a separately reviewed migration process. Transaction signature payloads also require an explicit signature-domain/version migration before signing or verification is switched to v1.
