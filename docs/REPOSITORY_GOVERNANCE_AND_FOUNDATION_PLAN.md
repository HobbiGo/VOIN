# VOIN Repository Governance and Foundation-First Execution Plan

**Status:** Active engineering policy  
**Applies to:** `main`, all existing repository files, and future modules  
**Authority:** README.md + VOIN Master Technical Blueprint v1.0 + accepted protocol RFCs

## 1. Purpose

This document turns the README roadmap into an actionable repository-wide policy. Its purpose is to keep the repository coherent while the VOIN Layer-1 foundation is designed, implemented, tested, and independently reviewed.

The governing sequence is **foundation first, supporting ecosystem second**. The existence of a directory, prototype, contract, dashboard, dependency, or design document does not make that component part of the canonical Layer-1 implementation.

## 2. Source-of-truth hierarchy

When documents or code appear to conflict, use this order:

1. An accepted and explicitly versioned protocol RFC for the exact protocol subject it governs.
2. This repository's README for project direction, active milestone, delivery order, and current status.
3. VOIN Master Technical Blueprint for ecosystem architecture, module boundaries, and long-term capabilities.
4. Milestone-specific design and implementation documents.
5. Source code and tests as evidence of what is actually implemented.

A draft RFC is not a frozen protocol. A roadmap item is not an implemented feature. If a conflict is found, record it and resolve it through a reviewed documentation/RFC change; do not silently choose whichever file is easiest to edit.

## 3. Canonical Layer-1 boundary

The Rust workspace is the canonical implementation path for VOIN Layer-1. Its current crates are:

- `voin-core`: protocol data types, canonical encoding, hashes, and validation primitives.
- `voin-consensus`: consensus state machine and validator protocol.
- `voin-node`: node lifecycle and durable ledger storage.

Only code that participates in deterministic protocol validation, state transition, consensus, or canonical node operation belongs inside the Layer-1 trust boundary.

The following remain separate systems unless an accepted RFC and architecture decision explicitly changes the boundary:

- Python gateway and compatibility services;
- Solidity/EVM token and presale contracts;
- web dashboard, explorer UI, and static assets;
- wallet, SDK, indexer, explorer, and RPC gateway;
- AI job services, model hosting, compute providers, and agents;
- bridge relayers and external-chain adapters;
- real-time voice/video, XR, spatial media, and connected-device services.

These systems may integrate through documented, versioned interfaces. They must not bypass Layer-1 validation, hold hidden consensus authority, or make consensus depend on remote AI, media, indexer, or bridge services.

## 4. Foundation-first delivery gates

### Gate A — Protocol specification

Complete Order 1 before changing consensus-critical wire behavior:

- resolve RFC 0001 decisions D1–D9;
- specify exact field layouts, limits, invalid-input behavior, domain separation, versioning, and activation;
- define transaction/action schemas and state commitments;
- commit language-neutral golden vectors;
- verify vectors in Rust and an independent conformance implementation.

### Gate B — Cryptographic foundation

Complete Order 2 with audited standards and libraries, explicit suite identifiers, strict verifier interfaces, key lifecycle rules, downgrade resistance, and negative/interoperability tests. Evaluate post-quantum migration using standardized algorithms. Dependency presence is not evidence of security or interoperability.

### Gate C — Deterministic core

Complete Order 3: account, transaction, block, receipt, error, validation, resource accounting, and deterministic state transition. Include property, fuzz, boundary, replay, and regression tests.

### Gate D — Durable node

Complete Order 4: full block bodies and state, checksummed records, atomic commit, crash recovery, snapshots, corruption handling, and restore tests. A journal containing block references alone is not a complete ledger store.

### Gate E — Consensus safety

Complete Order 5: proposal validation, leader/round behavior, authenticated votes, locks, quorum/commit rules, validator-set transitions, restart safety, and adversarial multi-node testing. Do not claim BFT safety without a documented protocol and evidence.

### Gate F — Validator networking and operations

Complete Order 6: authenticated P2P identity and transport, peer discovery, bounded gossip, synchronization, rate limits, observability, configuration, and operational recovery. Test independent processes and network faults.

### Gate G — Execution and node interfaces

Complete Order 7: deterministic execution, metering, receipts, versioned RPC, compatibility rules, and end-to-end tests. Public APIs must not become an alternate authority for consensus state.

### Gate H — Private testnet and independent review

Complete Order 8: multi-process validator testnet, deterministic replay, load/soak, partitions, restarts, fault injection, threat modeling, external protocol/cryptographic review, and remediation tracking.

### Gate I — Foundation readiness decision

After Gates A–H, perform a formal foundation readiness review. This is a decision gate, not automatic authorization for mainnet. Require all acceptance evidence, no unresolved critical/high security findings, reproducible builds, operational runbooks, key recovery, monitoring, governance, incident response, and explicit release approval.

**No supporting ecosystem is promoted to production before Gate I passes.** Research and interface design may proceed earlier only when isolated from consensus-critical implementation and clearly labelled non-production.

