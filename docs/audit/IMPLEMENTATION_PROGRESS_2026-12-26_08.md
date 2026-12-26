# VOIN Implementation Progress — 2026-12-26 (08)

## Scope
Continue Rust L1 consensus from the weighted proposer and proposal-verification primitives into an explicit round-state engine.

## Implemented
- Added `RoundChange` and `RoundChangeCertificate` envelopes plus a verifier interface that must authenticate all signed fields and the attached highest-prevote-QC commitment.
- Added round-change certificate verification: chain/height/target-round/set binding, unique validator membership, signature checks, weighted quorum, and re-verification of every attached prevote QC.
- Rejects conflicting valid-round QCs at the same round when they name different blocks.
- Added `BftRoundEngine` with explicit Propose, Prevote, Precommit, AwaitingRoundChange and Committed steps.
- Added proposal-aware prevote decision: a locked block is retained unless a conflicting proposal carries a verified prevote QC at a strictly higher round than the lock; missing proposal prevotes the lock or nil.
- Added prevote-QC processing, lock and valid-round tracking, precommit action, verified precommit-QC commit, and nil-precommit transition to round-change request.
- A verified precommit QC commits even when this node did not locally record the matching lock; if it conflicts with a local lock, the engine returns a safety-conflict error rather than silently accepting it.
- Local timeout only requests a later round; it does not advance engine state. Round advancement requires a verified round-change quorum certificate.
- Added regression tests for lock retention, higher valid-round unlock, precommit finality, conflicting local lock, nil precommit, timeout behavior, insufficient/forged round-change quorum, conflicting highest QCs, and lock non-regression.

## Important limits
- This is a development engine and does not yet form a complete production BFT implementation.
- The verifier traits are trust boundaries; production implementations must cryptographically authenticate every consensus-critical field.
- Round-engine transitions are not yet atomically orchestrated with `PersistentSafetyStore` for persist-before-sign, lock, round change and commit.
- Canonical proposal/vote/certificate signing bytes remain dependent on open RFC 0001 decisions. The round-change verifier must bind the full attached QC commitment.
- No authenticated P2P validator network, deterministic timeout scheduler, production proposer networking, state execution/commit pipeline, model-based adversarial harness or independent safety proof/review is claimed.

## CI evidence
- Intermediate engine commit `c167b1f38e8cae2cdf9a501a89884975e52225bb`: VOIN Rust L1 and Solidity CI passed. VOIN Automated Tests was still running when checked.
- Subsequent correctness refinements were made for precommit finality, strict higher-round unlock, and preventing direct bypass of proposal-aware prevote. CI for code commit `504bd31eadb496aa133db10d7ff401a1d95cc838` completed successfully:
  - VOIN Rust L1 — success (run 51927306720; formatting, Clippy with warnings denied, and workspace tests passed).
  - VOIN Solidity CI — success (run 51927306797).
  - VOIN Automated Tests — still running at the time of final check (run 51927306767; Python tests step was in progress).

## Next work
1. Integrate BftRoundEngine with PersistentSafetyStore using persist-before-sign and verified transition ordering.
2. Persist/recover sufficient certificate evidence to reconstruct locks after restart; fail closed when required evidence is absent or invalid.
3. Implement authenticated validator P2P transport and deterministic timeout/backoff.
4. Add model-based schedules, Byzantine faults, process crash/restart and storage fault injection.
