"""Legacy deployment entry point intentionally disabled.

This script previously contained a Mainnet deployment path and must not be
used. The supported deployment workflow is the separately reviewed,
Testnet-only Hardhat script. Running this legacy file performs no RPC calls,
wallet access, contract deployment, or blockchain transaction.
"""


def main() -> None:
    raise RuntimeError(
        "setup_voin_suite.py dinonaktifkan permanen karena merupakan jalur "
        "deployment legacy. Tidak ada deployment yang dijalankan. Gunakan "
        "scripts/deploy-testnet.js hanya setelah audit dan persetujuan eksplisit."
    )


if __name__ == "__main__":
    main()
