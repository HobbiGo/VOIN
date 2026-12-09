import pytest

from blockchain.network_config import resolve_network_config


def test_worker_network_aliases_match_python_network_config():
    testnet = resolve_network_config({
        "VOIN_NETWORK": "BSC_TESTNET",
        "VOIN_CHAIN_ID": "97",
        "VOIN_RPC_URL": "https://testnet.example/rpc",
    })
    assert testnet.chain_id == 97
    assert testnet.rpc_url == "https://testnet.example/rpc"

    mainnet = resolve_network_config({
        "VOIN_NETWORK": "BSC_MAINNET",
        "VOIN_CHAIN_ID": "56",
    })
    assert mainnet.chain_id == 56


def test_rpc_override_rejects_plain_http():
    with pytest.raises(ValueError, match="HTTPS"):
        resolve_network_config({
            "VOIN_NETWORK": "BSC_TESTNET",
            "BSC_RPC_URL": "http://insecure.example/rpc",
        })


def test_voin_chain_id_alias_mismatch_fails_closed():
    with pytest.raises(ValueError, match="Chain ID mismatch"):
        resolve_network_config({
            "VOIN_NETWORK": "BSC_TESTNET",
            "VOIN_CHAIN_ID": "56",
        })
