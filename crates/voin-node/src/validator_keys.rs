//! Validator key-provider contract and adapters for BFT signing/verification.
//!
//! The provider abstracts private-key custody. A production implementation
//! delegates ECDSA secp256k1 and ML-DSA-65 to an audited keystore, HSM, or remote
//! signer. This module never loads raw private keys from validator TOML.

use std::sync::Arc;
use thiserror::Error;
use voin_consensus::{
    signing::{proposal_signing_bytes, round_change_signing_bytes, vote_signing_bytes, ConsensusEncodingError},
    BftProposal, BftProposalVerifier, BftVote, BftVoteVerifier, RoundChange, RoundChangeVerifier,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidatorSignatureAlgorithm {
    EcdsaSecp256k1Sha256V1,
    MlDsa65Fips204V1,
}

#[derive(Debug, Error)]
pub enum ValidatorKeyError {
    #[error("validator key provider does not have the requested local key")]
    MissingLocalKey,
    #[error("validator key provider has no registered public key for validator")]
    MissingValidatorKey,
    #[error("validator key provider does not support the requested signature algorithm")]
    UnsupportedAlgorithm,
    #[error("validator signing operation failed: {0}")]
    Signing(String),
    #[error("consensus signing encoding failed: {0}")]
    Encoding(#[from] ConsensusEncodingError),
}

/// Implement this with an audited ECDSA/ML-DSA software keystore, HSM, or
/// remote signer. Algorithm selection must come from the active validator
/// key registry, never from an untrusted network message.
pub trait ValidatorKeyProvider: Send + Sync {
    fn local_validator_id(&self) -> &str;
    fn local_algorithm(&self) -> ValidatorSignatureAlgorithm;
    fn algorithm_for_validator(&self, validator_id: &str) -> Option<ValidatorSignatureAlgorithm>;
    fn sign_local(&self, algorithm: ValidatorSignatureAlgorithm, message: &[u8])
        -> Result<Vec<u8>, ValidatorKeyError>;
    fn verify_validator(&self, validator_id: &str, algorithm: ValidatorSignatureAlgorithm,
        message: &[u8], signature: &[u8]) -> bool;
}

pub struct ProviderBackedConsensusCrypto<K: ValidatorKeyProvider> {
    provider: Arc<K>,
}

impl<K: ValidatorKeyProvider> Clone for ProviderBackedConsensusCrypto<K> {
    fn clone(&self) -> Self { Self { provider: Arc::clone(&self.provider) } }
}

impl<K: ValidatorKeyProvider> ProviderBackedConsensusCrypto<K> {
    pub fn new(provider: Arc<K>) -> Result<Self, ValidatorKeyError> {
        if provider.local_validator_id().trim().is_empty() {
            return Err(ValidatorKeyError::MissingLocalKey);
        }
        Ok(Self { provider })
    }

    pub fn provider(&self) -> &K { &self.provider }
    pub fn provider_arc(&self) -> Arc<K> { Arc::clone(&self.provider) }

    pub fn sign_vote(&self, mut vote: BftVote) -> Result<BftVote, ValidatorKeyError> {
        if vote.validator_id != self.provider.local_validator_id() {
            return Err(ValidatorKeyError::MissingLocalKey);
        }
        let bytes = vote_signing_bytes(&vote)?;
        vote.signature = self.provider.sign_local(self.provider.local_algorithm(), &bytes)?;
        if vote.signature.is_empty() {
            return Err(ValidatorKeyError::Signing("provider returned an empty signature".into()));
        }
        Ok(vote)
    }

    pub fn sign_proposal(&self, mut proposal: BftProposal) -> Result<BftProposal, ValidatorKeyError> {
        if proposal.proposer_id != self.provider.local_validator_id() {
            return Err(ValidatorKeyError::MissingLocalKey);
        }
        let bytes = proposal_signing_bytes(&proposal)?;
        proposal.signature = self.provider.sign_local(self.provider.local_algorithm(), &bytes)?;
        if proposal.signature.is_empty() {
            return Err(ValidatorKeyError::Signing("provider returned an empty signature".into()));
        }
        Ok(proposal)
    }

    pub fn sign_round_change(&self, mut message: RoundChange) -> Result<RoundChange, ValidatorKeyError> {
        if message.validator_id != self.provider.local_validator_id() {
            return Err(ValidatorKeyError::MissingLocalKey);
        }
        let bytes = round_change_signing_bytes(&message)?;
        message.signature = self.provider.sign_local(self.provider.local_algorithm(), &bytes)?;
        if message.signature.is_empty() {
            return Err(ValidatorKeyError::Signing("provider returned an empty signature".into()));
        }
        Ok(message)
    }

    fn verify_for(&self, validator_id: &str,
        message: Result<Vec<u8>, ConsensusEncodingError>, signature: &[u8]) -> bool {
        let Some(algorithm) = self.provider.algorithm_for_validator(validator_id) else { return false; };
        let Ok(message) = message else { return false; };
        self.provider.verify_validator(validator_id, algorithm, &message, signature)
    }
}

impl<K: ValidatorKeyProvider> BftVoteVerifier for ProviderBackedConsensusCrypto<K> {
    fn verify(&self, vote: &BftVote) -> bool {
        self.verify_for(&vote.validator_id, vote_signing_bytes(vote), &vote.signature)
    }
}
impl<K: ValidatorKeyProvider> BftProposalVerifier for ProviderBackedConsensusCrypto<K> {
    fn verify(&self, proposal: &BftProposal) -> bool {
        self.verify_for(&proposal.proposer_id, proposal_signing_bytes(proposal), &proposal.signature)
    }
}
impl<K: ValidatorKeyProvider> RoundChangeVerifier for ProviderBackedConsensusCrypto<K> {
    fn verify(&self, message: &RoundChange) -> bool {
        self.verify_for(&message.validator_id, round_change_signing_bytes(message), &message.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use voin_consensus::VotePhase;

    struct TestKeyProvider;
    impl ValidatorKeyProvider for TestKeyProvider {
        fn local_validator_id(&self) -> &str { "validator-1" }
        fn local_algorithm(&self) -> ValidatorSignatureAlgorithm {
            ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1
        }
        fn algorithm_for_validator(&self, id: &str) -> Option<ValidatorSignatureAlgorithm> {
            id.starts_with("validator-").then_some(ValidatorSignatureAlgorithm::EcdsaSecp256k1Sha256V1)
        }
        fn sign_local(&self, algorithm: ValidatorSignatureAlgorithm, message: &[u8])
            -> Result<Vec<u8>, ValidatorKeyError> {
            if algorithm != self.local_algorithm() { return Err(ValidatorKeyError::UnsupportedAlgorithm); }
            Ok(Sha256::digest(message).to_vec())
        }
        fn verify_validator(&self, id: &str, algorithm: ValidatorSignatureAlgorithm,
            message: &[u8], signature: &[u8]) -> bool {
            self.algorithm_for_validator(id) == Some(algorithm)
                && Sha256::digest(message).as_slice() == signature
        }
    }

    #[test]
    fn provider_adapter_signs_and_verifies_vote_with_domain_separated_bytes() {
        let crypto = ProviderBackedConsensusCrypto::new(Arc::new(TestKeyProvider)).unwrap();
        let vote = BftVote {
            chain_id: 71001, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-v1".into(), validator_id: "validator-1".into(),
            block_hash: "block-1".into(), signature: vec![],
        };
        let signed = crypto.sign_vote(vote).unwrap();
        assert!(BftVoteVerifier::verify(&crypto, &signed));
        let mut tampered = signed;
        tampered.block_hash = "other-block".into();
        assert!(!BftVoteVerifier::verify(&crypto, &tampered));
    }

    #[test]
    fn provider_adapter_rejects_unregistered_validator_key() {
        let crypto = ProviderBackedConsensusCrypto::new(Arc::new(TestKeyProvider)).unwrap();
        let vote = BftVote {
            chain_id: 71001, height: 1, round: 0, phase: VotePhase::Prevote,
            validator_set_hash: "set-v1".into(), validator_id: "unknown".into(),
            block_hash: "block-1".into(), signature: vec![1],
        };
        assert!(!BftVoteVerifier::verify(&crypto, &vote));
    }
}
