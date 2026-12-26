# VOIN Implementation Progress — 2026-12-26 (07)

## Scope
Continue the Rust Layer-1 consensus work after adding set-bound BFT vote and quorum-certificate primitives and persistent validator safety storage.

## Implemented in this increment
- Added select_weighted_proposer in crates/voin-consensus as a provisional deterministic weighted proposer-selection candidate.
- The candidate derives its sample from a SHA-256 domain-separated preimage containing chain ID, height, round, validator-set hash, parent hash, and rejection-sampling counter.
- It uses rejection sampling over a 128-bit sample before mapping into cumulative validator voting power, avoiding simple modulo bias.
- Validator iteration uses the BTreeMap ordering already used by ValidatorSet.
- Added tests for deterministic selection under identical context and rejection of incomplete seed input.
- Added sha2 as a direct dependency of voin-consensus.

## Protocol caveats
- This is a review candidate, not a frozen protocol rule.
- RFC 0001 still leaves canonical account/hash/encoding decisions open. The seed's string inputs must be replaced or formally constrained by canonical typed encodings before protocol freeze.
- A full proposer grinding/bias analysis, weighted-selection fairness review, adversarial tests, and independent consensus review remain required.
- This function alone does not implement proposal validation, prevote/precommit state transitions, valid-round proofs, round-change, timeouts, commit processing, or network transport.

## CI evidence
- CI for this increment was triggered after the code and dependency updates. At report creation, Rust L1, VOIN Automated Tests, and Solidity CI were still running; no pass claim is made here.
- The Vercel status check may fail independently due to the previously observed Vercel build-rate limit; it is not evidence of Rust consensus correctness.

## Next work
1. Complete a BFT engine state model only after formalizing the valid-round and round-change rules in RFC 0002.
2. Bind the engine's certificate verification to persistent safety transitions; do not expose record_verified_* calls to untrusted input.
3. Add model-based adversarial schedules and crash/fault-injection coverage.
4. Continue authenticated validator networking and node-process lifecycle work.
