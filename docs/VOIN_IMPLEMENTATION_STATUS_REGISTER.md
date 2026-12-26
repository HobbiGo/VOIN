# VOIN Implementation Status Register

**Baseline:** 2026-12-26  
**Branch:** `main`  
**Authority:** Complete Build Execution Plan v1.0  
**Rule:** Status describes evidence currently present, not intention. Update this register whenever implementation or acceptance evidence changes.

Status meanings: NOT STARTED, DESIGN, IN PROGRESS, IMPLEMENTED, INTEGRATED, REVIEW REQUIRED, APPROVED FOR RELEASE, DEFERRED.

## L1 — Layer-1

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| L1-01 | Protocol identity | DESIGN | RFC 0001 Draft 0.1; resolve D1-D9 and freeze versioning |
| L1-02 | Transaction model | IN PROGRESS | Strict network transaction and signed-envelope decoders added with required-field, unknown-field, size and signature-count checks; typed action schema and frozen wire model remain open |
| L1-03 | Block model | IN PROGRESS | Header and block encoding prototype; final schema and vectors open |
| L1-04 | Hash and commitments | IN PROGRESS | SHA-256 domains and transaction Merkle prototype; state commitment design open |
| L1-05 | Deterministic execution | IN PROGRESS | Basic state machine; typed actions, complete errors and invariants needed |
| L1-06 | Fees and resources | DESIGN | Basic fee field exists; complete fee economics and numeric resource table absent |
| L1-07 | Consensus | IN PROGRESS | Weighted quorum arithmetic hardened; set-bound BftVote, per-block weighted vote accumulator and external QC verification prototype added; persistent checksummed validator safety store and PersistentBftRuntime integrate persist-before-sign, lock/QC evidence, round-change evidence, commit ordering and recovery of the known ledger/safety-height crash gap. Development BFT round engine and authenticated P2P protocol boundary exist; in-process partition/delayed-delivery/equivocation and multi-node crash recovery tests now exercise key paths. Provisional domain-separated signing encoders, ECDSA/ML-DSA key-provider contract, provider-backed verifiers, and PersistentConsensusDriver cover proposal, vote, QC and commit paths. A separate checksummed/fsynced round-change intent sidecar now persists canonical signing digests before local round-change signatures; the driver exposes a persist-before-sign local round-change API when the sidecar is attached. The sidecar has restart/conflict/regression tests. An in-memory software ECDSA/ML-DSA provider and a generic HSM/remote-signer adapter contract now exist, but the ML-DSA crate currently used by the workspace explicitly states it has not been independently audited; encrypted-at-rest software keystore, vendor-specific HSM/remote signer clients, key zeroization/custody assessment, and independent crypto review remain open. A separate development-only `voin-dev-validator` now composes the software test signer, PersistentBftRuntime, PersistentConsensusDriver, per-process stores and the consensus-enabled daemon. CI run VOIN Rust L1 #451 passed a four-independent-process proposal → prevote → prevote QC → precommit → commit happy path; all four processes reported the same height-1 block hash `46ba46b958bed12c05db156613dda426aebeadf755e02d68f3d6008cd0b08eac` and state root `4484445c32317fa46a657aa6b13d5e3693289dff1622cf9783e9b7d8430181d3`. This is one empty-transaction development fixture, not a safety/liveness proof. Byzantine process-level, partition, delayed/reordered delivery, crash/restart, timeout/round-change scheduling, model checking and independent safety review remain open |
| L1-08 | Validator network | IN PROGRESS | Transport-neutral validator handshake and proposal/vote/QC/round-change message validation boundary plus in-process partition, delayed-message, replay and equivocation simulation. Mutual-TLS transport is integrated with a persistent validator host daemon; TLS leaf-certificate SHA-256 pins map authenticated sessions to active validator IDs, exporter-bound peer hello is checked, and CI starts four independent OS processes that mutually authenticate all three peers. Consensus frame processing is now wired through the persistent BFT driver in a separate run_with_consensus host mode, with bounded frame reads/writes, per-peer sequence checks, and broadcast of returned proposal/vote/QC/round-change-certificate messages. Local round-change signing intent is now persisted through a dedicated sidecar. Bounded exponential reconnect backoff and a process-local peer health tracker are implemented; reconnect backoff is wired into consensus daemon dial loops. A checksummed per-peer replay store now checkpoints inbound sequence/digest after successful handling and reserves outbound sequence before send; the consensus daemon restores inbound high-water state on reconnect and uses persistent outbound counters. A loopback-only HTTP /healthz and Prometheus /metrics endpoint is configurable and reports readiness, active peers, authentication failures and frame counters. A separate four-process consensus-enabled dev binary now uses the same mTLS mesh and real ECDSA signatures over the provisional devnet transcript; CI run VOIN Rust L1 #451 passed one proposal-to-commit happy path and compared identical block hash/state root across four independent process stores. Persistent replay behavior has unit coverage, but process-level crash/reconnect fault injection, Byzantine/partition/delay schedules, heartbeat semantics, rate limits, sync and independent review remain open |
| L1-09 | Node process | IN PROGRESS | `voin-validator --check-config` and `--serve` exist; serve mode holds persistent stores and runs an authenticated mTLS peer mesh; run_with_consensus accepts an injected persistent BFT driver and routes authenticated frames through it. A separate development-only `voin-dev-validator` now constructs a disposable ECDSA test provider, fixture block verifier/resolver, PersistentBftRuntime and PersistentConsensusDriver for each process. CI run VOIN Rust L1 #451 passed a four-process BFT happy-path commit. The production `voin-validator` CLI still does not construct a production key provider/commit resolver, so it does not launch production consensus by itself. The daemon has bounded reconnect backoff and a process-local health policy primitive, but the CLI still does not construct a production key provider/commit resolver or attach the round-change store. A hardened systemd unit template with restart-on-failure and process sandboxing is present. The health endpoint and peer replay store are wired into the consensus daemon path. OS-level supervision has a template but has not been exercised in a production-like host; timeout/round-change scheduler, shutdown coordination, durable heartbeat and operator alerting remain open |
| L1-10 | Durable storage | IN PROGRESS | Full-block BlockStore, versioned logical snapshots and atomic checksummed disk checkpoints; NodeLedger validates checkpoint height/hash/state-root against block history and replays later blocks. Multi-node recovery and commit-boundary matrix now test evidence-only, block/state-before-safety-height, idempotent recovery and restart state-root consistency. Compaction, bounded replay, broader fsync/rename/disk-failure injection and multi-file crash atomicity remain open |
| L1-11 | Runtime and programs | NOT STARTED | Production deterministic VM/metering not evidenced |
| L1-12 | Native assets and tokens | DESIGN | Basic account balances exist; full asset/token protocol and runtime not evidenced |

