//! Development software signing backend for validator consensus.
//!
//! This backend keeps secret keys in process memory only. It deliberately does
//! not implement encrypted-at-rest key storage and is not approved for
//! production: the upstream RustCrypto ml-dsa crate explicitly states that it
//! has not been independently audited. Use an independently assessed HSM or
//! remote signer for production until the selected crypto module and custody
//! design complete review.

use std::collections::BTreeMap;

use k256::ecdsa::{
    signature::{Signer as EcdsaSigner, Verifier as EcdsaVerifier},
    Signature as EcdsaSignature, SigningKey as EcdsaSigningKey,
    VerifyingKey as EcdsaVerifyingKey,
};
use ml_dsa::{
    signature::{SignatureEncoding, Signer as MlDsaSigner, Verifier as MlDsaVerifier},
    KeyExport, KeyInit, Keypair, MlDsa65, Signature as MlDsaSignature,
    SigningKey as MlDsaSigningKey, VerifyingKey as MlDsaVerifyingKey,
};
use thiserror::Error;

use crate::validator_keys::{ValidatorKeyError, ValidatorKeyProvider, ValidatorSignatureAlgorithm};

#[derive(Debug, Clone)]
pub struct ValidatorPublicKey {
    pub algorithm: ValidatorSignatureAlgorithm,
    pub bytes: Vec<u8>,
}

/// In-memory-only software provider. Secret material is supplied by the
/// embedding process (e.g. a protected secret manager); it is never read from
/// TOML, logged, serialized, or written by this type.
pub struct InMemorySoftwareValidatorKeyProvider {
    validator_id: String,
    active_algorithm: ValidatorSignatureAlgorithm,
    ecdsa: Option<EcdsaSigningKey>,
    mldsa65: Option<MlDsaSigningKey<MlDsa65>>,
    registry: BTreeMap<String, ValidatorPublicKey>,
}

impl InMemorySoftwareValidatorKeyProvider {
    pub fn new(
        validator_id: impl Into<String>,
        active_algorithm: ValidatorSignatureAlgorithm,
        ecdsa_secret: Option<&[u8]>,
        mldsa65_seed: Option<&[u8]>,
        registry: BTreeMap<String, ValidatorPublicKey>,
    ) -> Result<Self, SoftwareKeyStoreError> {
        let validator_id = validator_id.into();
        if validator_id.trim().is_empty() || !registry.contains_key(&validator_id) {
            return Err(SoftwareKeyStoreError::InvalidLocalIdentity);
        }
        let ecdsa = ecdsa_secret.map(EcdsaSigningKey::from_slice)
            .transpose().map_err(|_| SoftwareKeyStoreError::InvalidEcdsaSecret)?;
        let mldsa65 = mldsa65_seed.map(MlDsaSigningKey::<MlDsa65>::new_from_slice)
            .transpose().map_err(|_| SoftwareKeyStoreError::InvalidMlDsaSeed)?;
        let local = registry.get(&validator_id).ok_or(SoftwareKeyStoreError::InvalidLocalIdentity)?;
        match active_algorithm {
            ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1 => {
                let key = ecdsa.as_ref().ok_or(SoftwareKeyStoreError::MissingActiveSecret)?;
                let public = key.verifying_key().to_encoded_point(true);
                if local.algorithm != active_algorithm || local.bytes != public.as_bytes() {
                    return Err(SoftwareKeyStoreError::LocalPublicKeyMismatch);
                }
            }
            ValidatorSignatureAlgorithm::MlDsa65Fips204V1 => {
                let key = mldsa65.as_ref().ok_or(SoftwareKeyStoreError::MissingActiveSecret)?;
                let public = key.verifying_key().to_bytes();
                if local.algorithm != active_algorithm || local.bytes != public.as_slice() {
                    return Err(SoftwareKeyStoreError::LocalPublicKeyMismatch);
                }
            }
        }
        Ok(Self { validator_id, active_algorithm, ecdsa, mldsa65, registry })
    }
}

impl ValidatorKeyProvider for InMemorySoftwareValidatorKeyProvider {
    fn local_validator_id(&self) -> &str { &self.validator_id }

    fn local_algorithm(&self) -> ValidatorSignatureAlgorithm { self.active_algorithm }

    fn algorithm_for_validator(&self, validator_id: &str) -> Option<ValidatorSignatureAlgorithm> {
        self.registry.get(validator_id).map(|entry| entry.algorithm)
    }

