"""
VOIN SECURITY ENGINE
Version 1.0.0

Core security package for VOIN on BSC Mainnet (Chain ID 56).
"""

from security.network_context import get_network_context


import importlib

ENGINE_NAME = "VOIN Security Engine"
ENGINE_VERSION = "1.0.0"

_SUBMODULES = (
    "alert",
    "challenge",
    "monitor",
    "network",
    "nonce",
    "pqc_signer",
    "quantum",
    "rate_limit",
    "security_api",
    "signatures",
    "storage",
    "threat_detection",
    "transaction",
    "transport",
    "verification",
    "wallet",
)

__all__ = [
    "ENGINE_NAME",
    "ENGINE_VERSION",
    "engine_info",
    *_SUBMODULES,
]


def __getattr__(name: str):
    if name in _SUBMODULES:
        module = importlib.import_module(f"{__name__}.{name}")
        globals()[name] = module
        return module
    raise AttributeError(f"module '{__name__}' has no attribute '{name}'")


def __dir__():
    return sorted(set(globals()) | set(__all__))


def engine_info() -> dict:
    """Mengembalikan informasi utama paket VOIN Security Engine."""
    return {
        "engine": ENGINE_NAME,
        "version": ENGINE_VERSION,
        **get_network_context(),
        "modules": list(_SUBMODULES),
        "status": get_network_context()["status"],
    }
