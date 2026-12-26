# VOIN Implementation Progress — 2026-12-26 (06)

**Branch:** `main`  
**Current code commit:** `434b5ba74b57d5f3135c7517f943dd4b398fae92`  
**Scope:** set-bound BFT votes, weighted vote accumulation, external quorum-certificate verification, and consensus protocol draft.

## 1. Typed BFT vote envelope

Added `BftVote` in `crates/voin-consensus`. It binds:
- chain ID;
- height and round;
- vote phase;
- validator-set hash;
- validator identity;
- block identifier (empty string represents the prototype nil vote);
- signature bytes.

The persistent safety store's `sign_vote_with_persistence` now passes this set-bound vote to the signer, after durable intent persistence. Canonical signing bytes are not frozen; they remain dependent on RFC 0001 decisions.

## 2. Weighted vote accumulation

Added `BftVoteAccumulator`:
- accepts only the configured chain, height, round, phase and validator-set hash;
- rejects unknown validators, invalid signatures and duplicate/equivocating votes;
- accumulates voting power independently per block identifier;
- emits a quorum certificate only when one block reaches the configured two-thirds threshold.

Added `QuorumCertificate` and `verify_quorum_certificate` with an explicit `QuorumContext`. External certificates are rechecked for context binding, consistent vote fields, duplicate validators, validator membership, signatures and sufficient voting power.

These are vote/QC building blocks, not the full proposal and round-change state machine.

## 3. Consensus RFC draft

Created `docs/rfcs/VOIN_CONSENSUS_RFC_0002_DRAFT.md`. It proposes weighted round-based BFT with:
- partially synchronous liveness assumptions and less-than-one-third Byzantine voting power;
- proposer/proposal, prevote, precommit, lock, valid-round proof, round-change and commit-certificate flows;
- persistent validator safety state;
- validator-set activation at committed height boundaries;
- adversarial, restart, partition and fault-injection test requirements.

The draft is not frozen. Proposer selection, exact valid-round/unlock rules, timeout progression, canonical certificate encoding, and proof obligations remain open. RFC 0001 D1–D9 remain open as well.

## 4. Tests

Added tests for:
- BFT vote quorum and validator-set binding;
- rejection of wrong-set and duplicate/equivocating votes;
- split votes counted independently by block;
- external QC re-verification;
- duplicate-certificate vote rejection;
- insufficient-power certificate rejection.

## 5. CI status

The first QC verifier attempt failed Clippy because its context parameters exceeded the lint's argument limit. The API was refactored to use `QuorumContext`.

The next run passed Clippy but exposed an incorrect test expectation: two of four equal-power validators do not form a quorum. The test was corrected to require three votes for the winning block.

For the current code commit `434b5ba`:
- **VOIN Rust L1:** passed; formatting, workspace Clippy with warnings denied, and workspace tests all passed.
- **VOIN Solidity CI:** passed.
- **VOIN Automated Tests:** Python tests and Worker checks passed; the gateway container build was still running when this report was updated.
- **Canonical Protocol Conformance:** not triggered by this consensus change.

The earlier persistent-safety implementation commit `ec03987` and lock-update implementation commit `6099eb5` also passed Rust L1, Solidity CI, and VOIN Automated Tests.

## 6. Remaining consensus work

- Complete deterministic proposer selection.
- Implement proposal validation and a full height/round/step state machine.
- Implement verified round-change certificates and correct valid-round unlock/relock rules.
- Connect quorum-certificate verification to every state transition and to the persistent safety store.
- Define canonical vote/certificate signing bytes after RFC 0001 decisions are approved.
- Add authenticated validator P2P, gossip, synchronization, timeouts and DoS protections.
- Add adversarial multi-process, partition, crash-at-every-write-boundary and liveness tests.
- Obtain independent consensus safety review and document proof assumptions.

**Readiness:** development-only. No complete BFT claim, validator readiness, or mainnet readiness is established by these prototypes or by unit tests.