    fn sign_local(
        &self,
        algorithm: ValidatorSignatureAlgorithm,
        message: &[u8],
    ) -> Result<Vec<u8>, ValidatorKeyError> {
        if algorithm != self.active_algorithm {
            return Err(ValidatorKeyError::UnsupportedAlgorithm);
        }
        match algorithm {
            ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1 => {
                let key = self.ecdsa.as_ref().ok_or(ValidatorKeyError::MissingLocalKey)?;
                let signature: EcdsaSignature = key.sign(message);
                Ok(signature.to_bytes().to_vec())
            }
            ValidatorSignatureAlgorithm::MlDsa65Fips204V1 => {
                let key = self.mldsa65.as_ref().ok_or(ValidatorKeyError::MissingLocalKey)?;
                let signature: MlDsaSignature<MlDsa65> = key.sign(message);
                Ok(signature.to_bytes().as_slice().to_vec())
            }
        }
    }

    fn verify_validator(
        &self,
        validator_id: &str,
        algorithm: ValidatorSignatureAlgorithm,
        message: &[u8],
        signature: &[u8],
    ) -> bool {
        let Some(entry) = self.registry.get(validator_id) else { return false; };
        if entry.algorithm != algorithm { return false; }
        match algorithm {
            ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1 => {
                let Ok(key) = EcdsaVerifyingKey::from_sec1_bytes(&entry.bytes) else { return false; };
                let Ok(sig) = EcdsaSignature::from_slice(signature) else { return false; };
                key.verify(message, &sig).is_ok()
            }
            ValidatorSignatureAlgorithm::MlDsa65Fips204V1 => {
                let Ok(key) = MlDsaVerifyingKey::<MlDsa65>::new_from_slice(&entry.bytes) else { return false; };
                let Ok(sig) = MlDsaSignature::<MlDsa65>::try_from(signature) else { return false; };
                key.verify(message, &sig).is_ok()
            }
        }
    }
}

/// HSM and remote signer implementations plug into this narrow interface.
/// The caller must authenticate the device/service identity and bind each key
/// handle to the validator-set public-key registry before enabling signing.
pub trait ExternalValidatorSigner: Send + Sync {
    fn key_algorithm(&self, key_id: &str) -> Option<ValidatorSignatureAlgorithm>;
    fn sign(&self, key_id: &str, algorithm: ValidatorSignatureAlgorithm, message: &[u8])
        -> Result<Vec<u8>, String>;
}

#[derive(Debug, Error)]
pub enum SoftwareKeyStoreError {
    #[error("local validator identity is missing from the trusted key registry")]
    InvalidLocalIdentity,
    #[error("ECDSA private key encoding is invalid")]
    InvalidEcdsaSecret,
    #[error("ML-DSA-65 seed must be a valid FIPS 204 32-byte seed")]
    InvalidMlDsaSeed,
    #[error("active algorithm has no corresponding local secret")]
    MissingActiveSecret,
    #[error("local secret does not derive the registered public key")]
    LocalPublicKeyMismatch,
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::ecdsa::SigningKey;
    use ml_dsa::{KeyExport, KeyInit, MlDsa65, SigningKey as MlDsaSigningKey};

    #[test]
    fn ecdsa_software_provider_signs_and_verifies_registered_key() {
        let secret = [7u8; 32];
        let key = SigningKey::from_slice(&secret).unwrap();
        let public = key.verifying_key().to_encoded_point(true).as_bytes().to_vec();
        let mut registry = BTreeMap::new();
        registry.insert("validator-1".into(), ValidatorPublicKey {
            algorithm: ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1, bytes: public,
        });
        let provider = InMemorySoftwareValidatorKeyProvider::new(
            "validator-1", ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1,
            Some(&secret), None, registry,
        ).unwrap();
        let signature = provider.sign_local(provider.local_algorithm(), b"voin-consensus-test").unwrap();
        assert!(provider.verify_validator("validator-1", provider.local_algorithm(), b"voin-consensus-test", &signature));
        assert!(!provider.verify_validator("validator-1", provider.local_algorithm(), b"tampered", &signature));
    }

    #[test]
    fn mldsa65_software_provider_signs_and_verifies_registered_key() {
        let seed = [9u8; 32];
        let key = MlDsaSigningKey::<MlDsa65>::new_from_slice(&seed).unwrap();
        let public = key.verifying_key().to_bytes().as_slice().to_vec();
        let mut registry = BTreeMap::new();
        registry.insert("validator-1".into(), ValidatorPublicKey {
            algorithm: ValidatorSignatureAlgorithm::MlDsa65Fips204V1, bytes: public,
        });
        let provider = InMemorySoftwareValidatorKeyProvider::new(
            "validator-1", ValidatorSignatureAlgorithm::MlDsa65Fips204V1,
            None, Some(&seed), registry,
        ).unwrap();
        let signature = provider.sign_local(provider.local_algorithm(), b"voin-consensus-test").unwrap();
        assert!(provider.verify_validator("validator-1", provider.local_algorithm(), b"voin-consensus-test", &signature));
        assert!(!provider.verify_validator("validator-1", provider.local_algorithm(), b"tampered", &signature));
    }
}
