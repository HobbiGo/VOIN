# Four-Process BFT Fault-Test Harness

Status: **planned / not yet executed**. This document is a development-only acceptance contract. It does not claim that the current validator daemon is already a four-process consensus bootstrap.

## Safety boundary

- Run only in an isolated local/CI development environment.
- Generate a unique ephemeral identity and test key for each process at test startup. Never read production key paths or reuse deployment secrets.
- Give each validator a separate data directory, safety store, evidence store, ledger, replay store, and log.
- Use a fixed test chain ID and deterministic genesis fixture that cannot be confused with a public network.
- Do not connect to public peers, deploy contracts, publish releases, or mutate production state.
- Test verifiers and test signers must be compiled/configured only for the test harness. They must not be accepted by production configuration.

## Existing implementation boundaries observed

The persistent runtime and consensus driver exist, and the daemon exposes `run_with_consensus` / `run_with_consensus_starting`. The current daemon's startup proposal path is a development convenience, and the driver explicitly operates at a single height. The daemon source also documents that production consensus signing bytes and audited validator key providers remain release gates.

The current code therefore needs a process bootstrap and test-only dependency wiring before the scenarios below can be called real multi-process consensus tests. Existing in-process unit tests are not substitutes.

## Required harness architecture

1. Parent test coordinator creates an isolated temporary root and four independent validator workspaces.
2. Each child process receives only its own validator ID, ephemeral key material, TLS certificate/key, peer pin set, listen address, and data directory.
3. The four processes construct their own persistent stores, `PersistentBftRuntime`, and `PersistentConsensusDriver`, then enter `ValidatorDaemon::run_with_consensus`.
4. The coordinator waits for explicit commit events from all four children. It must fail on timeout, child exit, conflicting commit, missing evidence, or unexpected log termination.
5. The coordinator compares committed height, block hash, and state root from each child; it must not infer success from process liveness.
6. The coordinator terminates children and verifies that each independent store can be reopened and recovered.
7. All test artifacts and private test keys are removed with the temporary workspace after results have been collected.

## Scenario matrix

| ID | Scenario | Required assertion |
| --- | --- | --- |
| BASE-01 | Four independent processes, no faults | All four report the same committed height, block hash, and state root. |
| BYZ-01 | One test validator equivocates by signing conflicting votes for the same chain/height/round/phase | Honest quorum logic never commits conflicting blocks; equivocation evidence is retained. |
| NET-01 | Partition the peer graph so neither side has quorum | No side commits without quorum; after healing, all honest validators converge. |
| NET-02 | Delay and reorder valid messages | Stale messages cannot regress locks, rounds, or committed height; honest nodes eventually converge after delivery resumes. |
| NET-03 | Duplicate and replay frames | Exact retry handling is deterministic; conflicting or stale replay is rejected. |
| CRASH-01 | Crash each validator independently before commit | Restart restores its own durable state and rejoins without signing a conflicting vote. |
| CRASH-02 | Crash at each documented persistence boundary around commit | Recovery either completes from a verified commit certificate or fails closed; no partial state is reported as committed. |
| STATE-01 | Compare state roots after restart and subsequent commits | All honest validators have identical committed block hash and state root. |
| ROUND-01 | Delay proposal/votes until timeout and deliver late messages after round-change | Round advancement requires a verified round-change certificate; old-round traffic cannot corrupt the new round. |
| REPLAY-01 | Restart after accepting a peer frame and resend old/conflicting sequence | Persistent replay state rejects stale/conflicting frames while allowing only the explicitly defined exact retry. |
| OPS-01 | Run each process under a dedicated systemd unit in a Linux systemd-enabled test environment | Restart policy is exercised; each unit retains its own data directory and logs; recovery assertions still pass. |

## Byzantine fault model

The four-validator test set uses equal voting power. A single faulty validator is within the intended one-third fault bound. The test must also include a negative case where the faulty process attempts conflicting statements and a partition prevents an honest quorum. Do not weaken quorum thresholds or disable signature/context verification to make the scenario pass.

A successful test demonstrates only the tested implementation and schedules. It is not a formal proof of BFT safety or liveness.

## Timeouts and deterministic execution

Use a test-only clock/scheduler or bounded configurable durations so timeout scenarios are reproducible. Production timeout defaults must not be silently changed by the harness. Record the scheduled event, delivered event, validator, height, round, and resulting transition for each injected message.

## Result format

Each run must emit a machine-readable report containing:
- harness version, source commit, test chain ID, and scenario ID;
- four process IDs and validator IDs (never private keys);
- per-process exit status and restart count;
- event timeline and injected faults;
- committed height, block hash, state root, and round per validator;
- recovered lock/round/replay sequence evidence;
- pass/fail and the first violated invariant.

A scenario is **PASS** only when every required assertion is checked from process output and reopened persistent state. Missing evidence is FAIL/INCONCLUSIVE, never PASS.

## Implementation gates before execution

- [ ] Add a test-only child-process bootstrap that constructs one independent runtime/driver per process.
- [ ] Add ephemeral test key generation and test-only signing/verifier adapters.
- [ ] Add a deterministic four-process peer topology and coordinator.
- [ ] Add process-level commit event reporting and post-restart state-root inspection.
- [ ] Add controlled network fault injection and crash/restart orchestration.
- [ ] Add timeout scheduler injection and round-change event assertions.
- [ ] Add Linux systemd integration test, separately gated on a systemd-enabled runner.
- [ ] Run formatting, Clippy, workspace tests, then the four-process scenarios.
- [ ] Update this document with actual command, source commit, artifacts, and observed results.

Until all gates are implemented and run, this harness is **not complete** and no four-process resilience claim should be made.
