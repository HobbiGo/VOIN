"""Integration guards for centralized VOIN network configuration."""
import pytest

from blockchain.network_config import resolve_network_config
from security.network_context import get_network_context


def test_security_metadata_never_claims_mainnet_when_unconfigured():
    metadata = get_network_context({})
    assert metadata == {
        "network": "UNCONFIGURED",
        "chain_id": None,
        "status": "CONFIGURATION_REQUIRED",
    }


@pytest.mark.parametrize(
    ("network", "chain_id", "expected"),
    [
        ("BSC_TESTNET", "97", 97),
        ("BSC_MAINNET", "56", 56),
    ],
)
def test_central_network_selection_is_reflected_in_security_metadata(
    network, chain_id, expected
):
    metadata = get_network_context(
        {"VOIN_NETWORK": network, "EXPECTED_CHAIN_ID": chain_id}
    )
    assert metadata["chain_id"] == expected
    assert metadata["status"] == "NETWORK_SELECTED"


@pytest.mark.parametrize(
    ("network", "chain_id"),
    [("BSC_TESTNET", "56"), ("BSC_MAINNET", "97")],
)
def test_network_mismatch_fails_closed(network, chain_id):
    with pytest.raises(ValueError, match="Chain ID mismatch"):
        resolve_network_config(
            {"VOIN_NETWORK": network, "EXPECTED_CHAIN_ID": chain_id}
        )


def test_authentication_engine_requires_explicit_network(monkeypatch):
    from security.authentication import VOINAuthenticationEngine

    monkeypatch.delenv("VOIN_NETWORK", raising=False)
    monkeypatch.delenv("EXPECTED_CHAIN_ID", raising=False)
    with pytest.raises(ValueError, match="VOIN_NETWORK"):
        VOINAuthenticationEngine()


def test_transaction_engine_requires_explicit_network(monkeypatch):
    from security.transaction import VOINTransactionSecurity

    monkeypatch.delenv("VOIN_NETWORK", raising=False)
    monkeypatch.delenv("EXPECTED_CHAIN_ID", raising=False)
    with pytest.raises(ValueError, match="VOIN_NETWORK"):
        VOINTransactionSecurity()
