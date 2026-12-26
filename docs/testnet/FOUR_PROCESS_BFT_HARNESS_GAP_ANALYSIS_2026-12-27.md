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

## 6. Round-change correctness issue to resolve before the harness can pass

The current driver stores received round changes in one map keyed only by validator ID. Its quorum calculation can combine messages with different `target_round` values, then construct a certificate using the first map value's target round. This is unsafe: quorum accumulation must be isolated by the complete context `(chain_id, height, target_round, validator_set_hash)`, and duplicate/equivocation handling must be scoped to that context. Add tests proving that votes for different target rounds can never be combined into one certificate.

## 7. Required implementation order

1. Fix round-change accumulation context and add adversarial unit tests.
2. Add a development-only process bootstrap that constructs the complete driver composition without weakening production configuration.
3. Add process status/control reporting with strict read-only semantics.
4. Replace/extend the current four-process script so it launches the consensus-enabled binary, waits for explicit commit status, and compares state roots.
5. Add Byzantine, partition, delay/reorder, crash/restart, replay, and convergence schedules.
6. Run fresh CI and publish test artifacts/log summaries.
7. Keep PR #21 draft and do not authorize testnet until the process harness and independent protocol/crypto reviews pass.

## 8. Non-claims

Until these tests pass, do not claim:
- four-process BFT consensus is running;
- Byzantine fault tolerance or liveness is proven;
- production-grade key custody or cryptographic audit is complete;
- the VOIN L1 is testnet- or mainnet-ready.
