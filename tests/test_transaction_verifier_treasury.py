import pytest

from presale_contract import PresaleService, VerificationResult

from blockchain.transaction_verifier import (
    BlockchainTransactionVerifier,
    ERC20_TRANSFER_TOPIC0,
    ZERO_ADDRESS,
)


def topic_address(address):
    return "0x" + ("0" * 24) + address[2:].lower()


def test_erc20_payment_must_be_transferred_to_configured_treasury():
    verifier = BlockchainTransactionVerifier.__new__(BlockchainTransactionVerifier)
    verifier.treasury_address = "0x" + "a" * 40
    buyer = "0x" + "b" * 40
    token = "0x" + "c" * 40
    amount = 25_000_000
    receipt = {
        "logs": [{
            "address": token,
            "topics": [
                ERC20_TRANSFER_TOPIC0,
                topic_address(buyer),
                topic_address(verifier.treasury_address),
            ],
            "data": "0x" + format(amount, "064x"),
        }]
    }
    tx = {"from": buyer, "value": "0x0"}
    assert verifier._verify_payment_transfer(tx, receipt, buyer, token, amount) is True


def test_erc20_payment_rejects_transfer_to_wrong_recipient():
    verifier = BlockchainTransactionVerifier.__new__(BlockchainTransactionVerifier)
    verifier.treasury_address = "0x" + "a" * 40
    buyer = "0x" + "b" * 40
    token = "0x" + "c" * 40
    other = "0x" + "d" * 40
    amount = 25_000_000
    receipt = {
        "logs": [{
            "address": token,
            "topics": [
                ERC20_TRANSFER_TOPIC0,
                topic_address(buyer),
                topic_address(other),
            ],
            "data": "0x" + format(amount, "064x"),
        }]
    }
    with pytest.raises(RuntimeError, match="Transfer ke Treasury"):
        verifier._verify_payment_transfer({"from": buyer, "value": "0x0"}, receipt, buyer, token, amount)


def test_bnb_payment_must_match_transaction_value():
    verifier = BlockchainTransactionVerifier.__new__(BlockchainTransactionVerifier)
    verifier.treasury_address = "0x" + "a" * 40
    buyer = "0x" + "b" * 40
    amount = 123456789
    assert verifier._verify_payment_transfer(
        {"from": buyer, "value": hex(amount)}, {"logs": []}, buyer, ZERO_ADDRESS, amount
    ) is True
    with pytest.raises(RuntimeError, match="Nilai BNB"):
        verifier._verify_payment_transfer(
            {"from": buyer, "value": hex(amount + 1)}, {"logs": []}, buyer, ZERO_ADDRESS, amount
        )


def test_payment_token_allowlist_fails_closed_when_empty():
    verifier = BlockchainTransactionVerifier.__new__(BlockchainTransactionVerifier)
    verifier.allowed_payment_tokens = set()
    assert verifier._is_payment_token_allowed("0x" + "a" * 40) is False


def test_payment_token_allowlist_accepts_only_explicit_tokens():
    verifier = BlockchainTransactionVerifier.__new__(BlockchainTransactionVerifier)
    allowed = "0x" + "a" * 40
    rejected = "0x" + "b" * 40
    verifier.allowed_payment_tokens = {allowed}
    assert verifier._is_payment_token_allowed(allowed) is True
    assert verifier._is_payment_token_allowed(rejected) is False


def test_presale_service_calls_current_verifier_signature_without_legacy_argument():
    class FakeVerifier:
        def __init__(self):
            self.received = None

        def verify_presale_transaction(self, tx_hash, expected_buyer=None):
            self.received = (tx_hash, expected_buyer)
            return VerificationResult(
                valid=True,
                tx_hash=tx_hash,
                chain_id=56,
                block_number=123,
                buyer=expected_buyer,
                payment_token=ZERO_ADDRESS,
                usd_value_wei=25 * (10 ** 18),
                voin_amount_wei=2500 * (10 ** 18),
                batch_id=1,
                timestamp=1_800_000_000,
                reason="Verified test fixture",
            )

    verifier = FakeVerifier()
    service = PresaleService(verifier=verifier, state_file="", require_tx_hash=True)
    wallet = "0x" + "b" * 40
    tx_hash = "0x" + "1" * 64
    status, result = service.process_buy({
        "wallet_address": wallet,
        "amount_paid": 25,
        "tx_hash": tx_hash,
    })
    assert status == 200
    assert result["status"] == "success"
    assert verifier.received == (tx_hash, wallet)
