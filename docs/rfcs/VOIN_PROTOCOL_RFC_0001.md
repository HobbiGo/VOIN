# VOIN Protocol RFC 0001 — Protocol Identity, Transaction Envelope, and Wire-Format Freeze

**Status:** Draft 0.1 — under review; NOT frozen  
**Target protocol:** VOIN Layer-1 v1  
**Created:** 2026-12-26  
**Depends on:** VOIN Master Technical Blueprint v1.0

> This RFC is the working specification for Order 1 of the VOIN development workflow. No field layout, hash, address, or signature format becomes canonical until the open decisions are resolved, golden vectors are committed, and the RFC is explicitly marked Accepted / Frozen.

## 1. Summary

This RFC defines the process and proposed baseline for freezing VOIN's protocol identity, canonical transaction encoding, block-header encoding, state commitments, transaction identifiers, and signature-domain separation.

The primary objective is deterministic interpretation: two independent implementations receiving the same valid protocol object must derive the same canonical bytes, identifiers, commitments, and validation result.

JSON is permitted for RPC transport, debugging, and human-readable fixtures only. JSON serialization MUST NOT be used directly as the source of transaction IDs, block hashes, Merkle leaves, state roots, or signature preimages.

## 2. Current repository baseline

The main branch currently contains:

- docs/CANONICAL_BINARY_PROTOCOL_V1.md;
- crates/voin-core/src/canonical.rs;
- tests/vectors/canonical_v1.json;
- docs/TRANSACTION_SIGNATURE_VERIFICATION_V1.md;
- a Rust Transaction model with string sender/recipient, u64 amount/fee/nonce, and a string-to-string data map;
- a block-header encoder and transaction Merkle-root implementation;
- an account-state commitment that currently serializes the complete account map before hashing.

These files are a useful implementation baseline, but their existence does not mean the protocol is frozen or production-ready.

### 2.1 Known specification gaps to resolve

1. **Required fields and defaults:** the canonical document says missing fields are rejected, while the current Rust Transaction serde model supplies defaults for fee and data. The network/RPC parser must have a strict, explicit input type and must not silently fill protocol-required fields.
2. **Account identifiers:** string addresses are convenient for display, but their exact character rules, normalization, and byte representation must not be left ambiguous in consensus data.
3. **Amount width:** current amount and fee fields are u64. The protocol must decide whether native asset quantities use u128 base units before the encoding is frozen.
4. **Transaction actions:** an arbitrary string map has no stable action semantics, typed validation, or safe extension model. It should not be treated as the long-term transaction instruction format.
5. **Resource bounds:** maximum transaction size, action count, payload size, string length, and collection counts must be explicit and enforced before allocation or execution.
6. **State commitment scalability:** hashing a serialization of the entire account map is deterministic but scales linearly with total state. The state commitment structure must be selected and specified before it is treated as the long-term L1 state root.
7. **Version fields:** encoding version, protocol version, chain ID, and signing-domain version have distinct purposes. The RFC must define each and prevent accidental substitution.
8. **Block time:** timestamp units and validation rules must be explicit; a timestamp is not a substitute for consensus ordering or finality.

## 3. Protocol invariants

The following principles are normative design requirements:

- Every consensus-critical object has one canonical byte representation.
- All integer endianness, widths, byte lengths, field order, and collection ordering are explicit.
- No floating-point values are allowed in consensus amounts, fees, balances, nonces, or resource accounting.
- No implicit defaults, truncation, wrapping, lossy conversion, or ambiguous parsing are allowed.
- Unknown fields, unknown critical action types, duplicate fields, malformed lengths, and trailing bytes are rejected.
- Decoders enforce size and count limits before expensive allocation or cryptographic work.
- Hashes and signatures use separate, versioned domain-separation labels.
- Chain ID and protocol version are bound into transaction authorization.
- Signature metadata is not silently mixed into the unsigned transaction identifier.
- A protocol change that alters bytes or validation semantics requires a new version and new golden vectors.
- Consensus validation must be deterministic and must not call remote services, AI models, wall clocks, or external networks.

## 4. Proposed protocol identity model

The following identifiers have separate roles:

| Identifier | Proposed width | Purpose |
| --- | ---: | --- |
| chain_id | u64 | Identifies one VOIN network and prevents cross-chain replay |
| protocol_version | u16 | Selects consensus/state-transition rules |
| encoding_version | u16 | Selects the canonical byte layout for an object |
| signing_domain_version | u16 or explicit domain label | Selects the exact authorization preimage rules |
| object_kind | u8 | Identifies transaction, block header, state commitment, and other protocol object types |

