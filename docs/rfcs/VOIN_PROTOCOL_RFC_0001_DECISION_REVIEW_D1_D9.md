# RFC 0001 Decision Review Pack — D1 to D9

**Status:** Proposal for technical review; no decision is frozen by this document.  
**Date:** 2026-12-26  
**Parent:** `docs/rfcs/VOIN_PROTOCOL_RFC_0001.md`  
**Purpose:** Convert the nine open RFC decisions into reviewable recommendations, trade-offs, implementation impacts, and acceptance tests.

> This pack is a proposal, not an accepted protocol amendment. Do not change consensus-critical code to assume these recommendations are final until the RFC decision record is approved and the corresponding vectors/specification are updated.

## Decision summary

| ID | Proposed direction | Main reason | Freeze blocker |
|---|---|---|---|
| D1 | Fixed 32-byte account ID on consensus wire; separate checksummed display address | Unambiguous identity and stable binary representation | Address derivation and key/account binding spec |
| D2 | u128 integer base units for balances, transfers, fees and supply accounting | Larger safe numeric range with checked arithmetic | Supply bounds, fee denomination and overflow vectors |
| D3 | Typed action IDs with bounded versioned payloads | Explicit semantics and safe extension | Initial action schemas and authorization matrix |
| D4 | Compare custom fixed-layout binary with deterministic CBOR profile; select one before freeze | Interoperability vs compact fixed schema trade-off | Benchmarks, parser review, language-neutral vectors |
| D5 | Authenticated key-value state commitment; evaluate sparse Merkle tree as leading candidate | Proofs and scalable partial updates | Exact tree construction, proof format and vectors |
| D6 | Explicit numeric caps for every object and operation, set from measured resource budgets | Prevent parser, memory, CPU and storage abuse | Numeric limit table and boundary tests |
| D7 | Block-height validity window for transactions; timestamp only for bounded block-time validation | Deterministic ordering independent of local clocks | TTL policy, max future height and expiry errors |
| D8 | Explicit protocol/encoding activation height or epoch, with compatibility window and no downgrade | Predictable upgrades and replay protection | State machine, handshake and rollback rules |
| D9 | Immutable versioned hash/domain registry; retain SHA-256 for v1 candidate pending review | Avoid ambiguous preimages and silent algorithm changes | Exact labels, byte strings, vectors and crypto review |

## D1 — Account identifier

**Proposal**
- Consensus account identifier is exactly 32 bytes.
- Human-readable addresses are a transport/display encoding over the account ID, with network prefix and checksum.
- Public keys are not themselves assumed to be account IDs; account derivation is specified separately.
- Key records bind account ID, key ID, suite, purpose, activation and revocation state.

**Trade-offs**
- Fixed-width IDs simplify consensus encoding and storage keys.
- Address derivation becomes a cryptographic protocol decision and must not be improvised in wallet code.
- Existing string-address state requires explicit migration; no silent reinterpretation.

**Required vectors/tests**
- Account derivation from each supported key suite.
- Display address encode/decode and checksum failures.
- Wrong-network prefix, malformed length, unknown suite and key/account mismatch.

## D2 — Amount and fee width

**Proposal**
- Use u128 integer base units for native balances, amounts, fees and supply counters, with checked arithmetic.
- Display decimals are metadata and never enter consensus arithmetic.
- Every asset defines precision, maximum supply, mint authority and overflow behavior.
- No floating-point values in protocol state or fee calculation.

**Trade-offs**
- Wider values affect storage, encodings, APIs, indexers, wallet builders and cross-language implementations.
- Use checked arithmetic even with u128; no saturation or wrapping in state transitions.
- Existing u64 fixtures and data require a versioned migration.

**Required vectors/tests**
- Zero, one, max supply, max transfer, max fee and checked overflow.
- Insufficient balance, fee > balance, self-transfer and total-supply invariants.
- Decimal conversion round trips without floating-point loss.

## D3 — Typed transaction actions

**Proposal**
- Replace the free-form string map as the long-term canonical instruction model with a bounded list of typed action identifiers.
- Each action has a fixed/versioned schema, exact payload encoding, authorization rules, resource budget and activation version.
- Initial action candidates: native transfer, account/key operation, validator operation, and protocol-governed system operation.
- Unknown critical action IDs fail closed.

**Trade-offs**
- Typed actions increase specification work but reduce ambiguity and make authorization auditable.
- Multiple actions in one transaction require atomic execution semantics and deterministic ordering.
- Extensions require assigned IDs and explicit activation.

**Required vectors/tests**
- One vector per action and version.
- Unknown action, duplicate/invalid field, wrong signer purpose, oversized payload and invalid action ordering.
- Atomic rollback when a later action fails.

## D4 — Canonical encoding strategy

**Proposal**
Run a bounded comparison between:
1. VOIN custom fixed-layout binary schema; and
2. a strictly constrained deterministic CBOR profile based on RFC 8949.

The decision must score:
- parser simplicity and ambiguity resistance;
- cross-language implementation support;
- canonical encode/decode behavior;
- size and CPU cost on representative transactions/blocks;
- schema evolution and unknown-field rejection;
- fuzzing and independent implementation quality.

**Provisional engineering preference:** retain the existing custom fixed-layout binary only if the comparison confirms simpler strict parsing and two independent implementations can reproduce every vector. Otherwise adopt a constrained deterministic CBOR profile. This is not a freeze decision.

