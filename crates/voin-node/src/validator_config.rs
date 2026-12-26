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
    pub data_dir: PathBuf,
    pub genesis_hash: String,
    pub genesis_timestamp_ms: u64,
    pub fee_per_transaction: u64,
    pub max_supply: u64,
    pub initial_balances: Vec<GenesisAllocation>,
    pub validators: Vec<ValidatorConfig>,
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
        let validators = ValidatorSet::new(self.validators.iter().map(|v| Validator {
            id: v.id.clone(), voting_power: v.voting_power,
        }).collect()).map_err(|_| ValidatorConfigError::InvalidValidatorSet)?;
        if validators.voting_power(&self.validator_id).is_none() {
            return Err(ValidatorConfigError::LocalValidatorNotInSet);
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
        if self.data_dir.as_os_str().is_empty() {
            return Err(ValidatorConfigError::InvalidDataDirectory);
        }
        Ok(())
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
    #[error("TLS certificate, private key, or trusted CA path is not a regular file")]
    InvalidTlsFile,
    #[error("private key file permissions must be owner-only (0600 or stricter)")]
    PrivateKeyPermissions,
    #[error("persistent data directory path is invalid")]
    InvalidDataDirectory,
    #[error("validator configuration I/O error: {0}")]
    Io(#[from] std::io::Error),
}