A network MUST NOT infer its chain ID or active protocol version from untrusted transaction metadata. The node's configured network and authenticated consensus state are authoritative.

**Decision:** retain u64 chain IDs and u16 protocol versions unless a documented interoperability or lifecycle requirement proves otherwise.

## 5. Proposed transaction model

The current string-map transaction is a prototype. The target transaction model should be typed and extensible through explicitly assigned action identifiers.

### 5.1 Proposed logical fields

| Field | Proposed representation | Purpose |
| --- | --- | --- |
| encoding version | u16 | Canonical envelope version |
| chain ID | u64 | Network binding |
| protocol version | u16 | Protocol-rule binding |
| sender account ID | fixed 32 bytes (proposed) | Unambiguous account identity |
| nonce / sequence | u64 | Replay and ordering control |
| fee amount | u128 (proposed) | Integer base-unit fee |
| action count | bounded u16 | Number of typed operations |
| actions | action type + bounded payload | Transfer, key operation, validator operation, and later governed operations |

Each action type must define its own exact payload schema, validation rules, maximum size, authorization requirements, and activation version. Unknown action types are rejected unless a future protocol version explicitly defines safe extension behavior.

### 5.2 Amount and account-ID decisions

**Recommended for review:**

- Use u128 integer base units for balances, transfer amounts, and fees, subject to checked arithmetic and explicit supply limits.
- Use a fixed 32-byte account identifier in canonical consensus encoding. Human-readable address strings should be display/transport forms with a separately specified, checksummed encoding.
- Define address derivation and key-to-account binding in the cryptographic/account RFC, not by ad hoc string parsing.
- Do not encode decimal display values or floating-point amounts in consensus transactions.

These are recommendations, not frozen decisions. The current u64/string implementation must not be silently reinterpreted as the proposed representation.

## 6. Proposed canonical binary encoding rules

The final RFC must specify exact bytes, not only logical fields. At minimum it must freeze:

1. object magic/domain prefix;
2. object kind;
3. encoding version;
4. exact field order;
5. integer widths and byte order;
6. fixed-width versus length-prefixed byte strings;
7. maximum lengths and collection counts;
8. action ordering and payload encoding;
9. unknown-field and trailing-byte behavior;
10. canonical decoding and re-encoding requirements.

**Current candidate:** the repository's custom binary encoder uses a VOIN prefix, object-kind byte, u16 version, big-endian integers, u16-length-prefixed UTF-8 strings, and ordered map entries. It is a candidate, not yet the final format.

The protocol may retain a custom fixed-layout binary encoding or adopt a deterministic standard encoding. Any choice must be justified by implementation simplicity, cross-language support, parser safety, upgrade behavior, and testability. If a deterministic CBOR profile is considered, RFC 8949 section 4.2 is a reference for preferred serialization, definite lengths, and deterministic map ordering; VOIN must still define its own permitted data model and protocol constraints.

## 7. Hashes, identifiers, and commitments

### 7.1 Hash suite

The current implementation uses SHA-256. The initial protocol may retain SHA-256 with explicit domain separation, while keeping algorithm identifiers/versioning available for future governed migration.

No hash algorithm is considered quantum-resistant merely because it is used in this protocol. Hash-suite policy and post-quantum security analysis remain part of the cryptographic foundation.

### 7.2 Transaction identifier

The transaction identifier should be derived from the canonical unsigned transaction body with a dedicated domain label and version. Signature envelope bytes are excluded so that transaction identity does not change merely because the authorization envelope is represented differently.

### 7.3 Block identifier

The block identifier should be derived from the exact canonical block-header bytes under a distinct domain label. The header must bind chain ID, protocol version, height, parent commitment, transaction commitment, state commitment, and proposer identity according to the final schema.

### 7.4 Transaction Merkle commitment

The current implementation uses domain-separated leaf and internal-node hashes, preserves transaction order, duplicates the final node on odd-width levels, and defines a dedicated empty-tree root. These rules must be captured in byte-level vectors and either retained exactly or replaced only through an explicit versioned decision.

### 7.5 State commitment

The current account-state root hashes a canonical serialization of the full account map. This is suitable as a simple prototype commitment but has linear recomputation cost.

Before freezing the long-term state root, compare:
- full-state snapshot hashing;
- Merkleized key-value state;
- sparse Merkle tree or another authenticated data structure.

