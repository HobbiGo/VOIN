# VOIN Persistent Validator Testnet — Deployment Readiness Plan

**Status:** DESIGN / NOT AUTHORIZED FOR PUBLIC TESTNET  
**Network:** isolated development testnet only  
**Canonical branch:** `main`

## 1. Purpose and safety boundary

This document defines the deployment boundary for a persistent Rust validator testnet. It does not authorize mainnet, public token value, bridge settlement, or production validator operation.

A Vercel deployment is not a validator runtime. Vercel may host non-authoritative web interfaces, dashboards, API gateways, and explorer pages. Consensus validators require long-lived processes, stable peer connectivity, durable local storage, controlled restart behavior, and independently managed validator keys.

## 2. Current implementation evidence

The repository currently contains:
- Rust workspace crates `voin-core`, `voin-consensus`, and `voin-node`.
- Development BFT round engine and persistent safety/evidence/ledger primitives.
- Transport-neutral P2P handshake and consensus message validation boundary.
- Development multi-node recovery and network-schedule tests.

The following are still blockers to a real persistent testnet:
- The validator daemon and four-process transport harness exist, but the BFT consensus service is still disabled; process supervision/restart policy and production vote signing are not complete.
- Mutual-TLS transport and certificate-to-validator pinning are integrated with the daemon. Consensus frame processing, application-level signed transcript, persistent replay counters, peer lifecycle/backoff policy, rate limiting, and independent transport review remain open.
- No production handshake, proposal, vote, QC, and round-change signing/verification implementation using frozen canonical bytes.
- RFC 0001 D1-D9 and RFC 0002 are drafts; canonical signing/wire encodings and complete BFT protocol decisions are not frozen.
- P2P replay sequence state, peer membership lifecycle, reconnect/backoff, rate limiting, bounded queues, sync protocol, and DoS controls are not integrated into a persistent network service.
- Validator-set activation, deterministic proposer scheduling, timeouts/liveness, multi-process fault testing, and independent consensus review remain open.

Do not deploy a process that substitutes mock verifiers or test keys for these missing components.

## 3. Target topology

Initial isolated devnet target: four independently operated validator processes, each with its own host/failure domain and persistent volume. Three of four equal-power validators are required for a two-thirds quorum in this test configuration.

| Node | Validator identity | Role |
|---|---|---|
| node-1 | v1 | validator |
| node-2 | v2 | validator |
| node-3 | v3 | validator |
| node-4 | v4 | validator |

A separate non-validator observer may run RPC, indexing, metrics, and explorer services. Do not place all validators on one host and call that a multi-node resilience test.

## 4. Runtime placement and storage

Use persistent Linux hosts or a container/orchestrator environment that supports long-running processes and persistent volumes. Each validator requires:
- Dedicated service identity and least-privilege filesystem permissions.
- Persistent data directory for block log, snapshots, safety state, consensus evidence, and peer replay state.
- Exclusive process lock and a single active process per validator data directory.
- Time synchronization and monotonic timeout handling.
- OS-generated cryptographic randomness.
- Validator private keys injected through a dedicated secret manager or protected host keystore; never committed to Git, container images, logs, or ordinary environment dumps.
- Encrypted backups, tested restore, and a documented key-rotation/revocation procedure.
- Resource limits, disk-capacity alerts, process supervision, restart policy, and graceful shutdown.
- Network policy allowing only documented validator peer ports and separately authenticated operator/RPC access.

A process restart must never erase or regenerate validator identity, safety state, evidence, or replay protection.

## 5. Required configuration contract

A Rust host executable now supports `voin-validator --check-config <validator.toml>` and `voin-validator --serve <validator.toml>`. Serve mode validates strict TOML, checks the local certificate pin, opens and holds exclusive durable safety/evidence/ledger stores, accepts mutual-TLS peer connections, authenticates remote certificate fingerprints against the active validator set, and checks the peer hello's TLS exporter binding. Consensus vote processing and signing remain explicitly disabled.

A mutual-TLS transport library is present in `voin-node::transport`. The current daemon now maps the authenticated TLS leaf certificate DER SHA-256 fingerprint to exactly one active validator ID from the configured validator set, verifies the remote peer hello against the TLS exporter channel binding and chain/protocol context, and maintains a deterministic four-node full mesh. Each validator configuration pins all four certificate fingerprints and lists the other three peer endpoints. This is transport-level identity authentication anchored in mTLS certificate possession; it is not yet a separate VOIN application-signature transcript.

