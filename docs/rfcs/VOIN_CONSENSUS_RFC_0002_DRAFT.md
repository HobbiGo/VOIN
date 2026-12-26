# VOIN Consensus RFC 0002 — Weighted Round-Based BFT (Draft 0.1)

**Status:** Draft for review; not frozen or approved for production.  
**Scope:** L1 proposer, proposal, prevote, precommit, locking, round-change, commit certificates, and persistent validator safety.  
**Relationship:** Depends on RFC 0001 for chain identity, canonical message encoding, hash domains, and signature-suite identifiers. RFC 0001 decisions D1–D9 remain open.

## 1. Goals and non-goals

This draft proposes a partially synchronous, weighted, round-based Byzantine fault-tolerant consensus protocol for a fixed validator set at each height.

Goals:
- deterministic interpretation of proposals and votes;
- safety under a Byzantine voting-power bound strictly below one third;
- weighted quorum certificates;
- explicit locks and proof-based relocking;
- crash-safe persist-before-sign behavior;
- validator-set changes effective only at a committed height boundary;
- clear separation between local timeouts and authenticated protocol messages.

Non-goals for this draft:
- freezing transaction or block wire bytes;
- selecting a final proposer-selection algorithm;
- defining P2P transport or peer discovery;
- claiming liveness under a fully asynchronous network;
- production activation or mainnet readiness.

## 2. Safety and liveness assumptions

For each height, the validator set and its voting powers are fixed by the committed state at the preceding height. Let total voting power be W.

The protocol requires:
- Byzantine voting power strictly less than W/3;
- an honest validator never signs conflicting messages for the same chain/height/round/phase;
- quorum certificates contain authenticated votes from distinct eligible validators;
- vote signatures bind chain ID, height, round, phase, validator identity, validator-set hash, and block identifier;
- honest validators persist vote intent and lock state before producing signatures;
- all honest validators validate the same deterministic block validity rules.

Safety is intended to hold without synchrony. Liveness requires eventual network synchrony, functioning honest voting power above two thirds, and a progressing proposer/timeout schedule.

A weighted quorum is the minimum integer power satisfying the protocol's two-thirds threshold. The implementation must use overflow-safe arithmetic and must reject duplicate validator votes before summing power.

## 3. Per-height and per-validator state

For a validator, the consensus state is keyed by:
- chain ID;
- validator ID;
- height;
- validator-set hash.

Persistent state includes:
- current height, round and step;
- last signed prevote intent and precommit intent for the active round;
- locked block identifier and lock round;
- digest of the certificate that justified the current lock;
- last verified round-change certificate digest;
- last committed block and commit-certificate digest;
- monotonic persistence sequence.

A restart must load and validate this state before enabling any vote-signing path. A checksum failure, identity mismatch, validator-set mismatch, unsupported version, or persistence error must fail closed.

The persistent store is not itself a certificate verifier. Only a consensus engine that has cryptographically validated a certificate may call the corresponding `record_verified_*` operation.

## 4. Message model (logical fields; encoding not frozen)

### 4.1 Proposal

A proposal logically contains:
- chain ID, height, round;
- validator-set hash;
- proposer identity;
- block identifier and block data/reference;
- optional valid-round and prevote certificate for that earlier round;
- proposer signature.

A development-stage proposal envelope and verifier now check chain/height/round/set/parent context, deterministic proposer authorization, deterministic block validation through a required verifier interface, proposal signature through a required verifier interface, and an optional lower-round prevote QC for the same block. The envelope's signing bytes and seed-field canonicalization remain open pending RFC 0001.

A proposal is accepted only if the proposer is authorized for that height/round, the block extends the expected parent, all block-level limits and deterministic validity rules pass, and any included valid-round certificate verifies.

### 4.2 Vote

A vote contains:
- chain ID, height, round;
- phase: prevote or precommit;
- validator-set hash;
- validator identity;
- block identifier, or explicit nil;
- signature.

Nil is a protocol value, not an empty/missing field in the eventual canonical wire format.

### 4.3 Quorum certificate

A quorum certificate contains one authenticated vote per distinct validator for the same chain, height, round, phase and block identifier. Verification checks membership, signature, duplicate absence, voting-power sum, and quorum threshold. The certificate digest is computed over a canonical ordered representation defined only after RFC 0001 encoding decisions are settled.

### 4.4 Round-change evidence

Round-change evidence identifies the target round and carries the highest verified prevote quorum certificate known to the sender, if any. A validator must verify the evidence before advancing its local round or using it to unlock/relock.

## 5. Proposed round flow

For each height, rounds begin at zero.

1. The deterministic proposer for the round broadcasts a proposal.
2. Each validator validates the proposal and decides its prevote.
3. A validator persists its exact prevote intent before signing.
4. Once a validator verifies a prevote quorum certificate for a non-nil block, it persists a lock for that block and certificate before signing a matching precommit.
5. A validator persists its precommit intent before signing.
6. A verified precommit quorum certificate for a non-nil block commits that block and advances height.
7. Timeouts or sufficient round-change evidence advance validators to a later round. Local timeout alone never creates a commit or proves another validator's vote.