The selected structure must define key derivation, leaf encoding, internal-node hashing, empty/default nodes, proof format, update semantics, and cross-implementation vectors. The state-root decision is a blocking item for a complete wire-format freeze.

## 8. Signature and authorization boundary

The transaction body and signature envelope are separate protocol objects.

The signing preimage must bind:
- a dedicated transaction-signing domain;
- chain ID;
- protocol version and signing-domain version;
- the exact canonical unsigned transaction bytes.

The signature algorithm and public-key encoding are closed, versioned identifiers selected by authenticated account policy, not by an untrusted transaction request. Unknown suites and policy downgrades fail closed.

The existing TRANSACTION_SIGNATURE_VERIFICATION_V1.md remains a prototype specification. Its account-policy persistence, address derivation, migration state, and independent cryptographic review are separate blockers. This RFC does not authorize production use of any signature implementation.

## 9. Backward compatibility and migration

- Existing canonical-v1 vectors are historical test fixtures for the current implementation candidate.
- Do not rewrite, relabel, or silently reinterpret existing transaction IDs, block hashes, or persisted records.
- If the final frozen format differs from the current candidate, assign a new encoding version and preserve the old decoder only where an explicit migration or historical-read requirement exists.
- Migration must be explicit, auditable, replay-protected, and tested.
- A protocol version change must define activation height/epoch, mixed-version behavior, rollback constraints, and the minimum supported version.

## 10. Required conformance vectors

Before freeze, commit language-neutral golden vectors covering:

- minimal and maximum valid transaction;
- each initial action type;
- boundary integer values and overflow rejection;
- empty and maximum-length payloads;
- invalid UTF-8 where text is permitted;
- malformed, truncated, reordered, duplicate, unknown, and trailing fields;
- canonical encode/decode round trips;
- transaction ID and signing preimage;
- block header bytes and block ID;
- empty, one-leaf, even-leaf, and odd-leaf Merkle trees;
- state root and inclusion/non-inclusion proofs for the selected state structure;
- wrong chain, wrong version, and replay-domain cases.

At least two independent implementations should reproduce the same vectors before the format is called interoperable.

## 11. Open decisions blocking freeze

The following decisions must be recorded before this RFC can be accepted:

| ID | Decision | Recommended direction | Status |
| --- | --- | --- | --- |
| D1 | Account identifier on wire | Fixed 32-byte account ID; display address separately encoded | Open |
| D2 | Amount and fee width | u128 integer base units with checked arithmetic | Open |
| D3 | Transaction instruction model | Typed action IDs and bounded payloads; retire free-form string map from canonical transaction | Open |
| D4 | Canonical encoding strategy | Retain fixed-layout binary or select a deterministic standard profile after comparison | Open |
| D5 | State commitment | Select and fully specify an authenticated key-value structure | Open |
| D6 | Resource limits | Publish maximum transaction, action, payload, block, and collection sizes | Open |
| D7 | Time and validity | Define timestamp semantics and transaction expiry/validity rules | Open |
| D8 | Version activation | Define compatibility and activation rules for protocol/encoding upgrades | Open |
| D9 | Hash and domain registry | Freeze identifiers, exact domain labels, and versioning rules | Open |

## 12. Acceptance criteria for Order 1

Order 1 is complete only when:

1. All D1–D9 decisions are resolved and reviewed.
2. Exact byte layouts and invalid-input behavior are normative.
3. Transaction, block, Merkle, and state commitment algorithms are fully specified.
4. Signature preimage and protocol-domain boundaries are consistent with the cryptographic RFC.
5. Golden vectors are committed and pass in Rust.
6. At least one independent implementation or conformance harness verifies the same vectors.
7. Compatibility and migration rules are documented.
8. README and Blueprint accurately identify the frozen version and remaining limitations.
9. Relevant formatting, lint, tests, and GitHub Actions checks pass.

Until then, this RFC remains Draft and the current canonical encoder remains a development candidate. No production network, public validator, or value-bearing deployment is authorized by this document.

## 13. References

- IETF RFC 8949, Concise Binary Object Representation (CBOR), especially Section 4.2 on deterministic encoding: https://www.rfc-editor.org/rfc/rfc8949.html
- VOIN current candidate encoding: docs/CANONICAL_BINARY_PROTOCOL_V1.md
- VOIN current signature prototype: docs/TRANSACTION_SIGNATURE_VERIFICATION_V1.md
- VOIN current shared vectors: tests/vectors/canonical_v1.json

---

**End of VOIN Protocol RFC 0001 — Draft 0.1.**
