import pytest

from blockchain.network_config import resolve_network_config
from blockchain.transaction_verifier import BlockchainTransactionVerifier


def test_bsc_testnet_is_selected_explicitly_with_chain_id_97():
    config = resolve_network_config({"VOIN_NETWORK": "BSC_TESTNET"})
    assert config.chain_id == 97
    assert config.name == "BSC Testnet"
    assert "prebsc" in config.rpc_url
    assert config.explorer_url == "https://testnet.bscscan.com"


def test_bsc_mainnet_is_available_only_when_selected_explicitly():
    config = resolve_network_config({"VOIN_NETWORK": "BSC_MAINNET"})
    assert config.chain_id == 56
    assert config.name == "BSC Mainnet"
    assert "bsc-dataseed" in config.rpc_url
    assert config.explorer_url == "https://bscscan.com"


@pytest.mark.parametrize("env", [{}, {"VOIN_NETWORK": ""}, {"VOIN_NETWORK": "UNKNOWN"}])
def test_empty_or_unknown_network_is_rejected(env):
    with pytest.raises(ValueError):
        resolve_network_config(env)


@pytest.mark.parametrize(
    ("network", "chain_id"),
    [("BSC_TESTNET", "56"), ("BSC_MAINNET", "97")],
)
def test_wrong_chain_id_is_rejected(network, chain_id):
    with pytest.raises(ValueError, match="Chain ID mismatch"):
        resolve_network_config(
            {"VOIN_NETWORK": network, "EXPECTED_CHAIN_ID": chain_id}
        )


def test_malformed_chain_id_is_rejected():
    with pytest.raises(ValueError, match="EXPECTED_CHAIN_ID"):
        resolve_network_config(
            {"VOIN_NETWORK": "BSC_TESTNET", "EXPECTED_CHAIN_ID": "ninety-seven"}
        )


def test_selected_network_can_use_explicit_rpc_override():
    config = resolve_network_config(
        {
            "VOIN_NETWORK": "BSC_TESTNET",
            "BSC_RPC_URL": "https://testnet-rpc.example",
        }
    )
    assert config.chain_id == 97
    assert config.rpc_url == "https://testnet-rpc.example"


def test_transaction_verifier_no_longer_has_implicit_mainnet_defaults():
    with pytest.raises(ValueError):
        BlockchainTransactionVerifier()

def test_legacy_verifier_no_longer_has_implicit_network_defaults():
    from presale_contract import BlockchainTransactionVerifier as LegacyVerifier

    with pytest.raises(ValueError):
        LegacyVerifier()


def test_mainnet_chain_id_requires_explicit_mainnet_selection():
    config = resolve_network_config({"VOIN_NETWORK": "MAINNET"})
    assert config.chain_id == 56


def test_testnet_chain_id_requires_explicit_testnet_selection():
    config = resolve_network_config({"VOIN_NETWORK": "TESTNET"})
    assert config.chain_id == 97