## PQ — Cryptography, identity, and migration

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| PQ-01 | Crypto suite registry | DESIGN | Prototype algorithm IDs; immutable registry and full encodings required |
| PQ-02 | Signature verification | IN PROGRESS | ECDSA and ML-DSA-65 verifier prototype; interoperability and independent audit required |
| PQ-03 | Adaptive Cryptography | DESIGN | Approved architecture direction; deterministic policy integration required |
| PQ-04 | Hybrid Identity | DESIGN | Partial account signature policy; authenticated identity model required |
| PQ-05 | Key lifecycle | DESIGN | Rotation/revocation/recovery not complete as consensus-bound state |
| PQ-06 | Secure Migration | IN PROGRESS | Challenge/proof prototype; persistent one-time migration state and replay protection required |
| PQ-07 | Proof Framework | DESIGN | Architecture approved; registry/verifier interfaces and implementations required |
| PQ-08 | Crypto agility governance | DESIGN | Policy concept; activation/deprecation governance and tests required |

## AI — VOIN AI Network and Verifiable Compute

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| AI-01 | Provider registry | NOT STARTED | No integrated production registry evidenced |
| AI-02 | Model/artifact registry | NOT STARTED | No integrated registry evidenced |
| AI-03 | Job specification | DESIGN | Blueprint lifecycle; versioned job schema required |
| AI-04 | Marketplace | NOT STARTED | No integrated marketplace evidenced |
| AI-05 | Scheduler | NOT STARTED | No integrated scheduler evidenced |
| AI-06 | Execution agents | NOT STARTED | Isolated provider execution not evidenced |
| AI-07 | Verifiable Compute | DESIGN | Approved architecture direction; task-specific verification required |
| AI-08 | Proof integration | DESIGN | Depends on Proof Framework |
| AI-09 | Metering and settlement | DESIGN | Requires verified receipts and L1 settlement interface |
| AI-10 | AI API/SDK | NOT STARTED | Versioned API and SDK not evidenced |
| AI-11 | Privacy and security | DESIGN | Blueprint principles; service-specific threat model and controls required |

