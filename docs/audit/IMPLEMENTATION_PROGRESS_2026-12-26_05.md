# VOIN Implementation Progress — 2026-12-26 (05)

**Branch:** `main`  
**Safety-store implementation commit:** `ec039877adcd37a54939c26cc61228c41a62d5f1`  
**Scope:** persistent validator safety state and persist-before-sign voting boundary.

## 1. Delivered

Added `crates/voin-node/src/consensus_safety.rs`, exported from `voin-node`. The node crate now depends on `voin-consensus` for the canonical vote phase/type definitions.

The store persists a versioned, checksummed safety payload containing:
- chain ID, validator ID and validator-set hash;
- current height, round and monotonic sequence;
- prevote and precommit signing intents for the active round;
- locked block hash, lock round and certificate digest;
- last committed block hash and commit-certificate digest;
- last verified round-change certificate digest.

Storage uses an exclusive sidecar process lock, unique temporary sibling file, file sync, atomic rename, and parent-directory sync. A persistence error poisons the open handle; it must be reopened before further use.

## 2. Anti-equivocation signing boundary

`sign_vote_with_persistence` persists the exact vote intent before invoking the caller-supplied signer. A crash or signer failure therefore cannot cause a different block hash to be signed for the same height/round/phase. Retrying the exact same intent is permitted; conflicting intent is rejected.

The store also:
- rejects non-nil precommit unless a matching lock is persisted;
- retains the lock across round changes and permits replacing a conflicting lock only through the explicit higher-round verified-certificate API;
- requires a caller-verified round-change certificate before advancing the round;
- requires a caller-verified commit certificate before advancing height or changing validator-set hash;
- rejects opening a stored record with a different chain, validator, or active validator-set hash.

Certificate verification itself remains the responsibility of the future consensus engine. The store records evidence digests; it does not independently validate certificate signatures or quorum proofs.

## 3. Tests added

Seven tests cover:
1. durable vote intent and conflicting vote rejection after restart;
2. precommit requiring a matching lock;
3. lock retention across certified round change and restart;
4. validator-set change only after a height transition;
5. persist-before-sign behavior and exact retry after signer failure;
6. checksum corruption detection;
7. exclusive process-handle locking.

## 4. CI evidence

For implementation commit `ec039877adcd37a54939c26cc61228c41a62d5f1`:
- **VOIN Rust L1:** passed; formatting, workspace Clippy with warnings denied, and workspace tests passed.
- **VOIN Solidity CI:** passed.
- **VOIN Automated Tests:** passed; Python tests, Worker checks, and gateway container build all completed successfully.
- **Canonical Protocol Conformance:** not triggered by this consensus-storage change.

An earlier intermediate revision failed Clippy because of one unused test import and a missing mutable test binding. Both were corrected before the successful Rust L1 run.

## 5. Explicit limitations

This is a durable anti-equivocation storage primitive, not a complete BFT engine. It is not yet wired into a production validator process, proposer/round-change message flow, quorum-certificate verifier, or authenticated P2P network.

Outstanding consensus work:
- formal protocol specification for proposer selection, proposal validity, prevote/precommit rules, locks, unlock proofs, round-change certificates and commit certificates;
- cryptographic verification of votes and certificates, bound to chain/height/round/phase/validator-set hash;
- full Tendermint-style valid-round/proposal unlock rules and verification of higher-round prevote certificates before calling the relock API;
- validator-set transition verification and persistent anti-equivocation state integration;
- adversarial multi-process, network-partition, crash-at-every-write-boundary, restart and safety/liveness tests;
- independent consensus safety review.

The certificate-digest parameters are caller assertions, not cryptographic verification. Do not connect this API to an untrusted network or allow it to sign validator votes until the BFT engine verifies the corresponding certificates and canonical signing bytes.

## 6. Readiness

The feature is **IN PROGRESS / development-only**. Passing unit/workspace CI does not establish BFT safety, liveness, validator readiness, production security, or mainnet readiness.
