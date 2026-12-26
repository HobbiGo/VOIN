# Four-Process BFT Harness — Implementation Gap Analysis (2026-12-27)

**Status:** implementation prerequisite / not a passing BFT process test  
**Branch:** `feat/persistent-validator-runtime-v1`  
**PR:** #21 (draft; do not merge)

## 1. Objective

Replace the existing four-process mTLS mesh test with four independent operating-system validator processes that execute and persist the BFT protocol. The test is successful only when each process runs its own consensus driver and durable stores, and the test observes a common committed block hash and state root from all honest nodes.

## 2. Verified repository boundary

The current branch has:
- `PersistentConsensusDriver<K, B, C>` implementing proposal, prevote, prevote-QC, precommit, precommit-QC, and commit transitions.
- `ValidatorDaemon::run_with_consensus`, which serves authenticated mTLS peers, passes inbound consensus frames to the driver, and broadcasts driver outputs.
- Persistent safety, evidence, ledger, and peer replay stores.
- A transport-only `voin-validator --serve` startup path.

The executable does **not** yet construct or inject `PersistentConsensusDriver`. Its `--serve` path calls `ValidatorDaemon::run`, which explicitly reports `consensus=DISABLED`. Therefore the existing four-process script is a transport mesh test, not a BFT consensus test.

## 3. Required executable startup composition

Add a separate explicitly development-only startup mode or test harness binary. It must compose, per process:

1. Strict validator config and unique data directory.
2. A validator key provider whose local identity matches the configured validator and whose public-key registry matches the four-member validator set.
3. A `PersistentSafetyStore`, `ConsensusEvidenceStore`, and `NodeLedger`.
4. A `BftRoundEngine` restored from the durable safety/evidence state.
5. `PersistentBftRuntime` with real signature-verification adapters.
6. A deterministic block verifier and commit-payload resolver for a fixed, test-only genesis and deterministic transaction fixture.
7. `PersistentConsensusDriver` plus a dedicated round-change intent store.
8. `ValidatorDaemon::run_with_consensus`.
9. A read-only test control/status channel that reports committed height, block hash, state root, round and step. It must never expose key material or permit arbitrary signing.

Test keys must be generated in the test harness and isolated to disposable directories. Never load test private keys from committed TOML, logs, or production configuration. Fake digest signers may be used only in unit tests that explicitly test state-machine behavior; they cannot be used to claim cryptographic or production readiness.

## 4. Consensus process acceptance

For four equal-power validators:
- The deterministic proposer broadcasts a proposal.
- All honest nodes validate it and persist-before-sign prevotes.
- A 3-of-4 prevote quorum forms and is verified as a QC.
- Honest nodes persist the lock before signing precommits.
- A 3-of-4 precommit quorum forms and is verified.
- Every honest process commits the same block and computes the same state root.
- Each process is restarted from its own data directory and independently reports the same committed state.

The harness must assert the exact transition sequence and fail if it observes only TLS handshakes, peer counts, or message forwarding.

## 5. Fault schedules

Implement deterministic, reproducible schedules:
- Byzantine equivocation: one test validator signs conflicting votes for the same height/round/phase; honest validators reject the conflicting evidence and do not form an invalid quorum.
- Network partition: isolate one validator; the remaining three may commit, the isolated process must not fabricate a commit, and it must safely catch up after healing.
- Delayed/reordered/duplicate frames: verify context, sequence, and idempotent handler behavior.
- Crash points: before/after vote-intent persistence, after QC evidence persistence, after block append/fsync, before safety-height update, and after replay handler but before replay checkpoint.
- Restart: preserve locks, signed intents, evidence, ledger, and peer replay counters.
- Convergence: compare height, block hash, state root, and validator-set hash across all honest processes.

## 6. Updated implementation review (2026-12-27)

The earlier round-change concern above is resolved in the current branch implementation. The driver stores round changes under `(target_round, validator_id)`, validates chain ID, height, target round, validator-set hash, membership, and signature before accumulation, and filters quorum candidates by the exact target round. A regression test, `round_change_messages_from_different_targets_never_share_an_accumulator`, verifies that different target rounds cannot be combined. The prior statement that the map was keyed only by validator ID is stale and must not be used as a current blocker.

The current development child executable composes a local key provider, persistent safety/evidence/ledger stores, BFT engine/runtime, proposal verifier, commit resolver, consensus driver, and `run_with_consensus_starting`. The consensus daemon emits a `consensus_commit` log record after its ledger height advances, including validator ID, height, block hash, and state root. The parent shell script waits for all four per-validator records and compares the hashes and roots.

The following acceptance gaps remain:
- The four-process parent script has not yet been executed in a controlled environment for this commit; no real-process commit evidence is currently attached to the branch.
- Startup uses a fixed five-second proposal delay, not an explicit all-peer readiness barrier. A slow process or delayed TLS mesh can make the test flaky or start the proposal before all validators are ready.
- The current parent script covers only the nominal happy-path commit. It does not implement the Byzantine equivocation, partition/heal, delayed/reordered/duplicate frame, crash/restart, replay, and restart convergence matrix.
- The process evidence is currently parsed from logs. A structured evidence artifact with PID, validator ID, committed height, block hash, and state root should be emitted and retained by CI.
- The test binary uses deterministic, source-defined development keys and a fixed empty-block fixture. This is strictly test-only and is not evidence of production key custody, transaction execution, or cryptographic readiness.

## 7. Required implementation order

1. Add an explicit peer-readiness barrier and fail closed unless every process has authenticated all three peers before proposal scheduling.
2. Emit a structured, machine-verifiable commit evidence artifact for each process; include PID, validator ID, height, block hash, and state root.
3. Execute the nominal four-process run and retain all four independent process logs, data directories, and evidence records.
4. Add deterministic Byzantine, partition/heal, delay/reorder/duplicate, crash/restart, replay, and convergence schedules.
5. Run the complete fault matrix, verify durable recovery, and publish test artifacts/log summaries.
6. Re-run CI and verify that the development feature and keys remain excluded from default/production builds.
7. Keep PR #21 draft and do not merge or authorize testnet until real-process evidence, the fault matrix, and independent protocol/crypto reviews pass.

## 8. Non-claims

Until these tests pass, do not claim:
- four-process BFT consensus is running;
- Byzantine fault tolerance or liveness is proven;
- production-grade key custody or cryptographic audit is complete;
- the VOIN L1 is testnet- or mainnet-ready.
