"""Regression guards for VOIN's explicit network selection."""
import pytest

from blockchain.network_config import resolve_network_config
from blockchain.transaction_verifier import DEFAULT_RPC_URL, DEFAULT_TREASURY_ADDRESS


def test_verifier_module_has_no_implicit_network_or_treasury_defaults():
    assert DEFAULT_RPC_URL == ""
    assert DEFAULT_TREASURY_ADDRESS == ""


@pytest.mark.parametrize(
    ("network", "expected"),
    [("BSC_TESTNET", 97), ("BSC_MAINNET", 56)],
)
def test_explicit_network_maps_to_expected_chain_id(network, expected):
    assert resolve_network_config({"VOIN_NETWORK": network}).chain_id == expected


def test_mainnet_is_not_selected_when_network_setting_is_missing():
    with pytest.raises(ValueError):
        resolve_network_config({})
