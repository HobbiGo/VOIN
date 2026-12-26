# VOIN Implementation Progress — 2026-12-26 (07)

## Scope
Continue the Rust Layer-1 consensus work after adding set-bound BFT vote and quorum-certificate primitives and persistent validator safety storage.

## Implemented in this increment
- Added select_weighted_proposer in crates/voin-consensus as a provisional deterministic weighted proposer-selection candidate.
- The candidate derives its sample from a SHA-256 domain-separated preimage containing chain ID, height, round, validator-set hash, parent hash, and rejection-sampling counter.
- It uses rejection sampling over a 128-bit sample before mapping into cumulative validator voting power, avoiding simple modulo bias.
- Validator iteration uses the BTreeMap ordering already used by ValidatorSet.
- Added tests for deterministic selection under identical context and rejection of incomplete seed input.
- Added BftProposal and ProposalContext plus verifier interfaces for proposer signature and deterministic block validation.
- Proposal verification checks context binding, selected proposer, parent hash, block validation, proposal signature, and optional lower-round prevote QC for the same block.
- Added tests for selected-proposer authorization, parent binding, invalid block rejection, valid lower-round QC acceptance, and insufficient-QC rejection.
- Added sha2 as a direct dependency of voin-consensus.

## Protocol caveats
- This is a review candidate, not a frozen protocol rule.
- RFC 0001 still leaves canonical account/hash/encoding decisions open. The seed's string inputs must be replaced or formally constrained by canonical typed encodings before protocol freeze.
- A full proposer grinding/bias analysis, weighted-selection fairness review, adversarial tests, and independent consensus review remain required.
- This function alone does not implement proposal validation, prevote/precommit state transitions, valid-round proofs, round-change, timeouts, commit processing, or network transport.

## CI evidence
- GitHub Actions for code commit 008421177422056f4da089ceebcabeab7f0a7021 completed successfully:
  - VOIN Rust L1 — success (run 51917978070; includes formatting, Clippy with warnings denied, and workspace tests).
  - VOIN Automated Tests — success (run 51917978140).
  - VOIN Solidity CI — success (run 51917978099).
- A separate Vercel status check reported failure with a build-rate-limit message. This is an external preview/deployment limitation, not a Rust L1 CI failure.

## Next work
1. Complete a BFT engine state model only after formalizing the valid-round and round-change rules in RFC 0002.
2. Bind the engine's certificate verification to persistent safety transitions; do not expose record_verified_* calls to untrusted input.
3. Add model-based adversarial schedules and crash/fault-injection coverage.
4. Continue authenticated validator networking and node-process lifecycle work.