Example configuration: `deploy/devnet/validator-1.example.toml`. For a disposable local four-process mesh, run `scripts/devnet/generate-four-validator-configs.sh`, build `cargo build -p voin-node --bin voin-validator`, then run `scripts/devnet/run-four-validator-processes.sh`. The scripts generate short-lived local test certificates and start four independent OS processes with separate data directories. Never reuse generated keys outside the isolated development environment.


The future validator executable must validate a versioned configuration at startup. The configuration contract must include:
- chain ID and protocol version;
- validator ID and active validator-set identity;
- listen address and explicit peer allowlist/bootstrap peers;
- persistent data directory;
- key-provider reference (not private key material);
- peer transport and certificate/channel-binding policy;
- message/frame and queue limits;
- timeout, retry, and backoff policy;
- snapshot and backup policy;
- metrics/health endpoints and log redaction policy.

Unknown fields, missing required fields, unsupported protocol versions, chain mismatch, empty peer lists where required, and unsafe filesystem permissions must fail closed. The actual schema must be versioned and implemented with the validator process, not treated as an arbitrary environment-variable list.

## 6. Testnet acceptance gates

### Gate A — executable and configuration
- One documented Rust validator binary starts from a clean machine.
- Typed config validation and safe defaults are tested.
- Startup checks chain identity, validator membership, key identity, storage ownership, and data compatibility.
- Shutdown/restart preserves identity and all safety state.

### Gate B — authenticated network
- Real TLS/Noise transport is integrated and independently reviewed.
- Handshake signs a canonical transcript including chain, protocol, both validator identities, nonce, and channel binding.
- Sequence/replay protection survives restart and peer reconnect.
- Rate limits, queue bounds, timeouts, peer eviction, and backoff are tested.

### Gate C — four-node correctness
- Four processes on separate failure domains exchange proposal, prevote, precommit, QC, and round-change messages.
- Three honest nodes commit the same block when the fourth is offline.
- No commit occurs below quorum.
- Partition/heal, delayed/reordered/duplicate messages, equivocation, malicious peer, and validator-set change schedules are tested.
- Nodes converge on identical block hash, state root, height, and validator-set identity.

### Gate D — persistence and recovery
- Fault injection covers evidence write, block append/fsync, snapshot write/rename, safety-height update, and process restart.
- Recovery is idempotent and fails closed on missing, corrupt, mismatched, or unverifiable evidence.
- Restore from backup and disk-full/read-only/corrupt-tail scenarios are tested.
- Long-running soak test and disk-growth/replay measurements are recorded.

### Gate E — independent review
- Consensus safety/liveness assumptions, cryptographic transcript, transport, key handling, and storage recovery receive independent review.
- All critical/high findings are remediated and regression-tested.
- Testnet results and remaining limitations are published before any broader testnet invitation.

## 7. Operational monitoring

At minimum, expose authenticated or appropriately restricted metrics for:
- process health, build/version, chain ID, validator-set hash;
- committed height, block hash, state root, round and consensus step;
- peer count, authenticated peer identity, disconnect/reconnect and handshake failures;
- message counts, invalid signatures, replay/sequence failures, queue depth and rate-limit events;
- proposal/vote/QC/round-change latency and quorum status;
- disk usage, fsync/checkpoint duration, snapshot age, recovery events;
- clock drift, CPU, memory, file descriptors, and network I/O.

Never expose private keys, seed material, raw authentication secrets, or sensitive operator data in logs or metrics.

## 8. Immediate implementation sequence

1. Complete the in-process network schedule and crash-boundary matrix in CI.
2. Add process-level tests that launch multiple validator executables with isolated data directories.
3. Define/freeze the protocol and canonical signing transcript through reviewed RFCs.
4. Implement the validator executable, typed configuration, real transport, persistent peer replay state, sync and supervision.
5. Run four-node partition, Byzantine, crash, restore, and soak tests.
6. Obtain independent review and only then decide whether to open an isolated devnet.

**Current decision:** no public testnet deployment until Gates A-E have evidence. Vercel deployment status is not validator-network readiness evidence.