## 5. Supporting ecosystem sequence — only after foundation gate

After Gate I, build the supporting systems in separately scoped and reviewed milestones:

1. Wallet, key management UX, SDK, CLI, and account recovery.
2. RPC gateway, indexer, block explorer, monitoring, and developer documentation.
3. Token and smart-contract execution/tooling, with its own runtime and security model.
4. VOIN Adaptive Cryptography, VOIN Proof Framework, VOIN Hybrid Identity, VOIN Secure Migration, and VOIN Verifiable Compute integrations.
5. AI Network: provider registry, job scheduler, isolated execution, verification policies, metering, and settlement.
6. Multi-chain interoperability: observation first, proof verification, then separately reviewed and capped value-transfer functionality if approved.
7. Application integrations: identity-bound communication, payments, connected devices, creator services, and AR/VR/XR or future spatial-presence applications.

Large media, raw video, continuous sensor streams, and AI workloads remain off-chain. VOIN Layer-1 is the trust, identity, authorization, verification, and settlement plane—not a media transport or general-purpose AI compute plane.

## 6. Five approved VOIN innovation capabilities

The architecture must preserve the following as first-class design targets:

- **VOIN Adaptive Cryptography:** deterministic, policy-controlled selection of approved cryptographic suites with downgrade resistance.
- **VOIN Proof Framework:** versioned proof-system registry, statement/public-input binding, verifier policy, resource limits, and explicit soundness assumptions.
- **VOIN Hybrid Identity:** multiple approved key types and signature suites, with purpose, threshold, rotation, revocation, and recovery rules.
- **VOIN Secure Migration:** proof of old-identity control where available, destination authorization, migration nonce/state, replay protection, recovery, and dispute handling.
- **VOIN Verifiable Compute:** workload-specific verification through proofs, deterministic replay, redundant execution, challenge sampling, or explicitly trusted evidence.

These are approved architectural directions, not claims that the code currently implements them. Foundational signature, hash, and proof mathematics must rely on mature reviewed standards unless original primitives pass substantial independent cryptanalysis and expert review.

## 7. Repository file classification

Every existing and future file should be classified by actual role:

- **Canonical protocol:** RFCs, wire formats, consensus rules, canonical vectors.
- **Active Rust L1:** code and tests in the canonical Rust workspace.
- **Security and operations:** threat models, key lifecycle, release gates, runbooks.
- **Supporting services:** wallet, RPC, indexer, explorer, AI, bridge, SDK.
- **Separate EVM subsystem:** Solidity contracts and their deployment/test tooling.
- **Legacy/compatibility:** retained code that is not the canonical L1.
- **Research/proposal:** unimplemented designs and future modules.

A file must not be moved, renamed, or deleted solely because its directory looks old or its technology is not the chosen L1 language. Before retirement, identify references, callers, deployment use, tests, secrets/configuration dependencies, data migrations, and a rollback/recovery path.

## 8. Rules for repository-wide improvements

1. Inspect the current file and its callers before editing.
2. Make one milestone-scoped change at a time; avoid unrelated cleanup bundled with protocol work.
3. Prefer small, reviewable commits with a clear purpose.
4. Preserve existing behavior unless a documented migration or removal decision authorizes a change.
5. Add or update tests with code changes; update vectors whenever canonical bytes change.
6. Never store private keys, seed phrases, credentials, or production secrets in source control or CI logs.
7. Keep dependencies minimal, pinned/reviewed where appropriate, and auditable.
8. Mark proposals, prototypes, implemented features, and audited features distinctly.
9. Run formatting, lint, tests, and relevant CI for every affected subsystem.
10. Record failures honestly; do not call a change complete while required checks are pending or failing.
11. Do not deploy contracts, launch public validators, move funds, or enable value-bearing bridges as part of ordinary repository cleanup.
12. Do not mass-delete files. Retire them only after dependency and operational review.

## 9. Definition of done

A repository improvement is complete only when:

- its scope and milestone are identified;
- the architecture and trust boundary are documented;
- code and tests agree with the documented behavior;
- compatibility and migration effects are reviewed;
- relevant formatting, lint, test, and CI checks pass;
- documentation reflects actual implementation status;
- no unrelated files or workflows were silently broken.

A foundation milestone additionally requires its explicit acceptance criteria and prerequisites to be met. Passing compilation alone is not sufficient.

## 10. Current status

At policy adoption:

- Order 0 baseline audit has been performed as an initial review, but a full file-by-file inventory and dependency/retirement audit remains ongoing.
- Order 1 RFC 0001 is Draft 0.1 and is **not frozen**; D1–D9 and conformance vectors remain open.
- Rust Layer-1 is development-only and is **not production-ready**.
- The five innovation capabilities and future application domains are architecture targets, not implemented production services.

The active task remains Order 1. Do not start downstream implementation until its prerequisites and acceptance criteria are satisfied.

---
End of VOIN Repository Governance and Foundation-First Execution Plan.
