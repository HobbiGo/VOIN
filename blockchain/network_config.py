"""Explicit BSC network selection for VOIN services.

No network is selected implicitly. Callers must set VOIN_NETWORK to
BSC_TESTNET or BSC_MAINNET. Chain ID and RPC overrides are validated.
"""
from dataclasses import dataclass
from typing import Any, Mapping, Optional


@dataclass(frozen=True)
class NetworkConfig:
    name: str
    chain_id: int
    rpc_url: str
    explorer_url: str


_NETWORKS = {
    "BSC_TESTNET": NetworkConfig(
        name="BSC Testnet",
        chain_id=97,
        rpc_url="https://data-seed-prebsc-1-s1.binance.org:8545/",
        explorer_url="https://testnet.bscscan.com",
    ),
    "BSC_MAINNET": NetworkConfig(
        name="BSC Mainnet",
        chain_id=56,
        rpc_url="https://bsc-dataseed.binance.org/",
        explorer_url="https://bscscan.com",
    ),
}


def _read(source: Any, *keys: str) -> Optional[str]:
    for key in keys:
        value = source.get(key) if isinstance(source, Mapping) else getattr(source, key, None)
        if value is not None and str(value).strip():
            return str(value).strip()
    return None


def resolve_network_config(env: Any) -> NetworkConfig:
    """Resolve explicit BSC network; reject unknown, mismatched or unsafe config."""
    raw_network = _read(env, "VOIN_NETWORK")
    if not raw_network:
        raise ValueError("VOIN_NETWORK wajib dipilih: BSC_TESTNET atau BSC_MAINNET")

    network_key = raw_network.upper()
    aliases = {"TESTNET": "BSC_TESTNET", "MAINNET": "BSC_MAINNET"}
    network_key = aliases.get(network_key, network_key)
    if network_key not in _NETWORKS:
        raise ValueError("VOIN_NETWORK tidak dikenal; gunakan BSC_TESTNET atau BSC_MAINNET")

    selected = _NETWORKS[network_key]
    raw_chain_id = _read(env, "EXPECTED_CHAIN_ID", "VOIN_CHAIN_ID")
    if raw_chain_id:
        try:
            configured_chain_id = int(raw_chain_id, 10)
        except (TypeError, ValueError) as exc:
            raise ValueError("EXPECTED_CHAIN_ID/VOIN_CHAIN_ID harus berupa integer") from exc
        if configured_chain_id != selected.chain_id:
            raise ValueError(
                f"Chain ID mismatch: {network_key} membutuhkan {selected.chain_id}, "
                f"bukan {configured_chain_id}"
            )

    rpc_override = _read(env, "BSC_RPC_URL", "VOIN_RPC_URL")
    rpc_url = rpc_override or selected.rpc_url
    if not rpc_url.startswith("https://"):
        raise ValueError("RPC override wajib menggunakan HTTPS")

    return NetworkConfig(
        name=selected.name,
        chain_id=selected.chain_id,
        rpc_url=rpc_url,
        explorer_url=selected.explorer_url,
    )
