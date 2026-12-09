"""Shared, fail-closed network metadata for VOIN security components.

Network selection is owned by blockchain.network_config. Security components must never infer Mainnet when configuration is absent.
The NETWORK_SELECTED status confirms selection only; it does not imply that an
RPC, contract deployment, or production environment has been verified.
"""
import os

from blockchain.network_config import resolve_network_config


def get_network_context(env=None):
    source = os.environ if env is None else env
    try:
        config = resolve_network_config(source)
    except (TypeError, ValueError):
        return {
            "network": "UNCONFIGURED",
            "chain_id": None,
            "status": "CONFIGURATION_REQUIRED",
        }
    return {
        "network": "BSC_TESTNET" if config.chain_id == 97 else "BSC_MAINNET",
        "chain_id": config.chain_id,
        "status": "NETWORK_SELECTED",
    }
