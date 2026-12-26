# Implementation Progress — Round-Change Safety and Peer Supervision

**Date:** 2026-12-27  
**Branch:** `feat/persistent-validator-runtime-v1`  
**Scope:** follow-up work on the development-only validator consensus daemon.

## Implemented in this increment

### Persistent local round-change signing intent
- Added `round_change_intent.rs` as a separate versioned, checksummed sidecar. Keeping it separate avoids silently changing the existing safety-record schema or invalidating its checksums.
- The sidecar records chain, validator, height, target round, digest of canonical round-change signing bytes, and monotonic record sequence.
- Intent is fsynced and atomically renamed before the key provider is called.
- Exact retries after restart are permitted; conflicting intent for the same height/target round, wrong validator/chain context, and target-round regression are rejected.
- Added tests for exact retry after reopen, conflict rejection after reopen, and monotonic target-round behavior.
- Added `PersistentConsensusDriver::attach_round_change_intent_store` and `sign_local_round_change`; the driver now has an explicit persist-before-sign local round-change path.
- This path is not yet scheduled by a production timeout loop. The CLI does not yet instantiate and attach the sidecar automatically.

### Peer reconnect and health policy
- Added bounded exponential reconnect backoff (1s to 30s default) and reset after successful peer authentication.
- Wired bounded backoff into the consensus daemon's outbound peer reconnect loops.
- Added a process-local peer health tracker with Unknown/Healthy/Degraded/Unhealthy states and unit tests.
- The health tracker is a policy primitive only; it is not yet exposed through a health RPC, metrics endpoint, or external supervisor.

## Still not implemented / not accepted

1. **Real ECDSA + ML-DSA key custody:** `ValidatorKeyProvider` remains an interface. The existing digest-based test provider is not cryptography. No audited software keystore, HSM or remote-signer backend is configured. No private keys are stored in the repository.
2. **Four-process BFT agreement:** the existing four-process CI harness proves the authenticated mTLS mesh only. It does not prove proposal/vote/QC/commit agreement across four independent validator processes, partition behavior, restart recovery, or state-root convergence.
3. **Persistent replay protection:** authenticated session sequence checks currently reset with each process/session. A durable per-peer inbound/outbound sequence store and reconnect-safe gap semantics are still required.
4. **Health and supervision integration:** health state is process-local; no health RPC/metrics, heartbeat policy, systemd/container supervisor policy, restart budget, or operator runbook is wired.
5. **Timeout and liveness:** local round-change signing API exists, but a bounded timeout scheduler, validated highest-QC selection, round-change quorum formation under delayed/partitioned delivery, and liveness analysis remain open.
6. **Protocol freeze and independent review:** signing bytes remain provisional while RFC 0001 D1–D9 and RFC 0002 remain open. No production activation or public testnet is authorized.

## Safety statement

This increment is not a production-ready consensus daemon and does not authorize a testnet. Keep the PR draft and the daemon disabled by default until real audited key custody, protocol encoding freeze, four-process BFT agreement and restart/partition tests, durable replay protection, operational supervision, and independent security review are complete.
