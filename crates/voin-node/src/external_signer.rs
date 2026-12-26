//! Adapter for HSM and remote validator signing services.
//!
//! Vendor-specific PKCS#11, cloud KMS, or remote-signer clients implement
//! ExternalValidatorSigner. This adapter binds the configured key handle and
//! algorithm to the active validator public-key registry and verifies received
//! signatures locally before accepting them.

use std::{collections::BTreeMap, sync::Arc};

use k256::ecdsa::{signature::Verifier as EcdsaVerifier, Signature as EcdsaSignature, VerifyingKey as EcdsaVerifyingKey};
use ml_dsa::{
    signature::Verifier as MlDsaVerifier,
    KeyInit, MlDsa65, Signature as MlDsaSignature, VerifyingKey as MlDsaVerifyingKey,
};
use crate::{
    software_key_store::{ExternalValidatorSigner, ValidatorPublicKey},
    validator_keys::{ValidatorKeyError, ValidatorKeyProvider, ValidatorSignatureAlgorithm},
};

pub struct ExternalSignerKeyProvider<S: ExternalValidatorSigner> {
    validator_id: String,
    key_id: String,
    active_algorithm: ValidatorSignatureAlgorithm,
    signer: Arc<S>,
    registry: BTreeMap<String, ValidatorPublicKey>,
}

impl<S: ExternalValidatorSigner> ExternalSignerKeyProvider<S> {
    pub fn new(
        validator_id: impl Into<String>,
        key_id: impl Into<String>,
        active_algorithm: ValidatorSignatureAlgorithm,
        signer: Arc<S>,
        registry: BTreeMap<String, ValidatorPublicKey>,
    ) -> Result<Self, ExternalSignerAdapterError> {
        let validator_id = validator_id.into();
        let key_id = key_id.into();
        if validator_id.trim().is_empty() || key_id.trim().is_empty()
            || signer.key_algorithm(&key_id) != Some(active_algorithm) {
            return Err(ExternalSignerAdapterError::InvalidKeyHandle);
        }
        if registry.get(&validator_id).is_none_or(|entry| entry.algorithm != active_algorithm) {
            return Err(ExternalSignerAdapterError::RegistryMismatch);
        }
        Ok(Self { validator_id, key_id, active_algorithm, signer, registry })
    }
}

impl<S: ExternalValidatorSigner> ValidatorKeyProvider for ExternalSignerKeyProvider<S> {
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
        let signature = self.signer.sign(&self.key_id, algorithm, message)
            .map_err(ValidatorKeyError::Signing)?;
        if signature.is_empty() {
            return Err(ValidatorKeyError::Signing("external signer returned an empty signature".into()));
        }
        Ok(signature)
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

#[derive(Debug, thiserror::Error)]
pub enum ExternalSignerAdapterError {
    #[error("external signer key handle is missing or has a different algorithm")]
    InvalidKeyHandle,
    #[error("external signer key does not match the active validator public-key registry")]
    RegistryMismatch,
}
