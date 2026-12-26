# VOIN BFT Signing Encoding and Key Provider — Draft v0.1

Status: implementation candidate for review. Not protocol-frozen and not authorized for production consensus.

## 1. Scope

This draft defines deterministic, domain-separated signing messages for BFT votes (prevote and precommit), BFT proposals, round-change messages, and canonical commitments to quorum certificates and round-change certificates.

It also defines the validator key-provider contract used by the node adapter. ECDSA secp256k1 and ML-DSA-65 are supported algorithm identifiers; private-key operations are delegated to an audited keystore, HSM, or remote signer.

## 2. Important QC distinction

A quorum certificate is not a single-signature object. It is a set of independently signed votes. Validators sign vote signing bytes; QC commitment bytes encode the QC context and ordered signed vote records. A QC digest is a domain-separated SHA-256 commitment to those bytes. The verifier must still validate every constituent vote and quorum power.

## 3. Candidate field encoding

All integers are unsigned big-endian fixed-width. Strings and byte arrays use a u32 big-endian byte length followed by exact bytes. Text is UTF-8. Empty block hash is the explicit nil vote representation. The candidate encoding caps each complete object at 16 MiB.

Domains:
- VOIN:BFT:VOTE:v1\0
- VOIN:BFT:PROPOSAL:v1\0
- VOIN:BFT:ROUND-CHANGE:v1\0
- VOIN:BFT:QC-COMMITMENT:v1\0
- VOIN:BFT:ROUND-CHANGE-CERT:v1\0
- QC digest domain: VOIN:BFT:QC-DIGEST:v1\0

### Vote signing bytes

Domain, chain ID (u64), height (u64), round (u32), phase (one byte: prevote=1, precommit=2), validator-set hash (length-prefixed), validator ID (length-prefixed), block hash (length-prefixed). Signature bytes are excluded.

### Proposal signing bytes

Domain, chain ID, height, round, validator-set hash, proposer ID, parent hash, block hash, block data (length-prefixed), then a presence byte and the QC digest if a valid-round QC is present. Proposal signature is excluded.

### Round-change signing bytes

Domain, chain ID, height, target round, validator-set hash, validator ID, then a presence byte and highest prevote QC digest if present. Round-change signature is excluded.

### QC and round-change certificate commitments

Certificate members must be strictly ordered by validator ID. QC commitment includes QC context and each member's vote signing bytes plus signature. Round-change certificate commitment includes certificate context and each member's round-change signing bytes plus signature. Duplicate or out-of-order members are rejected by the encoder. Commitment bytes do not replace cryptographic verification or quorum validation.

## 4. Key-provider contract

ValidatorKeyProvider exposes:
- local validator identity;
- local signing algorithm;
- algorithm registry for each validator ID;
- local signing operation;
- signature verification against the registered key for a validator ID.

ProviderBackedConsensusCrypto adapts the provider to BFT vote, proposal, and round-change verifier traits and exposes signing helpers. Algorithm selection comes from the configured validator key registry, never from an untrusted message.

No raw private key is read from validator TOML. A production backend must implement the contract using audited ECDSA and ML-DSA implementations with secure key custody, rotation, backup/recovery policy, and independent review. The test provider in unit tests uses a digest placeholder and is not cryptographic.

## 5. Open review requirements before freezing

1. Decide D1-D9 in RFC 0001 and resolve RFC 0002 consensus decisions.
2. Review field widths, max sizes, string normalization, chain/validator ID canonical forms, and nil-vote representation.
3. Decide whether signatures use raw message, prehash, or algorithm-specific standardized signing modes; document exact semantics for ECDSA and ML-DSA.
4. Define algorithm/key IDs and key-rotation/activation semantics. Current BFT structs do not carry a key ID or signature algorithm tag; this must be resolved before multi-algorithm validators are activated.
5. Publish cross-language golden vectors and independent implementations.
6. Run independent cryptographic and consensus review plus adversarial/fuzz/model-based testing.

Until these gates pass, the encoding is an implementation candidate only. Do not enable public validator voting or treat the daemon as production-ready.
