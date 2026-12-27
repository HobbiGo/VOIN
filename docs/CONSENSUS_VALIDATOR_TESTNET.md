# VOIN consensus, validator storage, and local testnet milestone

## Scope and current status

This document describes development components, not a production consensus or
validator release. The repository currently contains a weighted-voting state-machine
prototype, two distinct storage components, and local integration tests. These
components must not be conflated.

## Consensus prototype included

- Unique validator IDs and positive voting power.
- One vote per validator, per phase, height, and round.
- Rejection of wrong-chain, wrong-round, unknown-validator, duplicate, and
  verifier-rejected votes.
- Weighted quorum of at least two thirds of total voting power.
- Commit decision after a matching precommit quorum.

## Storage components — distinct responsibilities

### Full-block storage: `voin-node::block_store::BlockStore`

- Stores complete Rust `Block` records, not only block references.
- Uses a versioned checksum envelope for new records.
- Obtains an exclusive process lock when opening the log.
- Replays and validates sequential heights, parent links, chain/protocol identity,
  transaction roots, and monotonic timestamps.
- Syncs appended records before updating the in-memory block list.
- Reads legacy plain-Block JSONL records for development-data compatibility.
- Truncates only an unterminated final tail as interrupted append recovery;
  malformed newline-terminated records and checksum mismatches fail closed.

### Reference journal: `voin-node::LedgerJournal`

- Stores committed block references (`height`, `block_hash`, `parent_hash`).
- Validates sequential height and parent linkage.
- Does not store complete block bodies or account state.
- Is an older compatibility/development component, not the authoritative
  full-block ledger store.

### Ledger/state replay: `voin-node::ledger::NodeLedger`

- Reconstructs the initial account state from genesis.
- Replays stored full blocks and checks each block's resulting state root.
- Provides an unsigned development append path and a separate authenticated
  append path that verifies signed transactions against caller-supplied policies.
- The caller-supplied policy map is not yet committed to consensus state; neither
  append path makes this a production validator.

## Critical limitations

The weighted-voting prototype is not a complete BFT implementation. It does not
yet provide the full leader/proposal lifecycle, timeouts, round changes, lock/unlock
rules, validator-set transitions, production vote authentication, network transport,
or a complete safety/liveness proof. A feature-gated four-process persistence harness now launches four independent child
OS processes with separate data directories and validator identities. Each child
independently verifies a parent-supplied development QC, persists/reopens its own
block/evidence/safety/checkpoint stores, and emits a commit proof. This is a genuine
process-level persistence test, but it is NOT a live distributed consensus test:
the children do not exchange BFT messages, the QC is supplied by the parent, and
the verifier uses deterministic test-only signature fixtures.

The full-block store is still development storage. It lacks snapshots, compaction,
bounded replay, a production authenticated state database, complete disk-failure
handling, and comprehensive crash/fault-injection qualification. A checksum detects
record corruption but is not a consensus proof.

The state machine and signature-verification components are also development
milestones. Account signature policies and one-time wallet-migration state are not
yet persisted as consensus state. No production signing keys, validator networking,
or production finality are established by these tests.

## Local checks

From the repository root run:

    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

A successful CI run confirms only the checks actually executed by that workflow.
It does not replace distributed-network testing, security review, or a production
release decision.

## Post-quantum security track

Keep signature verification behind a versioned protocol interface. ML-DSA-65
verification is present as a prototype using a selected Rust implementation that
has not been independently audited. Define and review canonical signed-message
bytes, account-key policy state, ML-DSA interoperability vectors, wallet migration,
validator identity binding, replay protection, and downgrade resistance before
testnet keys or signatures are treated as durable production identities.

## Next stage

Resolve and freeze the protocol RFC; implement strict network parsing, authenticated
state commitments, consensus-bound signature policies and migration replay state;
complete BFT safety/liveness rules; then add authenticated P2P transport, durable
vote locks, snapshots, multi-node testnet, and independent review.