## MC — Multi-chain

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| MC-01 | Chain adapter interface | DESIGN | Blueprint target; versioned contract required |
| MC-02 | Chain observers | NOT STARTED | No VOIN L1-integrated observer service evidenced |
| MC-03 | Message format | DESIGN | Requirements documented; exact canonical message RFC required |
| MC-04 | Proof verification | NOT STARTED | No production proof verifier evidenced |
| MC-05 | Relayer coordination | NOT STARTED | No integrated relayer service evidenced |
| MC-06 | Bridge state | NOT STARTED | No complete bridge state machine evidenced |
| MC-07 | Asset controls | NOT STARTED | No value-bearing bridge authorized |
| MC-08 | Bridge API/SDK | NOT STARTED | No integrated API/SDK evidenced |

## EC — Wallet and ecosystem

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| EC-01 | Address/account library | DESIGN | Address derivation not frozen |
| EC-02 | Wallet core | DESIGN | Existing EVM wallet/presale integration is separate; Rust L1 wallet not evidenced |
| EC-03 | Key custody/recovery | DESIGN | Key lifecycle architecture; production custody/recovery not evidenced |
| EC-04 | CLI | NOT STARTED | Rust L1 CLI not evidenced |
| EC-05 | SDK | NOT STARTED | Stable Rust L1 SDK not evidenced |
| EC-06 | RPC | IN PROGRESS | Transport-neutral Rust L1 admission boundary decodes strict signed requests and verifies caller-supplied account policy; HTTP/gRPC transport, mempool, authenticated consensus policy source and end-to-end integration remain open |
| EC-07 | Indexer | NOT STARTED | Rebuildable Rust L1 indexer not evidenced |
| EC-08 | Explorer | DESIGN | Existing browser explorer is legacy/supporting UI; canonical L1 integration not verified |
| EC-09 | Developer portal | DESIGN | Documentation exists; complete developer portal not evidenced |
| EC-10 | Monitoring | DESIGN | CI and basic service configuration exist; validator/AI/bridge operations monitoring incomplete |

## OPS and FUTURE

| ID | Module | Initial status | Evidence / next acceptance work |
|---|---|---|---|
| OPS-01 | Governance | DESIGN | Repository governance exists; on-chain protocol governance not complete |
| OPS-02 | Release engineering | IN PROGRESS | CI workflows exist; reproducible release provenance and full policy needed |
| OPS-03 | Configuration/secrets | IN PROGRESS | Existing gateway configuration; ecosystem-wide secret/config audit open |
| OPS-04 | Dependency security | IN PROGRESS | Lockfiles and CI exist; comprehensive advisory/SBOM review open |
| OPS-05 | Incident response | DESIGN | Blueprint requirements; complete operational runbooks and drills required |
| OPS-06 | Documentation | IN PROGRESS | Blueprint, RFC and audits exist; keep synchronized with implementation |
| OPS-07 | Test infrastructure | IN PROGRESS | Rust/Python/Worker workflows plus in-process validator partition/delayed-message/equivocation and multi-node crash-boundary recovery tests exist. Four independent validator OS processes are launched in CI and establish a fully authenticated mTLS mesh; the four-process CI harness currently validates mTLS mesh only, not consensus agreement; multi-process BFT vote/QC/commit tests, fuzz/property/model-based schedules, broader storage fault injection, soak/load and differential suites remain incomplete |
| FUT-01 | Communication/session trust | DESIGN | Application integration concept only; media transport remains off-chain |
| FUT-02 | Connected-device identity | DESIGN | Application integration concept only |
| FUT-03 | Creator/content rights | DESIGN | Application integration concept only |
| FUT-04 | XR/spatial session trust | DESIGN | Application integration concept only |

## Progress update rules

1. Never upgrade status based only on a directory, interface stub, mock, or successful compile.
2. IMPLEMENTED requires meaningful behavior plus module-level tests.
3. INTEGRATED requires contract and end-to-end evidence across dependent modules.
4. REVIEW REQUIRED applies when implementation exists but independent/security review remains.
5. APPROVED FOR RELEASE requires all applicable technical, security, operational and explicit release gates.
6. Update this file in the same milestone as code/documentation changes; include commit references and test evidence in a dated progress log.
7. Do not remove or downgrade findings without evidence and review.
