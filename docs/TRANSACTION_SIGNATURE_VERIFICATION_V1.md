# Transaction Signature Verification v1

Status: implementation prototype present on main. Not audited, not protocol-frozen, and not approved for production.

## 1. Scope

This milestone adds authenticated, versioned L1 transactions before BFT multi-validator activation. It is separate from the Python EVM presale receipt verifier.

In scope: deterministic signing bytes, explicit algorithm/key encodings, ECDSA legacy-wallet verification, standardized ML-DSA verification, account/key binding, nonce and chain-domain checks, downgrade-resistant policy, and one-time legacy-wallet migration proof.

Out of scope: private-key custody, validator vote signatures, changing historical transaction IDs, or claiming quantum resistance for ECDSA.

## 2. Canonical signing preimage

The v1 signing preimage MUST be:

    VOIN:TX-SIGN:v1\0 || chain_id_be_u64 || protocol_version_be_u16 || canonical_transaction_bytes

The canonical transaction bytes MUST be exactly the output of voin_core::canonical::encode_transaction. The chain ID MUST equal the transaction chain ID. JSON, display strings, transport field order, and signature bytes MUST NOT be signed.

The transaction ID remains the existing unsigned canonical transaction ID. Signature metadata MUST NOT be included in the transaction ID or Merkle leaf. Any preimage change requires a new signing-domain version and vectors. Unsupported versions are rejected.

## 3. Signature envelope

A signed transaction carries signing_version (u16), algorithm (closed enum), public_key_encoding (closed enum), public_key (bounded bytes), and signature (bounded bytes).

Initial algorithm identifiers:
- ECDSA_SECP256K1_SHA256_V1: legacy compatibility only; exact key and signature encoding must be fixed in implementation vectors.
- ML_DSA_65_FIPS204_V1: standardized ML-DSA-65 under FIPS 204; exact encodings follow the selected Rust implementation and standard; the selected crate warns it has not been independently audited.

Do not use the old Python dilithium-py integration as the Rust production verifier or as proof of FIPS 204 interoperability. Do not implement a home-grown signature primitive.

## 4. Verification pipeline

A node MUST reject a transaction before state execution unless all checks pass:

1. Parse with strict size limits; reject unknown algorithms, malformed encodings, trailing/ambiguous fields, and oversized keys/signatures.
2. Validate canonical transaction structure and exact chain ID.
3. Resolve the sender's authorized key record from authenticated state; a self-asserted public key is not proof of account ownership.
4. Enforce signature policy from state (algorithm, key ID, activation height, revocation status); never infer policy from the submitted signature.
5. Construct the exact v1 signing preimage.
6. Verify using the pinned implementations with strict canonical parsing; production activation additionally requires independent cryptographic audit.
7. Check nonce against account state and reject replay/duplicate transaction IDs.
8. Only then pass the transaction to deterministic state execution.

All failures are fail-closed. Invalid signatures MUST NOT consume nonce, mutate balances, or be admitted to a block. Network-facing paths MUST NOT bypass verification by calling state execution directly.

## 5. Algorithm agility and downgrade resistance

- Algorithm IDs and key encodings are protocol constants with test vectors.
- The sender's active signature policy is stored in consensus state, not selected by the transaction.
- Before migration, a legacy account may be configured for ECDSA only.
- During a defined transition window, an account may explicitly require both signatures over the same canonical preimage.
- After successful migration, the new account policy is ML-DSA-only (or a future explicitly governed policy); ECDSA alone MUST be rejected.
- Missing, malformed, or invalid required signatures are hard failures. There is no fallback from ML-DSA to ECDSA.
- Policy changes are state transitions with an activation height and cannot apply retroactively.

## 6. Legacy ECDSA wallet migration

Migration is a separate one-time state transition, not an ordinary transaction field update.

A migration request MUST bind chain ID and migration version; old account identifier and ECDSA public key/address; new ML-DSA public key and derived account identifier; unique migration nonce/ID; and exact old-to-new account binding and activation rules.

Acceptance requires:
1. The old ECDSA key proves control of the old account.
2. The new ML-DSA private key proves possession by signing the same migration challenge.
3. Both signatures verify over identical, domain-separated migration bytes.
4. The old account has not already migrated or been revoked.
5. The migration ID is unused and the state transition is atomic.
6. The resulting account/key mapping is recorded in consensus state and replay-protected.

The challenge MUST use a distinct domain, such as VOIN:WALLET-MIGRATION:v1 followed by a zero byte, and include every binding field above. Users must never disclose private keys or seed phrases. Signatures are generated locally by the wallet.

If the old ECDSA key is lost, this two-proof path cannot establish control. Any recovery mechanism requires a separately specified governance or social-recovery policy; support staff must not override key ownership.

## 7. Required tests and release gates

Before enabling this verifier on a node:
- Golden vectors for signing bytes, ECDSA, ML-DSA-65, and migration challenges.
- Valid signature and mutated-message rejection tests for each algorithm.
- Wrong-chain, wrong-domain, wrong-version, wrong-key, wrong-account, malformed/oversized key and signature tests.
- Nonce replay, duplicate transaction, revoked-key, activation-height, and downgrade tests.
- Migration tests for missing either signature, different signed challenges, reused migration ID, already-migrated account, and atomic rollback.
- Fuzzing of envelope parsing and signature decoding.
- Cross-implementation ML-DSA-65 vectors against an independently maintained implementation.
- Full workspace fmt, clippy, and test CI.
- Independent cryptographic review before public testnet activation.

No BFT multi-validator network activation until this milestone is implemented, tested, and reviewed. The current weighted-voting state machine is a development primitive; its test verifier is not production authentication.

## 8. Current implementation status

The feature branch contains ECDSA secp256k1 verification, ML-DSA-65 FIPS 204 verification, a domain-separated signing preimage, signature-policy checks, a dual-proof migration challenge verifier, and an authenticated state-execution wrapper. The account policy map is caller-supplied and is not yet committed into the canonical consensus state root. Migration verification is implemented, but durable one-time migration state and address derivation are not. These are explicit blockers, not completed production features.

The selected RustCrypto ml-dsa crate states that it has not been independently audited. Its use here is for prototype and interoperability testing only; do not enable production transactions until independent review and cross-implementation vectors pass.

## 9. Remaining implementation sequence

1. Freeze this specification and add golden signing/migration vectors.
2. Add strict signature envelope and signing-preimage code to voin-core.
3. Add ECDSA verification behind a verifier trait using a maintained Rust implementation.
4. Add ML-DSA-65 verification behind the same interface after dependency, API, encoding, and interoperability review.
5. Add account key-policy state and enforce verification before state execution.
6. Add one-time dual-proof wallet migration state transition.
7. Run adversarial tests and external review; only then design BFT vote-signature integration.
