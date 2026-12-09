"""Legacy custom-chain presale deployment prototype — disabled.

This file previously fabricated a placeholder contract address and submitted a
non-EVM "deploy" payload to the local prototype node. That process does not
deploy the Solidity Presale contract and must not be represented as a real
blockchain deployment.

Running this module performs no wallet creation, signing, HTTP request, or
blockchain transaction.
"""


def main() -> None:
    raise RuntimeError(
        "deploy_presale.py dinonaktifkan: jalur ini bukan deployment Solidity "
        "yang valid dan tidak boleh digunakan."
    )


if __name__ == "__main__":
    main()
