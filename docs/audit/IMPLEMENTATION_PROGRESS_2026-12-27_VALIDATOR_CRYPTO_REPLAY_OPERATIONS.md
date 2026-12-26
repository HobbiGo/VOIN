# Implementation Progress — Validator Crypto, Replay Protection and Operations

**Date:** 2026-12-27  
**Branch:** `feat/persistent-validator-runtime-v1`  
**Status:** development increment; not production-ready.

## Implemented in this increment

### Validator signing backends
- Added `InMemorySoftwareValidatorKeyProvider` for ECDSA secp256k1 and ML-DSA-65 signing/verification.
- The provider binds the local secret to the validator public-key registry at construction and verifies peer signatures against that registry.
- Added `ExternalSignerKeyProvider` and `ExternalValidatorSigner` interface for HSM or remote signer clients. The adapter binds a key handle and algorithm to the validator registry, delegates signing, and performs local public-key verification.
- No private key material is stored in TOML or the repository.

**Important security limitation:** this is not an encrypted-at-rest software keystore. The software provider is in-memory only. The workspace currently uses RustCrypto `ml-dsa` 0.1.3, whose own documentation says the implementation has never been independently audited. Therefore this backend is experimental/development-only, not the requested independently assessed production crypto module. HSM/remote signer vendor clients, custody controls, key zeroization assessment, signing-rate limits, and independent cryptographic review remain open.

### Durable peer replay protection
- Added checksummed per-peer replay state with exclusive process lock and atomic/fsynced persistence.
- Outbound sequence numbers are reserved durably before transmission, preventing sequence reuse after restart.
- Inbound sequence and frame digest are checkpointed after successful consensus-message handling.
- Authenticated sessions restore the last inbound sequence after reconnect/restart.
- Exact retransmission of the last checkpointed frame is identified by digest; conflicting replay is rejected.
- Strictly increasing sequence gaps are allowed to account for an outbound sequence durably reserved before a failed connection write. Replays and regressions remain rejected.
- Unit tests cover restart, exact retry, conflicting replay, sequence gaps, and monotonic outbound reservation.

**Remaining replay limitation:** the checkpoint is updated after handler success. A process crash between durable consensus handling and replay checkpoint may cause the same frame to be handled again. Consensus handlers must be proven idempotent under this crash window; process-level crash/reconnect testing is still required.

### Health endpoint and metrics
- Added optional loopback-only HTTP endpoint configured by `health_listen_addr`.
- `GET /healthz` returns readiness.
- `GET /metrics` exports Prometheus counters/gauges for readiness, active peers, peer authentication failures, inbound frames and outbound frames.
- Health endpoint is wired into the consensus daemon path. It does not expose key material or validator configuration.

### Process supervision
- Added `deploy/systemd/voin-validator@.service` with restart-on-failure, restart delay, start-rate limits, unprivileged service identity, filesystem restrictions and resource limits.
- The unit is a deployment template and has not yet been exercised under production-like systemd failure/restart tests.

## Still open / not claimed complete

1. Encrypted-at-rest software keystore with authenticated encryption, OS secret integration, key rotation, secure import/export, memory handling and independent review.
2. An independently assessed ML-DSA implementation or validated cryptographic module. The current RustCrypto `ml-dsa` crate is explicitly unaudited.
3. Concrete PKCS#11/HSM and remote signer client implementations, device/service authentication, timeout/retry policy and signer failover.
4. Four independent validator processes running the actual BFT driver through proposal, prevote, precommit, QC and commit.
5. Four-process Byzantine equivocation, partition, delayed delivery, crash/restart and common state-root convergence tests. The current four-process harness still tests the mTLS mesh only.
6. Timeout/round-change scheduler. The persistent local round-change API exists, but safe escalation across target rounds requires round-change collection to be keyed by target round and a tested liveness policy.
7. Process-level replay crash-window tests, heartbeat semantics, health alerting, graceful shutdown and systemd restart validation.
8. Canonical signing bytes remain provisional until RFC 0001 D1–D9 and RFC 0002 are reviewed/frozen with golden test vectors.

## Safety and activation

- Keep PR #21 as draft.
- Do not enable the experimental software signer on production validators.
- Do not run a public or production testnet from this increment.
- The next release gate is a reviewable four-process BFT harness plus audited key custody and a completed crash/restart replay analysis.
