# Rust Migration — Execution Plan

## Objective

Move VOIN's independent Layer 1 implementation to Rust. The Python single-process
chain is legacy compatibility code and must not remain authoritative for balances,
blocks, validator membership, or finality after migration.

## Current implementation baseline (main)

- `voin-node::block_store::BlockStore` persists complete Rust `Block` records in
  an append-only JSONL log using a versioned checksum envelope.
- `BlockStore` obtains an exclusive process lock, validates sequential block
  structure and parent links during replay, syncs appended records, and fails closed
  on malformed committed records or checksum mismatch.
- For backward compatibility, legacy plain-Block JSONL records remain readable.
  An unterminated final record is treated as an interrupted append and truncated;
  this recovery behavior is deliberately limited to the final incomplete tail.
- `voin-node::ledger::NodeLedger` reconstructs account state by replaying stored
  blocks from genesis and checking each resulting state root.
- `LedgerJournal` in `voin-node/src/lib.rs` remains a separate, older journal of
  committed block references. It is not the full-block store and must not be
  confused with `BlockStore`.
- The Rust core has an initial deterministic account state machine with checked
  arithmetic, sequential nonces, configured transaction fees, atomic block
  application, and deterministic state-root calculation.
- Canonical binary transaction/block encoding and shared Rust/Python vectors exist,
  but Protocol RFC 0001 remains under review and its candidate vectors are not frozen.
- ECDSA secp256k1 and ML-DSA-65 transaction-verification prototypes and a dual-proof
  wallet migration challenge verifier exist. Account signature policy is still
  supplied by the caller rather than persisted in authenticated consensus state;
  one-time migration replay state and final account/address binding are incomplete.

These are development milestones, not production readiness claims.

## Storage limitations and remaining work

The current `BlockStore` is not a production validator database. It has no
state snapshots, compaction, bounded replay, authenticated state database,
multi-file crash-atomic commit protocol, disk-capacity policy, or complete
crash/fault-injection qualification. The block checksum is an integrity check for
stored record bytes, not a consensus proof or protection against a malicious
operator rewriting the entire log.

The separate `LedgerJournal` remains a reference-only compatibility component.
New ledger work must use and extend the full-block storage path, not treat the
reference journal as authoritative block storage.

## Required next slices

1. **Protocol RFC:** resolve D1–D9, specify exact wire layouts, bounds, validation,
   activation/version rules, and freeze cross-language golden vectors only after
   review and explicit approval.
2. **Strict network input:** remove permissive serde defaults from consensus-facing
   transaction parsing or introduce a separate strict wire parser; reject missing,
   unknown, ambiguous, and oversized fields.
3. **State commitment:** specify and implement an authenticated account-state
   commitment and proof format; the current deterministic state root is not yet a
   production authenticated key-value structure.
4. **Cryptographic policy state:** persist authorized keys, algorithm policy,
   activation/revocation, and migration replay protection in deterministic consensus
   state. Keep caller-supplied policy maps development-only.
5. **Deterministic execution:** freeze asset units/decimals, fee economics, supply
   rules, action semantics, resource bounds, and execution versioning.
6. **Durable state:** design snapshots, compaction, bounded replay, atomic recovery,
   disk-full behavior, and adversarial crash/fault tests.
7. **Consensus:** complete leader/proposal rules, prevote/precommit rounds,
   timeouts, round changes, lock/unlock rules, validator-set transitions,
   equivocation evidence, and safety/liveness tests.
8. **Networking and RPC:** add authenticated peer transport, transaction pool,
   block sync, rate limits, and versioned interfaces.
9. **Migration and release:** implement verified legacy-ledger export, shadow
   validation, multi-node private testnet, independent protocol/cryptographic review,
   and explicit release approval.

## Deployment boundaries

- Do not run validators on Vercel or use serverless filesystems for ledger state.
- Keep the Python HTTP gateway available only as a compatibility layer until Rust
  RPC and web clients pass integration tests.
- Keep Solidity token/presale contracts as a separate subsystem until their
  dependencies and wallet integration are explicitly migrated.
- Keep presale operations fail-closed throughout this migration.

## Release rule

Do not launch a public validator, claim production finality, or represent the Rust
L1 as mainnet-ready until the protocol, cryptographic policy, state commitment,
durable storage, consensus, networking, and independent review gates have passed.
