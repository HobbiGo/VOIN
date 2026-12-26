# VOIN Implementation Progress — 2026-12-26 (10)

## Scope

Continue the persistent Rust validator executable, bind mutual-TLS transport identities to the active validator set, and establish four independent validator processes for an isolated development mesh.

## Implemented in `feat/persistent-validator-runtime-v1`

- `ValidatorRuntimeConfig` now requires a unique SHA-256 fingerprint for every validator's leaf TLS certificate, checks the local certificate against the local validator ID, and requires one configured endpoint for each other validator.
- `TlsPeerStream` exposes the authenticated peer certificate DER after mutual TLS, alongside the TLS exporter channel binding.
- `ValidatorDaemon` opens and holds exclusive persistent safety, evidence and ledger stores; starts a mutual-TLS listener; authenticates peer certificate fingerprints against the active validator set; checks chain/protocol/validator identity and TLS exporter equality in the peer hello; and forms a deterministic full mesh (only the lexicographically lower ID dials).
- `voin-validator` supports `--check-config` and `--serve`.
- Disposable PKI/config generation and four-process launch scripts were added under `scripts/devnet/`. Private keys are generated locally with short validity and are not committed.
- Rust CI now builds the validator executable and launches four separate OS processes. The harness waits for every node to authenticate all three peers.

## Evidence

- Four-process mTLS mesh code and CI integration: commit `51ded5249733b839770386ffd19346c8d9a63e77`.
- Rust L1 push workflow for `51ded52`: success. It passed formatting, Clippy with `-D warnings`, workspace tests, executable build, and the four-process mTLS mesh harness. Job log contains: `PASS: four independent validator processes mutually authenticated all three peers.`
- The disposable CA generator was hardened to explicitly mark the generated root as CA: commit `3a688c1308d0d6611864937efd7844ccdcd8a81f`. All three PR workflows for this follow-up commit passed: VOIN Rust L1, VOIN Automated Tests and VOIN Solidity CI. The Rust L1 workflow includes the real four-process mesh harness.
- Pull Request #21 remains draft; no merge to `main`.

## Explicit limitations

This milestone is a real four-process authenticated transport mesh, not yet a functioning BFT consensus network:

- Consensus messages are deliberately not processed by the daemon.
- No production validator vote signer or key custody/provider is integrated.
- RFC 0001 canonical wire/signing bytes and RFC 0002 consensus decisions remain drafts.
- The TLS certificate pinning and exporter-bound peer hello authenticate transport peers, but there is not yet a separate VOIN application-signature transcript.
- No persistent peer sequence/replay database, sync protocol, bounded message queues, peer rate limiting, reconnect jitter, health RPC or service supervisor is complete.
- Four processes currently run on one CI host with separate OS processes, certificates, ports and data directories. This is not four independently hosted machines and does not constitute a public testnet.
- No production/mainnet activation or public testnet authorization is implied.

## Next work

1. Add reviewed VOIN validator key-provider interfaces and canonical BFT vote/proposal/certificate signing bytes only after protocol RFC decisions are resolved.
2. Implement and test production-compatible BFT message verification and consensus event processing over the authenticated TLS sessions.
3. Add peer lifecycle, persistent replay protection, bounded queues, rate limits, sync and health/metrics.
4. Extend the harness to four independent containers/hosts and inject partition, delay, reconnect and process-crash schedules.
5. Only after those pass, prepare a private isolated testnet with explicit operator and security review gates.
