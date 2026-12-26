//! Provisional domain-separated BFT signing and certificate commitment encodings.
//!
//! These encodings are deterministic implementation candidates for RFC review.
//! They are NOT frozen protocol wire formats. Any change requires new version/domain
//! identifiers and cross-implementation test vectors before network activation.

use crate::{
    BftProposal, BftVote, QuorumCertificate, RoundChange, RoundChangeCertificate,
    VotePhase,
};
use sha2::{Digest, Sha256};
use thiserror::Error;

const VOTE_DOMAIN: &[u8] = b"VOIN:BFT:VOTE:v1\0";
const PROPOSAL_DOMAIN: &[u8] = b"VOIN:BFT:PROPOSAL:v1\0";
const ROUND_CHANGE_DOMAIN: &[u8] = b"VOIN:BFT:ROUND-CHANGE:v1\0";
const QC_COMMITMENT_DOMAIN: &[u8] = b"VOIN:BFT:QC-COMMITMENT:v1\0";
const ROUND_CHANGE_CERT_DOMAIN: &[u8] = b"VOIN:BFT:ROUND-CHANGE-CERT:v1\0";
const MAX_CANONICAL_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ConsensusEncodingError {
    #[error("canonical field exceeds its encoded length limit")]
    FieldTooLarge,
    #[error("canonical object exceeds the maximum size")]
    ObjectTooLarge,
    #[error("certificate votes are not in strict validator-id order")]
    NonCanonicalVoteOrder,
    #[error("certificate contains no votes or too many votes")]
    InvalidVoteCount,
    #[error("canonical encoding length overflow")]
    LengthOverflow,
}

/// Canonical bytes to sign for one BFT vote. The signature field is excluded.
pub fn vote_signing_bytes(vote: &BftVote) -> Result<Vec<u8>, ConsensusEncodingError> {
    let mut out = Vec::with_capacity(256);
    out.extend_from_slice(VOTE_DOMAIN);
    out.extend_from_slice(&vote.chain_id.to_be_bytes());
    out.extend_from_slice(&vote.height.to_be_bytes());
    out.extend_from_slice(&vote.round.to_be_bytes());
    out.push(phase_byte(vote.phase));
    put_string(&mut out, &vote.validator_set_hash)?;
    put_string(&mut out, &vote.validator_id)?;
    put_string(&mut out, &vote.block_hash)?;
    check_size(&out)?;
    Ok(out)
}

/// Canonical bytes to sign for a proposal. The signature field is excluded.
/// The optional valid-round QC is represented by its domain-separated digest.
pub fn proposal_signing_bytes(proposal: &BftProposal) -> Result<Vec<u8>, ConsensusEncodingError> {
    let mut out = Vec::with_capacity(512 + proposal.block_data.len());
    out.extend_from_slice(PROPOSAL_DOMAIN);
    out.extend_from_slice(&proposal.chain_id.to_be_bytes());
    out.extend_from_slice(&proposal.height.to_be_bytes());
    out.extend_from_slice(&proposal.round.to_be_bytes());
    put_string(&mut out, &proposal.validator_set_hash)?;
    put_string(&mut out, &proposal.proposer_id)?;
    put_string(&mut out, &proposal.parent_hash)?;
    put_string(&mut out, &proposal.block_hash)?;
    put_bytes(&mut out, &proposal.block_data)?;
    match &proposal.valid_round_certificate {
        Some(qc) => {
            out.push(1);
            out.extend_from_slice(&quorum_certificate_digest(qc)?.as_bytes());
        }
        None => out.push(0),
    }
    check_size(&out)?;
    Ok(out)
}

