# Rust Migration — Execution Plan

## Objective

Move VOIN's independent Layer 1 implementation to Rust. The Python single-process
chain is legacy compatibility code and must not remain authoritative for balances,
blocks, validator membership, or finality after migration.

## Current migration slice

- Add `voin-node::block_store::BlockStore` for complete Rust `Block` records.
- Replay and validate sequential heights, parent hashes, chain ID, protocol version,
  transaction roots, and monotonic timestamps on startup.
- Sync appended records before updating in-memory state.
- Fail startup on malformed or invalid persisted records.
- Keep the older commit-reference journal temporarily for compatibility with existing
  development tests; it is not the new full-block ledger.

## Required next slices

1. **Canonical protocol encoding:** replace JSON-based consensus hashes with a
   versioned canonical binary encoding and publish cross-language test vectors.
2. **State transition engine:** implement account balances, nonces, fee rules,
   supply constraints, deterministic execution, and state-root calculation in Rust.
3. **Cryptographic verification:** implement audited ECDSA compatibility and ML-DSA
   verification behind explicit versioned verifier interfaces. Add hybrid signature
   test vectors, key binding, rotation, recovery, and downgrade protection.
4. **Consensus:** complete proposal/prevote/precommit rounds, timeouts, round changes,
   lock/unlock rules, validator-set transitions, equivocation evidence, and safety tests.
5. **Networking and RPC:** add authenticated peer transport, transaction pool,
   block sync, rate limits, and versioned HTTP/WebSocket APIs.
6. **Wallet and client migration:** add Rust-compatible transaction encoding and
   signing support; prove old-wallet ownership before mapping to new ML-DSA identities.
7. **Data migration:** create a read-only Python ledger exporter, verify every block,
   transaction, account balance and nonce against Rust replay, and produce a signed
   migration manifest. Never silently import unverified legacy state.
8. **Cutover:** run shadow validation and multi-node testnet; cut over only after
   reconciliation, restart/fault tests, audit, and an explicit release approval.

## Deployment boundaries

- Do not run validators on Vercel or use serverless filesystems for ledger state.
- Keep the Python HTTP gateway available only as a compatibility layer until the Rust
  RPC and web clients pass integration tests.
- Keep Solidity token/presale contracts as a separate subsystem until their
  dependencies and wallet integration are explicitly migrated.
- Keep presale operations fail-closed throughout this migration.

## Known limitations of the first slice

The append-only JSONL store is an engineering milestone, not production storage.
It still needs checksummed framing, partial-write recovery, file locking, snapshots,
compaction, disk-full handling, property/fuzz tests, and crash/fault injection.
The current core still uses JSON serialization for hashes and has no full execution
state root. Do not launch a public validator or claim production finality.


## State execution milestone

The Rust core now includes an initial deterministic account state machine:
- genesis allocations with duplicate-account and supply-cap checks;
- checked balance arithmetic and sequential per-account nonces;
- configurable fixed transaction fee, burned from total supply in this initial policy;
- atomic block application (any invalid transaction rejects all state changes);
- deterministic state root over sorted account addresses and fixed-width numeric fields;
- optional expected-root comparison before committing the in-memory transition.

The current transaction format uses u64 amounts and JSON-derived transaction IDs.
Before public testnet, define asset decimals/units, fee distribution, canonical
binary transaction encoding, authenticated transaction signatures, and protocol
version migration. State snapshots and durable state persistence are still pending.
