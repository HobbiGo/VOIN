# VOIN Implementation Progress — 2026-12-26 (03)

**Branch:** `main`  
**Scope:** strict Rust L1 transaction admission boundary and explicit legacy storage decoding  
**Status:** implementation committed; Rust L1 and Solidity CI passed; VOIN Automated Tests was still running at the time of this record.

## 1. CI verification

For commit `f69e6ad1fd0a5f054856a0138cb34f2cf054ccad`:

- **VOIN Rust L1:** completed successfully. Changed Rust modules were formatted; workspace Clippy with warnings denied passed; workspace tests passed.
- **VOIN Solidity CI:** completed successfully. Contract compilation and contract tests passed.
- **VOIN Automated Tests:** running at the time this document was written; no success claim is made here.
- **Canonical Protocol Conformance:** passed on corrected parser commit `468249b9acc602916117c64cfca3baf799b00815`. An earlier intermediate commit `8228da4` failed because its DTO referenced a type in the wrong scope; that compile error was corrected in `468249b`.

## 2. Strict signed transaction input

Added `parse_network_signed_transaction_json` in `crates/voin-core/src/signature.rs`.

The untrusted JSON envelope now has:
- strict object shapes with unknown fields rejected;
- a required complete transaction object;
- one or two signature entries only;
- explicit version and algorithm identifiers;
- hex-decoded public keys and signatures;
- a 64 KiB maximum JSON body;
- protocol key/signature byte-size limits.

The decoded payload becomes the existing `SignedTransaction` model. Cryptographic verification still uses the canonical binary signing message; JSON is only the transport representation.

## 3. Rust L1 RPC admission boundary

Added `crates/voin-node/src/rpc.rs` and exported it from the node crate.

`decode_and_verify_transaction_submission`:
1. strictly decodes the signed request;
2. looks up the sender's account signature policy supplied by the caller;
3. verifies chain ID, nonce/basic transaction rules and authorized signature set;
4. returns a verified transaction plus canonical transaction ID.

This is a transport-neutral admission boundary, not a deployed HTTP/gRPC server or a complete mempool. The policy map is still caller-supplied; it must become consensus-bound persistent state before public-network use. No transaction is committed or finalized by this function.

## 4. Legacy storage compatibility

Refactored `crates/voin-node/src/block_store.rs` into two explicit paths:
- `decode_legacy_block` for historical plain-Block JSONL records;
- `decode_checksummed_record` for the current versioned checksum envelope.

This keeps backward compatibility for stored records separate from strict untrusted network/RPC parsing. Existing `Transaction` serde defaults are intentionally retained for legacy storage compatibility and must not be used as the network admission parser.

## 5. Commits

- `8228da4` — initial signed transaction JSON decoder (intermediate compile issue subsequently fixed).
- `468249b` — correct DTO scope; canonical conformance and Rust L1 passed.
- `73a3b33` — add transport-neutral Rust L1 RPC admission boundary.
- `569a79a` — export RPC module.
- `f69e6ad` — separate legacy and checksummed block storage decoders.
- `773fdc7` — update implementation status register.

## 6. Remaining gates

- Add an actual long-running Rust node process and HTTP/gRPC transport that calls the admission boundary.
- Replace caller-supplied policy maps with consensus-persisted account key policy and migration state.
- Add bounded mempool admission, duplicate/replay handling, fee/resource limits and rate limiting.
- Implement authenticated P2P, full BFT rounds/locks/timeouts/round changes and persistent anti-equivocation safety state.
- Implement snapshot format, atomic checkpointing, compaction and bounded replay with crash/fault-injection tests.
- Keep the Python gateway clearly separated until an explicit integration adapter and migration plan are approved.
- Complete independent protocol, cryptographic, consensus and storage reviews before any production activation.

## 7. Readiness statement

These changes improve the Rust L1 transaction boundary and preserve legacy storage compatibility. They do **not** make VOIN mainnet-ready, do not connect the Python gateway to the Rust L1, and do not complete BFT consensus, durable validator storage, wallet integration, AI Network or Proof Framework.