/// A QC is not signed by one validator: it is a set of individually signed
/// votes. This returns a canonical commitment to those verified vote records.
pub fn quorum_certificate_commitment_bytes(
    qc: &QuorumCertificate,
) -> Result<Vec<u8>, ConsensusEncodingError> {
    if qc.votes.is_empty() || qc.votes.len() > u16::MAX as usize {
        return Err(ConsensusEncodingError::InvalidVoteCount);
    }
    let mut previous: Option<&str> = None;
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(QC_COMMITMENT_DOMAIN);
    out.extend_from_slice(&qc.chain_id.to_be_bytes());
    out.extend_from_slice(&qc.height.to_be_bytes());
    out.extend_from_slice(&qc.round.to_be_bytes());
    out.push(phase_byte(qc.phase));
    put_string(&mut out, &qc.validator_set_hash)?;
    put_string(&mut out, &qc.block_hash)?;
    out.extend_from_slice(&(qc.votes.len() as u16).to_be_bytes());
    for vote in &qc.votes {
        if previous.is_some_and(|id| id >= vote.validator_id.as_str()) {
            return Err(ConsensusEncodingError::NonCanonicalVoteOrder);
        }
        previous = Some(&vote.validator_id);
        let signed_vote = vote_signing_bytes(vote)?;
        put_bytes(&mut out, &signed_vote)?;
        put_bytes(&mut out, &vote.signature)?;
    }
    check_size(&out)?;
    Ok(out)
}

pub fn quorum_certificate_digest(
    qc: &QuorumCertificate,
) -> Result<String, ConsensusEncodingError> {
    let bytes = quorum_certificate_commitment_bytes(qc)?;
    let mut hasher = Sha256::new();
    hasher.update(b"VOIN:BFT:QC-DIGEST:v1\0");
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
    Ok(hex::encode(hasher.finalize()))
}

/// Canonical bytes to sign for a round-change message. The signature field is excluded.
pub fn round_change_signing_bytes(
    message: &RoundChange,
) -> Result<Vec<u8>, ConsensusEncodingError> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(ROUND_CHANGE_DOMAIN);
    out.extend_from_slice(&message.chain_id.to_be_bytes());
    out.extend_from_slice(&message.height.to_be_bytes());
    out.extend_from_slice(&message.target_round.to_be_bytes());
    put_string(&mut out, &message.validator_set_hash)?;
    put_string(&mut out, &message.validator_id)?;
    match &message.highest_prevote_qc {
        Some(qc) => {
            out.push(1);
            out.extend_from_slice(quorum_certificate_digest(qc)?.as_bytes());
        }
        None => out.push(0),
    }
    check_size(&out)?;
    Ok(out)
}

/// Canonical commitment to a round-change certificate. Messages must be sorted
/// strictly by validator ID; each message signature is included in the commitment.
pub fn round_change_certificate_commitment_bytes(
    certificate: &RoundChangeCertificate,
) -> Result<Vec<u8>, ConsensusEncodingError> {
    if certificate.messages.is_empty() || certificate.messages.len() > u16::MAX as usize {
        return Err(ConsensusEncodingError::InvalidVoteCount);
    }
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(ROUND_CHANGE_CERT_DOMAIN);
    out.extend_from_slice(&certificate.chain_id.to_be_bytes());
    out.extend_from_slice(&certificate.height.to_be_bytes());
    out.extend_from_slice(&certificate.target_round.to_be_bytes());
    put_string(&mut out, &certificate.validator_set_hash)?;
    out.extend_from_slice(&(certificate.messages.len() as u16).to_be_bytes());
    let mut previous: Option<&str> = None;
    for message in &certificate.messages {
        if previous.is_some_and(|id| id >= message.validator_id.as_str()) {
            return Err(ConsensusEncodingError::NonCanonicalVoteOrder);
        }
        previous = Some(&message.validator_id);
        put_bytes(&mut out, &round_change_signing_bytes(message)?)?;
        put_bytes(&mut out, &message.signature)?;
    }
    check_size(&out)?;
    Ok(out)
}

fn phase_byte(phase: VotePhase) -> u8 {
    match phase { VotePhase::Prevote => 1, VotePhase::Precommit => 2 }
}

fn put_string(out: &mut Vec<u8>, value: &str) -> Result<(), ConsensusEncodingError> {
    put_bytes(out, value.as_bytes())
}

fn put_bytes(out: &mut Vec<u8>, value: &[u8]) -> Result<(), ConsensusEncodingError> {
    let len = u32::try_from(value.len()).map_err(|_| ConsensusEncodingError::LengthOverflow)?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(value);
    check_size(out)
}