## 6. Prevote and lock rules

A validator may prevote:
- a valid proposed block if it is not locked, or if the proposal carries a valid prevote certificate at a round not lower than its current lock round;
- its currently locked block when the proposal/round evidence permits continuing that lock;
- nil when no safe valid proposal is available.

A validator must not prevote a different non-nil block merely because the round number increased.

A verified prevote quorum certificate for block B at round r can establish or update the lock to B only when the proof is valid for the same chain, height, validator-set hash and round. A conflicting lock may be replaced only by a verified higher-round prevote quorum certificate satisfying the protocol's unlock rule. A round-change message or digest without a verified quorum certificate is insufficient.

The exact valid-round comparison and proposal acceptance rule must be formalized with proof sketches and adversarial tests before the engine is considered complete.

## 7. Precommit and commit rules

A non-nil precommit is permitted only after the validator has persisted a matching lock justified by a verified prevote quorum certificate. Otherwise the validator precommits nil.

A block is committed only after a valid precommit quorum certificate for that exact block at the current height and round. The commit record must bind:
- block identifier;
- height and parent;
- validator-set hash;
- precommit certificate digest.

A commit certificate is verified before the persistent safety state advances to height + 1. The next validator set is derived from committed state, never from an uncommitted proposal.

## 8. Round advancement

A validator may advance to a higher round after:
- a local timeout policy triggers a new-round attempt, and/or
- authenticated round-change evidence is received.

Before signing in the new round, it persists the new round and evidence digest. Its existing lock is retained. A lock can change only after verifying the higher-round prevote quorum certificate required by Section 6.

The protocol must specify deterministic timeout backoff, message handling for delayed prior-round votes, and how validators reconcile different highest-known valid-round certificates. These details remain open in this draft.

## 9. Validator-set transitions

The validator set for height h is derived from committed state at height h-1. A validator-set change:
- cannot affect votes already being processed at height h;
- is activated only at the next height boundary;
- must have a canonical validator-set hash;
- requires every validator to bind its persisted safety state to the expected set hash before signing at the new height.

Rules for validator removal, key rotation, jailed status, and emergency recovery require a separate governance/state-transition specification.

## 10. Required verification and test matrix

Before implementation can be marked integrated, tests must include:
- quorum boundary and overflow cases for uneven voting powers;
- duplicate validator votes and conflicting block hashes;
- forged, wrong-chain, wrong-height, wrong-round, wrong-phase and wrong-set certificates;
- delayed and reordered proposals/votes;
- two conflicting blocks each attempting to obtain a quorum;
- lock preservation and valid higher-round unlock;
- crashes before/after intent write, file sync, rename, directory sync, signature creation and message broadcast;
- restart with stale, corrupt, truncated, wrong-validator and wrong-set safety records;
- validator-set transition while old-round messages remain in flight;
- network partitions, delayed proposer, proposer equivocation and Byzantine vote behavior;
- multi-process deterministic replay and liveness recovery after synchrony returns.

Property-based and model-based tests should explore short adversarial schedules. Safety claims require an explicit proof argument reviewed independently; tests alone are not a proof.

## 11. Open decisions

1. Deterministic weighted proposer-selection algorithm and tie-breaking. A provisional SHA-256 domain-separated, rejection-sampled weighted candidate now exists in voin-consensus; canonical seed encodings, entropy/grinding analysis, validator-set ordering rules, and independent review remain open.
2. Exact round-change quorum/evidence threshold and timeout progression.
3. Exact valid-round certificate selection and lock-unlock condition.
4. Canonical certificate representation and signing bytes, dependent on RFC 0001.
5. Validator-set activation and key-rotation edge cases.
6. Crash-consistency guarantees across safety state, block commit, and state snapshot.
7. Liveness bounds and operational timeout parameters.

No wire format, proposer algorithm, or production consensus rule is frozen by this draft.

## 12. Implementation status

The repository currently contains:
- a weighted vote/quorum building block in `voin-consensus`;
- an explicit development BFT round engine with proposal-aware lock-preserving prevote decisions, verified prevote/precommit QC handling, commit transition, authenticated round-change certificate verification, and timeout-as-request semantics;
- a set-bound `BftVote` envelope, per-block vote accumulator, external quorum-certificate verification function, provisional deterministic weighted proposer-selection candidate, and proposal-verification primitives;
- a persistent validator safety store in `voin-node` with persist-before-sign intents, anti-equivocation checks, lock persistence, certificate-gated round/height transitions, checksums, and process locking.

It does not yet contain persistent integration of every round-engine transition with the safety store, authenticated validator network, durable canonical QC recovery, full adversarial/model-based testing, or independent safety proof/review. The proposer-selection candidate is not frozen and must not be treated as a production consensus rule. The safety-store certificate APIs trust the caller to have verified the relevant certificate and must not be exposed directly to untrusted input.

**Status: Draft / development only / not approved for production.**
