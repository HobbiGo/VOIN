import pytest

from blockchain.transaction_verifier import (
    BlockchainTransactionVerifier,
    PRESALE_START_TIMESTAMP,
)


PAYER = "0x1111111111111111111111111111111111111111"
BENEFICIARY = "0x2222222222222222222222222222222222222222"
TREASURY = "0x3333333333333333333333333333333333333333"
PRESALE = "0x4444444444444444444444444444444444444444"
USDT = "0x5555555555555555555555555555555555555555"
ZERO = "0x0000000000000000000000000000000000000000"
TOPIC0 = "0x" + ("a" * 64)
TX_HASH = "0x" + ("b" * 64)


def topic_address(address):
    return "0x" + ("0" * 24) + address[2:].lower()


def word(value):
    return format(value, "064x")


def purchase_log(payment_token=ZERO, amount=10**18, usd=25 * 10**18, voin=2500 * 10**18):
    data = "0x" + "".join([
        word(amount),
        word(usd),
        word(voin),
        word(1),
        word(PRESALE_START_TIMESTAMP),
    ])
    return {
        "address": PRESALE,
        "topics": [
            TOPIC0,
            topic_address(PAYER),
            topic_address(BENEFICIARY),
            topic_address(payment_token),
        ],
        "data": data,
    }


def make_verifier(*, used=False, spent=0, allowed=None):
    return BlockchainTransactionVerifier(
        rpc_url="https://rpc.invalid",
        presale_contract_address=PRESALE,
        treasury_address=TREASURY,
        expected_chain_id=97,
        tokens_purchased_for_topic0=TOPIC0,
        allowed_payment_tokens=allowed or {ZERO, USDT},
        is_tx_hash_used=lambda _tx: used,
        get_batch_spent_usd_wei=lambda wallet, batch: spent,
    )


def patch_valid_chain(monkeypatch, verifier, logs=None, tx_value=10**18):
    monkeypatch.setattr(verifier, "get_chain_id", lambda: 97)
    monkeypatch.setattr(verifier, "get_code", lambda _address: "0x60016000")
    monkeypatch.setattr(verifier, "get_transaction", lambda _tx: {
        "from": PAYER,
        "to": PRESALE,
        "value": hex(tx_value),
    })
    monkeypatch.setattr(verifier, "get_transaction_receipt", lambda _tx: {
        "from": PAYER,
        "to": PRESALE,
        "status": "0x1",
        "blockNumber": "0x10",
        "logs": logs if logs is not None else [purchase_log()],
    })
    monkeypatch.setattr(
        verifier,
        "get_block_timestamp",
        lambda _block: PRESALE_START_TIMESTAMP,
    )


def test_parser_uses_canonical_payer_beneficiary_and_payment_asset():
    verifier = make_verifier()
    parsed = verifier._parse_tokens_purchased_for_log(purchase_log())

    assert parsed["payer"] == PAYER
    assert parsed["beneficiary"] == BENEFICIARY
    assert parsed["payment_token"] == ZERO
    assert parsed["batch_id"] == 1
    assert parsed["usd_value_wei"] == 25 * 10**18


def test_parser_rejects_legacy_or_malformed_event():
    verifier = make_verifier()
    legacy = purchase_log()
    legacy["topics"] = legacy["topics"][:3]
    assert verifier._parse_tokens_purchased_for_log(legacy) is None

    malformed = purchase_log()
    malformed["data"] = "0x1234"
    assert verifier._parse_tokens_purchased_for_log(malformed) is None


def test_verification_checks_quota_against_beneficiary(monkeypatch):
    quota_queries = []
    verifier = make_verifier()
    verifier.get_batch_spent_usd_wei = lambda wallet, batch: (
        quota_queries.append((wallet, batch)) or 0
    )
    patch_valid_chain(monkeypatch, verifier)

    result = verifier.verify_presale_transaction(
        TX_HASH,
        expected_buyer=PAYER,
        expected_beneficiary=BENEFICIARY,
    )

    assert result.valid is True
    assert result.payer == PAYER
    assert result.beneficiary == BENEFICIARY
    assert result.buyer == PAYER
    assert quota_queries == [(BENEFICIARY, 1)]


def test_verification_rejects_wrong_expected_beneficiary(monkeypatch):
    verifier = make_verifier()
    patch_valid_chain(monkeypatch, verifier)

    result = verifier.verify_presale_transaction(
        TX_HASH,
        expected_buyer=PAYER,
        expected_beneficiary=TREASURY,
    )

    assert result.valid is False
    assert "Beneficiary" in result.reason


def test_verification_rejects_replayed_transaction():
    verifier = make_verifier(used=True)
    result = verifier.verify_presale_transaction(TX_HASH)
    assert result.valid is False
    assert "replay" in result.reason.lower()


def test_verification_rejects_missing_presale_bytecode(monkeypatch):
    verifier = make_verifier()
    patch_valid_chain(monkeypatch, verifier)
    monkeypatch.setattr(verifier, "get_code", lambda _address: "0x")

    result = verifier.verify_presale_transaction(TX_HASH)
    assert result.valid is False
    assert "bytecode" in result.reason.lower()


def test_verification_rejects_bnb_amount_mismatch(monkeypatch):
    verifier = make_verifier()
    patch_valid_chain(monkeypatch, verifier, tx_value=2 * 10**18)

    result = verifier.verify_presale_transaction(TX_HASH)
    assert result.valid is False
    assert "BNB transaction value" in result.reason


def test_verification_requires_matching_erc20_transfer(monkeypatch):
    verifier = make_verifier(allowed={USDT})
    transfer_topic = "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
    transfer = {
        "address": USDT,
        "topics": [
            transfer_topic,
            topic_address(PAYER),
            topic_address(TREASURY),
        ],
        "data": "0x" + word(10**18),
    }
    verifier.get_batch_spent_usd_wei = lambda _wallet, _batch: 0
    patch_valid_chain(
        monkeypatch,
        verifier,
        logs=[purchase_log(payment_token=USDT), transfer],
        tx_value=0,
    )

    result = verifier.verify_presale_transaction(TX_HASH)
    assert result.valid is True
    assert result.payment_token == USDT



def test_verification_rejects_entitlement_not_matching_batch_price(monkeypatch):
    verifier = make_verifier()
    patch_valid_chain(
        monkeypatch,
        verifier,
        logs=[purchase_log(voin=2499 * 10**18)],
    )

    result = verifier.verify_presale_transaction(TX_HASH)
    assert result.valid is False
    assert "batch price" in result.reason.lower()

def test_constructor_requires_durable_callbacks_and_allowed_assets():
    with pytest.raises(ValueError, match="callbacks"):
        BlockchainTransactionVerifier(
            rpc_url="https://rpc.invalid",
            presale_contract_address=PRESALE,
            treasury_address=TREASURY,
            expected_chain_id=97,
            tokens_purchased_for_topic0=TOPIC0,
            allowed_payment_tokens={ZERO},
        )

    with pytest.raises(ValueError, match="PAYMENT_TOKENS"):
        BlockchainTransactionVerifier(
            rpc_url="https://rpc.invalid",
            presale_contract_address=PRESALE,
            treasury_address=TREASURY,
            expected_chain_id=97,
            tokens_purchased_for_topic0=TOPIC0,
            allowed_payment_tokens=set(),
            is_tx_hash_used=lambda _tx: False,
            get_batch_spent_usd_wei=lambda _wallet, _batch: 0,
        )