fn check_size(out: &[u8]) -> Result<(), ConsensusEncodingError> {
    if out.len() > MAX_CANONICAL_BYTES {
        return Err(ConsensusEncodingError::ObjectTooLarge);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vote(id: &str, signature: &[u8]) -> BftVote {
        BftVote {
            chain_id: 71001,
            height: 7,
            round: 2,
            phase: VotePhase::Prevote,
            validator_set_hash: "set-v1".into(),
            validator_id: id.into(),
            block_hash: "block-7".into(),
            signature: signature.to_vec(),
        }
    }

    fn qc() -> QuorumCertificate {
        QuorumCertificate {
            chain_id: 71001,
            height: 7,
            round: 2,
            phase: VotePhase::Prevote,
            validator_set_hash: "set-v1".into(),
            block_hash: "block-7".into(),
            votes: vec![vote("validator-1", b"sig1"), vote("validator-2", b"sig2")],
        }
    }

    #[test]
    fn vote_signing_bytes_are_deterministic_and_exclude_signature() {
        let first = vote("validator-1", b"signature-a");
        let second = vote("validator-1", b"signature-b");
        assert_eq!(vote_signing_bytes(&first).unwrap(), vote_signing_bytes(&second).unwrap());
        let mut changed = second.clone();
        changed.block_hash = "other-block".into();
        assert_ne!(vote_signing_bytes(&first).unwrap(), vote_signing_bytes(&changed).unwrap());
    }

    #[test]
    fn proposal_signing_bytes_bind_every_proposal_field_and_valid_round_qc() {
        let proposal = BftProposal {
            chain_id: 71001, height: 7, round: 2, validator_set_hash: "set-v1".into(),
            proposer_id: "validator-1".into(), parent_hash: "parent".into(),
            block_hash: "block-7".into(), block_data: b"block bytes".to_vec(),
            valid_round_certificate: Some(qc()), signature: b"sig".to_vec(),
        };
        let bytes = proposal_signing_bytes(&proposal).unwrap();
        let mut changed = proposal.clone();
        changed.parent_hash = "different-parent".into();
        assert_ne!(bytes, proposal_signing_bytes(&changed).unwrap());
        let mut changed = proposal.clone();
        changed.signature = b"different signature".to_vec();
        assert_eq!(bytes, proposal_signing_bytes(&changed).unwrap());
    }

    #[test]
    fn qc_commitment_is_ordered_and_binds_signatures() {
        let first = qc();
        let bytes = quorum_certificate_commitment_bytes(&first).unwrap();
        let mut reordered = first.clone();
        reordered.votes.reverse();
        assert_eq!(
            quorum_certificate_commitment_bytes(&reordered),
            Err(ConsensusEncodingError::NonCanonicalVoteOrder)
        );
        let mut changed = first.clone();
        changed.votes[0].signature.push(0);
        assert_ne!(bytes, quorum_certificate_commitment_bytes(&changed).unwrap());
    }

    #[test]
    fn round_change_bytes_bind_highest_qc_and_reject_noncanonical_cert_order() {
        let message = RoundChange {
            chain_id: 71001, height: 7, target_round: 3, validator_set_hash: "set-v1".into(),
            validator_id: "validator-1".into(), highest_prevote_qc: Some(qc()),
            signature: b"sig".to_vec(),
        };
        let bytes = round_change_signing_bytes(&message).unwrap();
        let mut changed = message.clone();
        changed.target_round = 4;
        assert_ne!(bytes, round_change_signing_bytes(&changed).unwrap());
        let certificate = RoundChangeCertificate {
            chain_id: 71001, height: 7, target_round: 3, validator_set_hash: "set-v1".into(),
            messages: vec![message.clone(), RoundChange { validator_id: "validator-2".into(), ..message }],
        };
        assert!(round_change_certificate_commitment_bytes(&certificate).is_ok());
        let mut reordered = certificate;
        reordered.messages.reverse();
        assert_eq!(
            round_change_certificate_commitment_bytes(&reordered),
            Err(ConsensusEncodingError::NonCanonicalVoteOrder)
        );
    }
}
