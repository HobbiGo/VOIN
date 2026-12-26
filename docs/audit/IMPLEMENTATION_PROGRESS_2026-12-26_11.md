# VOIN Implementation Progress — 2026-12-26 (11)

## Scope

Continue from the authenticated four-validator transport mesh toward a persistent BFT consensus daemon.

## Implemented on feat/persistent-validator-runtime-v1

### 1. Provisional signing encodings

Added voin-consensus signing encoders for:
- BFT vote signing bytes;
- proposal signing bytes, including the optional valid-round QC digest;
- round-change signing bytes;
- ordered QC and round-change certificate commitments;
- domain-separated QC digest.

The encoding is explicitly provisional and not frozen under RFC 0001. A QC is a collection of independently signed votes; the QC commitment is not a single validator signature.

### 2. Validator key-provider contract

Added ValidatorKeyProvider and ProviderBackedConsensusCrypto. The interface supports ECDSA secp256k1 and ML-DSA-65 algorithm selection from the trusted validator key registry, with local signing and validator-specific verification. It adapts to BftVoteVerifier, BftProposalVerifier, and RoundChangeVerifier.

The included unit-test provider is a digest placeholder, not cryptography. No concrete software/HSM/remote-signer backend is implemented yet. No raw private keys are loaded from validator TOML.

### 3. Persistent BFT coordinator

Added PersistentConsensusDriver with:
- deterministic proposer selection and local proposal signing;
- proposal validation and lock-aware local prevote;
- persist-before-sign local prevote/precommit through PersistentBftRuntime;
- weighted vote accumulation and QC generation;
- durable prevote QC/lock handling;
- precommit QC block resolution and commit through NodeLedger;
- verified round-change message collection and round-change certificate processing;
- authenticated P2P frame decoding, sequence validation and consensus message routing.

PersistentBftRuntime gained a proposal-decision entry point and verified nil-precommit QC evidence persistence.

### 4. TLS daemon integration

TlsPeerStream now supports Tokio AsyncRead/AsyncWrite splitting. ValidatorDaemon gained a separate run_with_consensus host mode that:
- accepts an injected PersistentConsensusDriver;
- authenticates the TLS certificate fingerprint against the active validator ID;
- validates the chain and TLS exporter-bound peer hello;
- reads and writes bounded P2P frames over split TLS streams;
- applies inbound per-peer sequence checks;
- broadcasts messages returned by the consensus driver to connected peers.

The existing --serve command remains transport-host mode. The CLI does not yet construct a concrete production key provider or block commit resolver; it must not be represented as an independently runnable production consensus validator.

## CI evidence

For code commit fc7ed4b16b97b28f7a3868c03c5babaae7202910:
- VOIN Rust L1 push workflow: success (format, Clippy -D warnings, workspace tests, validator executable build and four-process mTLS harness).
- VOIN Rust L1 pull-request workflow: success.
- VOIN Solidity CI pull-request workflow: success.
- VOIN Automated Tests pull-request workflow: success.

The four-process harness still tests mutual TLS mesh formation, not BFT consensus agreement.

## Remaining critical gates

1. Implement a concrete audited ECDSA and ML-DSA key-provider backend with secure custody, trusted public-key registry, key IDs, rotation and activation semantics.
2. Persist local round-change signing intent before signing; current driver verifies and collects remote round-change messages but does not yet expose a safe local timeout-signing path.
3. Build an end-to-end four-process BFT test that exercises proposal, prevote, QC, precommit, commit, partition, delayed delivery, Byzantine equivocation, restart and state convergence.
4. Add bounded queues, peer backoff/jitter, persistent peer sequence/replay state, timeouts, metrics, health RPC and process supervision.
5. Freeze RFC 0001 signing/wire format and RFC 0002 consensus decisions only after review and cross-language golden vectors.
6. Complete independent cryptographic and consensus safety review before a private testnet.

No public testnet or mainnet activation is authorized by this implementation milestone. The PR remains draft and must not be merged until the latest code checks and the remaining safety gates are reviewed.
