# Development-only four-process consensus bootstrap

Status: implementation design derived from the current source tree; this document does not claim that the bootstrap or scheduler has been implemented or executed.

## Current code boundary

- `ValidatorDaemon::run_with_consensus(config, driver)` delegates to `run_with_consensus_starting(config, driver, None)`. It starts the authenticated peer mesh but submits no proposal.
- `run_with_consensus_starting` accepts one prebuilt `(block_hash, block_data)` pair and delays submission by five seconds. It is a one-shot startup hook, not a height/round scheduler.
- `PersistentConsensusDriver::propose_block` checks deterministic proposer selection before signing and processing a proposal locally.
- A commit requires a `CommitPayloadResolver` to resolve the certified hash to a complete `CommitPayload`; the ledger then verifies the signed transactions and signature policies.
- `ProposalBlockVerifier` must parse and validate the canonical block bytes and verify that the proposal hash matches the block hash. An accept-all verifier is unsuitable for the process harness.

## Required development-only interfaces

Introduce an explicit development bootstrap API rather than silently changing production startup behavior:

1. `DevelopmentProposalBuilder`: given immutable proposal context (chain ID, next height, round, validator-set hash, parent hash, selected proposer, parent timestamp, and the deterministic test fixture), construct a canonical `Block` and its execution payload.
2. `DevelopmentCommitPayloadResolver`: retain the exact payload keyed by the canonical block hash and return it only for that hash. Reject unknown hashes and payload/hash mismatches.
3. `DevelopmentProposalBlockVerifier`: deserialize canonical block bytes, recompute the block hash and transaction root, validate chain/height/parent/proposer/timestamp and deterministic state transition, and reject malformed or non-canonical bytes.
4. `DevelopmentProposalScheduler`: wait for an explicit peer-mesh readiness condition, inspect the driver's current height and round, calculate the selected proposer using the same `select_weighted_proposer` inputs as the driver, and have only that process build and submit the candidate. After commit or round change, re-evaluate context; never reuse a stale candidate.

The scheduler must not weaken the quorum, create a second vote path, bypass `PersistentSafetyStore`, or sign a proposal for a validator other than the selected proposer.

## Deterministic fixture

The first end-to-end fixture should be a fixed, deterministic transfer from a funded development account with a fixed nonce and transaction data. Each process independently derives the same block and payload from the same genesis allocation/configuration and committed parent state. The fixture must use explicit test-only account signing keys and signature policies; it must not borrow validator consensus keys or production account keys.

A zero-transaction block is a useful isolated plumbing test, but it is not a substitute for the agreed deterministic signed-transaction fixture. Do not label a zero-transaction test as proof of transaction execution or account-signature validation.

## Four-process acceptance evidence

The parent harness must spawn four OS processes. Each child must:

- have a distinct validator ID, consensus test key, TLS identity, data directory, safety store, evidence store, replay store, and ledger;
- construct its own `PersistentBftRuntime` and `PersistentConsensusDriver`;
- enter the consensus-enabled daemon loop;
- emit a machine-readable commit record containing validator ID, height, block hash, and state root.

The parent accepts the run only when all four independent records show the same target height, block hash, and state root. It must also verify that no child shares a persistent data directory or private-key file with another child.

## Fault matrix after the baseline commit

Run each fault in a separate fresh fixture and preserve process logs and store snapshots:

- one Byzantine process sends conflicting proposals/votes; honest quorum and safety state must remain protected;
- network partition plus delay/reordering; no commit without the existing quorum, then convergence after connectivity returns;
- crash/restart each validator at defined consensus boundaries; recover only from persisted, reverified evidence;
- replay old authenticated frames; persistent replay protection rejects them;
- restart all four processes and compare committed block hash and state root;
- verify process supervision restarts failed children without reusing another validator's identity or store.

## Production isolation

The development bootstrap, fixture signer, test TLS CA, and test verifier must live behind an explicit development/test feature or test-only target. Production configuration must reject development identity markers and test key material. The normal production `run_with_consensus` path must remain non-scheduled unless a separately reviewed production scheduler is introduced.

## Implementation order

1. Add canonical fixture builder, test account signer, resolver, and strict block verifier with focused unit tests.
2. Add an explicit development scheduler entry point and test that only the selected proposer submits.
3. Add the child-process executable and parent harness; prove one commit across four processes.
4. Add restart/recovery assertions and run the full fault matrix.
5. Run the full workspace test suite and CI, then conduct the requested end-to-end audit.

No step is complete until its code, process logs, and CI evidence exist.
