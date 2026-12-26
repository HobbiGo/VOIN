# VOIN Rust L1 Foundation

## Goal

Build an independent VOIN Layer 1 using design ideas from high-throughput networks such as Solana. This is an original implementation; it does not copy Solana source code, branding, or claim protocol compatibility.

## Current milestone: protocol primitives

The first Rust crate, `voin-core`, defines:
- explicit chain and protocol version identifiers;
- deterministic transaction and block-header hashing with domain separation;
- basic transaction fields and structural validation;
- block height, parent-link, timestamp, and transaction-root checks;
- unit tests for deterministic IDs and invalid input.

These primitives are not a complete blockchain. They do not provide signatures, consensus, fork choice, state execution, networking, persistence, or production RPC.

## Target architecture

1. **Protocol/core:** canonical encoding, transaction format, block format, account model, state transition rules, and versioned hashing.
2. **Consensus:** proof-of-stake validator registry, stake/delegation rules, leader schedule, Byzantine-fault-tolerant voting/finality, slashing policy, and deterministic fork choice.
3. **Execution runtime:** deterministic programs/contracts, compute metering, transaction scheduling, parallel execution only where account access sets do not conflict, and reproducible state roots.
4. **Networking:** authenticated peer identity, gossip, block/transaction propagation, peer discovery, rate limits, and denial-of-service protections.
5. **Storage:** append-only block data, recoverable state snapshots, indexes, and crash-safe writes. PostgreSQL may support gateway/indexer metadata; validator consensus state must have a dedicated durable node-storage design.
6. **Post-foundation ecosystem (gated):** HTTP/WebSocket RPC, wallet SDK, explorer/indexer, validator CLI, monitoring, AI services, and bridge adapters are built as separate supporting systems only after the L1 foundation readiness decision passes.
7. **Cryptography:** audited classical signatures initially, explicit algorithm agility, and a reviewed post-quantum migration plan using standardized ML-DSA. Hybrid signatures must have unambiguous domain separation, key formats, versioning, and test vectors.

## Deployment boundaries

- Vercel is suitable for a stateless dashboard or gateway, not a continuously running validator.
- Validators require persistent compute, stable networking, durable disks, secure key custody, monitoring, and independently operated infrastructure.
- Neon/PostgreSQL can support application metadata and indexing. It is not, by itself, a consensus engine or a replacement for validator-local ledger storage.
- Do not enable token sales or represent a test network as mainnet until independent security review and release gates pass.

## Foundation-first sequencing

Complete protocol specification, cryptography, deterministic state transition, durable storage, consensus safety, validator networking, execution/interfaces, and private testnet with independent review before promoting wallet, explorer, indexer, AI Network, bridges, or other ecosystem services to production. Research and interface specifications may be prepared earlier, but must remain isolated and non-production.

The L1 foundation readiness decision is a separate gate and does not itself authorize mainnet.

## Release gates

- deterministic state-transition and serialization test vectors;
- property, fuzz, and adversarial tests;
- multi-node local testnet with restart/recovery and partition tests;
- consensus safety/liveness tests under faulty or offline validators;
- RPC, wallet, and explorer integration tests;
- external cryptographic and protocol audit;
- staged testnet, public testnet, and only then mainnet readiness review.