**Required vectors/tests**
- Byte-for-byte encode/decode/re-encode equality.
- Duplicate, reordered, unknown, missing, extra and trailing data rejection.
- Cross-language differential vectors and parser fuzz corpus.

## D5 — State commitment

**Proposal**
Use an authenticated key-value commitment, with a sparse Merkle tree as the leading candidate for account state. Compare it against alternatives before acceptance.

The specification must define:
- key derivation and domain labels;
- account leaf serialization;
- internal-node hashing;
- empty/default node values;
- inclusion and non-inclusion proofs;
- update/delete semantics;
- proof version and size limits;
- root migration and historical state compatibility.

**Trade-offs**
- Sparse Merkle structures enable proofs and partial updates but require careful default-node and proof design.
- A full-state hash is simple but requires linear recomputation and does not provide efficient inclusion proofs.
- A tree migration changes state roots and must be activated by protocol version/height.

**Required vectors/tests**
- Empty state, one account, multiple accounts and boundary keys.
- Inclusion and non-inclusion proof verification.
- Single-key update, deletion, multiple update ordering and malformed proof rejection.
- Differential root and proof vectors across implementations.

## D6 — Resource limits

**Proposal**
Publish a numeric resource table before protocol freeze. It must include at least:
- maximum encoded transaction bytes;
- maximum action count and per-action payload;
- maximum signature envelope and public-key bytes by suite;
- maximum block bytes and transaction count;
- maximum account/key/validator/proof entries per operation;
- maximum RPC request/response and P2P message bytes;
- maximum proof verification cost and execution/storage budget;
- maximum event/log and metadata sizes.

Limits must be selected from measured benchmarks on a documented reference environment, then set with safety headroom. Runtime configuration may lower operational limits but must not silently raise consensus-critical maxima.

**Required vectors/tests**
- At-limit accepted and one-byte/one-entry-over rejected.
- Allocation-before-validation tests.
- CPU/memory stress, oversized nesting, proof bombs and message-flood simulations.

## D7 — Time and transaction validity

**Proposal**
- Block timestamp is metadata constrained by deterministic parent/consensus rules; it is not a source of local wall-clock truth.
- Transaction expiry should use a block-height validity field such as `valid_until_height`, with an explicit maximum validity window.
- Node admission may use local time for operational rate limits, but consensus validity must depend only on committed chain state and protocol rules.

**Trade-offs**
- Height-based expiry is deterministic and avoids validator clock disagreement.
- Transactions may remain valid longer if block production pauses; the protocol must define maximum height window and client handling.
- Timestamp checks need bounded drift rules that do not create divergent state transitions.

**Required vectors/tests**
- Current height, last valid height, expired height and too-far-future validity.
- Block timestamp boundary and non-monotonic timestamp rejection.
- Same transaction validation result across nodes with different local clocks.

## D8 — Version activation and compatibility

**Proposal**
- Separate encoding version, protocol version, signing-domain version and network chain ID.
- Protocol changes activate at an explicitly committed height or epoch.
- Nodes advertise supported versions, but authenticated chain state determines the active consensus rules.
- Define a bounded upgrade compatibility window, minimum supported version and deterministic rejection after activation.
- No fallback to a weaker signature suite or older parser because a peer requests it.

**Trade-offs**
- Height activation is deterministic but requires governance and validator coordination.
- Epoch activation may simplify validator-set changes but needs an exact epoch definition.
- Rollback after activation is a protocol change, not an informal configuration toggle.

**Required vectors/tests**
- Before/at/after activation behavior.
- Mixed-version peer handshake and unsupported-version rejection.
- Downgrade, replay across versions, rollback attempt and stale node tests.

## D9 — Hash and domain registry

**Proposal**
- Maintain an immutable registry of object kinds, hash suite IDs, and exact domain-separation byte strings.
- Retain SHA-256 as the candidate v1 hash suite unless review identifies a concrete reason not to.
- Define exact bytes, including null terminators or length framing; never rely on visually similar string labels.
- Distinguish transaction ID, signing preimage, block ID, transaction Merkle leaf/node, state leaf/node, proof transcript and migration challenge.
- A future hash change requires new suite/version IDs, vectors and explicit activation.
- Do not describe SHA-256 or ECDSA as post-quantum secure. Analyze hash security separately from signature migration.

**Required vectors/tests**
- Exact preimage bytes and digest for every domain.
- Cross-domain substitution and wrong-version rejection.
- Collision/ambiguity-focused encoding tests and known-answer vectors.

## Cross-decision dependencies

- D1 and D2 affect account, transaction, execution, wallet, RPC and indexer schemas.
- D3 and D6 affect transaction encoding, execution, fees, runtime and RPC admission.
- D4 and D9 determine all canonical bytes and hashes.
- D5 determines block state roots, storage replay, state proofs and indexer checkpoints.
- D7 and D8 affect transaction admission, consensus, mempool, node upgrades and wallet UX.
- No canonical v1 freeze is possible while any decision affecting bytes or validation semantics remains unresolved.

## Required approval and implementation sequence

1. Review trade-offs and choose each decision explicitly.
2. Update RFC 0001 with accepted normative language.
3. Generate exact byte layouts and numeric bounds.
4. Commit new language-neutral golden vectors.
5. Implement strict Rust codecs and independent conformance harness.
6. Run differential, property and fuzz tests.
7. Obtain protocol/security review.
8. Only then mark RFC 0001 Accepted / Frozen.

**Status rule:** Until these steps are complete, all D1–D9 remain OPEN and current v1 encoders remain development candidates.
