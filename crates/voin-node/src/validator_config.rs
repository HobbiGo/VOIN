//! Strict, versioned configuration for a persistent VOIN validator host.
//! This validates operator configuration and opens durable stores; it does not
//! enable consensus signing or claim that a production BFT service is ready.

use std::{
    collections::BTreeSet,
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use voin_consensus::{Validator, ValidatorSet};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidatorRuntimeConfig {
    pub config_version: u16,
    pub chain_id: u64,
    pub protocol_version: u16,
    pub validator_id: String,
    pub validator_set_hash: String,
    pub listen_addr: SocketAddr,
    #[serde(default)]
    pub health_listen_addr: Option<SocketAddr>,
    pub data_dir: PathBuf,
    pub genesis_hash: String,
    pub genesis_timestamp_ms: u64,
    pub fee_per_transaction: u64,
    pub max_supply: u64,
    pub initial_balances: Vec<GenesisAllocation>,
    pub validators: Vec<ValidatorConfig>,
    pub peers: Vec<PeerEndpoint>,
    pub tls: MutualTlsConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenesisAllocation {
    pub account: String,
    pub amount: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidatorConfig {
    pub id: String,
    pub voting_power: u64,
    /// Lowercase SHA-256 fingerprint of the validator leaf TLS certificate DER.
    pub tls_cert_sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerEndpoint {
    pub validator_id: String,
    pub address: SocketAddr,
    pub server_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutualTlsConfig {
    pub certificate_chain: PathBuf,
    pub private_key: PathBuf,
    pub trusted_peer_ca: PathBuf,
}

impl ValidatorRuntimeConfig {
    pub fn parse_toml(input: &str) -> Result<Self, ValidatorConfigError> {
        let config: Self = toml::from_str(input).map_err(ValidatorConfigError::Toml)?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ValidatorConfigError> {
        if self.config_version != 1 || self.protocol_version != 1 {
            return Err(ValidatorConfigError::UnsupportedVersion);
        }
        if self.chain_id == 0 || self.validator_id.trim().is_empty()
            || self.validator_set_hash.trim().is_empty() || self.genesis_hash.trim().is_empty() {
            return Err(ValidatorConfigError::MissingIdentity);
        }
        if self.max_supply == 0 || self.initial_balances.is_empty() {
            return Err(ValidatorConfigError::InvalidGenesis);
        }
        let mut accounts = BTreeSet::new();
        let mut total = 0u64;
        for allocation in &self.initial_balances {
            if allocation.account.trim().is_empty() || !accounts.insert(&allocation.account) {
                return Err(ValidatorConfigError::InvalidGenesis);
            }
            total = total.checked_add(allocation.amount)
                .ok_or(ValidatorConfigError::InvalidGenesis)?;
        }
        if total > self.max_supply {
            return Err(ValidatorConfigError::InvalidGenesis);
        }
        let mut certificate_fingerprints = BTreeSet::new();
        for validator in &self.validators {
            let decoded = hex::decode(&validator.tls_cert_sha256)
                .map_err(|_| ValidatorConfigError::InvalidCertificateFingerprint)?;
            if decoded.len() != 32 || !certificate_fingerprints.insert(validator.tls_cert_sha256.to_ascii_lowercase()) {
                return Err(ValidatorConfigError::InvalidCertificateFingerprint);
            }
        }
        let validators = ValidatorSet::new(self.validators.iter().map(|v| Validator {
            id: v.id.clone(), voting_power: v.voting_power,
        }).collect()).map_err(|_| ValidatorConfigError::InvalidValidatorSet)?;
        if validators.voting_power(&self.validator_id).is_none() {
            return Err(ValidatorConfigError::LocalValidatorNotInSet);
        }
        let mut peer_ids = BTreeSet::new();
        for peer in &self.peers {
            if peer.validator_id == self.validator_id || validators.voting_power(&peer.validator_id).is_none()
                || peer.server_name.trim().is_empty() || !peer_ids.insert(&peer.validator_id) {
                return Err(ValidatorConfigError::InvalidPeerConfiguration);
            }
        }
        if peer_ids.len() != self.validators.len().saturating_sub(1) {
            return Err(ValidatorConfigError::IncompletePeerConfiguration);
        }
        for path in [
            &self.tls.certificate_chain,
            &self.tls.private_key,
            &self.tls.trusted_peer_ca,
        ] {
            let metadata = fs::symlink_metadata(path).map_err(ValidatorConfigError::Io)?;
            if !metadata.is_file() {
                return Err(ValidatorConfigError::InvalidTlsFile);
            }
        }
        check_private_key_permissions(&self.tls.private_key)?;
        let local_fingerprint = self.local_certificate_fingerprint()?;
        let local_entry = self.validators.iter().find(|v| v.id == self.validator_id)
            .ok_or(ValidatorConfigError::LocalValidatorNotInSet)?;
        if !local_entry.tls_cert_sha256.eq_ignore_ascii_case(&local_fingerprint) {
            return Err(ValidatorConfigError::LocalCertificateIdentityMismatch);
        }
        if self.data_dir.as_os_str().is_empty() {
            return Err(ValidatorConfigError::InvalidDataDirectory);
        }
        if self.health_listen_addr.is_some_and(|address| !address.ip().is_loopback()) {
            return Err(ValidatorConfigError::InvalidHealthListenAddress);
        }
        Ok(())
    }

    /// Resolve a verified TLS leaf-certificate fingerprint to one active validator ID.
    pub fn validator_id_for_tls_certificate(&self, certificate_der: &[u8]) -> Result<String, ValidatorConfigError> {
        let fingerprint = hex::encode(Sha256::digest(certificate_der));
        self.validators.iter()
            .find(|validator| validator.tls_cert_sha256.eq_ignore_ascii_case(&fingerprint))
            .map(|validator| validator.id.clone())
            .ok_or(ValidatorConfigError::UnregisteredPeerCertificate)
    }

    pub fn local_certificate_fingerprint(&self) -> Result<String, ValidatorConfigError> {
        let certificates = std::fs::File::open(&self.tls.certificate_chain).map_err(ValidatorConfigError::Io)?;
        let mut reader = std::io::BufReader::new(certificates);
        let leaf = rustls_pemfile::certs(&mut reader).next()
            .ok_or(ValidatorConfigError::InvalidTlsFile)?
            .map_err(|_| ValidatorConfigError::InvalidTlsFile)?;
        Ok(hex::encode(Sha256::digest(leaf.as_ref())))
    }

    pub fn allocation_pairs(&self) -> Vec<(String, u64)> {
        self.initial_balances.iter()
            .map(|a| (a.account.clone(), a.amount))
            .collect()
    }

    pub fn validator_set(&self) -> Result<ValidatorSet, ValidatorConfigError> {
        ValidatorSet::new(self.validators.iter().map(|v| Validator {
            id: v.id.clone(), voting_power: v.voting_power,
        }).collect()).map_err(|_| ValidatorConfigError::InvalidValidatorSet)
    }

    pub fn resolve_path(&self, path: &Path) -> PathBuf {
        if path.is_absolute() { path.to_path_buf() } else { self.data_dir.join(path) }
    }
}

#[cfg(unix)]
fn check_private_key_permissions(path: &Path) -> Result<(), ValidatorConfigError> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path).map_err(ValidatorConfigError::Io)?.permissions().mode();
    if mode & 0o077 != 0 {
        return Err(ValidatorConfigError::PrivateKeyPermissions);
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_private_key_permissions(_path: &Path) -> Result<(), ValidatorConfigError> { Ok(()) }

#[derive(Debug, Error)]
pub enum ValidatorConfigError {
    #[error("validator configuration TOML is invalid: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("unsupported validator config or protocol version")]
    UnsupportedVersion,
    #[error("chain, validator, validator-set, or genesis identity is missing")]
    MissingIdentity,
    #[error("genesis allocations are empty, duplicated, invalid, or exceed max supply")]
    InvalidGenesis,
    #[error("validator set is invalid")]
    InvalidValidatorSet,
    #[error("local validator is not in the configured validator set")]
    LocalValidatorNotInSet,
    #[error("validator TLS certificate fingerprint must be a unique 32-byte SHA-256 hex value")]
    InvalidCertificateFingerprint,
    #[error("peer TLS certificate is not pinned to an active validator")]
    UnregisteredPeerCertificate,
    #[error("peer configuration is duplicated, self-referential, or outside the validator set")]
    InvalidPeerConfiguration,
    #[error("each validator must have one configured endpoint for every other validator")]
    IncompletePeerConfiguration,
    #[error("local TLS certificate fingerprint does not match the configured validator identity")]
    LocalCertificateIdentityMismatch,
    #[error("TLS certificate, private key, or trusted CA path is not a regular file")]
    InvalidTlsFile,
    #[error("private key file permissions must be owner-only (0600 or stricter)")]
    PrivateKeyPermissions,
    #[error("persistent data directory path is invalid")]
    InvalidDataDirectory,
    #[error("health endpoint must bind to a loopback address")]
    InvalidHealthListenAddress,
    #[error("validator configuration I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_certificate_fingerprint_maps_to_one_validator_identity() {
        let der = b"synthetic test certificate DER";
        let fingerprint = hex::encode(Sha256::digest(der));
        let config = ValidatorRuntimeConfig {
            config_version: 1,
            chain_id: 71001,
            protocol_version: 1,
            validator_id: "validator-1".into(),
            validator_set_hash: "set-v1".into(),
            listen_addr: "127.0.0.1:9711".parse().unwrap(),
            health_listen_addr: None,
            data_dir: PathBuf::from("/tmp/voin-test"),
            genesis_hash: "genesis".into(),
            genesis_timestamp_ms: 1,
            fee_per_transaction: 1,
            max_supply: 100,
            initial_balances: vec![],
            validators: vec![ValidatorConfig {
                id: "validator-1".into(),
                voting_power: 1,
                tls_cert_sha256: fingerprint.to_ascii_uppercase(),
            }],
            peers: vec![],
            tls: MutualTlsConfig {
                certificate_chain: PathBuf::from("unused.crt"),
                private_key: PathBuf::from("unused.key"),
                trusted_peer_ca: PathBuf::from("unused-ca.crt"),
            },
        };
        assert_eq!(config.validator_id_for_tls_certificate(der).unwrap(), "validator-1");
        assert!(matches!(
            config.validator_id_for_tls_certificate(b"unregistered cert"),
            Err(ValidatorConfigError::UnregisteredPeerCertificate)
        ));
    }
}
