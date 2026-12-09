import pytest

import node
import presale_contract


def test_internal_api_auth_fails_closed_when_token_missing(monkeypatch):
    monkeypatch.setattr(node, "API_TOKEN", "")
    with node.app.test_request_context("/transaction", method="POST"):
        assert node._is_authorized() is False


def test_internal_api_auth_accepts_only_matching_bearer_token(monkeypatch):
    monkeypatch.setattr(node, "API_TOKEN", "test-only-token")
    with node.app.test_request_context(
        "/transaction",
        method="POST",
        headers={"Authorization": "Bearer test-only-token"},
    ):
        assert node._is_authorized() is True
    with node.app.test_request_context(
        "/transaction",
        method="POST",
        headers={"Authorization": "Bearer wrong-token"},
    ):
        assert node._is_authorized() is False


def test_legacy_purchase_endpoint_remains_disabled():
    response = node.app.test_client().post("/api/buy", json={})
    assert response.status_code == 503
    assert response.get_json()["status"] == "disabled"


def test_stats_never_report_in_memory_counters_as_verified(monkeypatch):
    monkeypatch.setattr(node, "CUSTOMER_DATABASE_URL", "")
    response = node.app.test_client().get("/api/presale-stats")
    assert response.status_code == 503
    assert response.get_json()["status"] == "unverified"
    assert response.get_json()["tokens_sold"] is None


def test_verifier_fails_closed_without_pinned_testnet_contract(monkeypatch):
    monkeypatch.setattr(presale_contract, "TOKENS_PURCHASED_TOPIC0", "0x" + "1" * 64)
    verifier = presale_contract.BlockchainTransactionVerifier(
        rpc_url="https://data-seed-prebsc-1-s1.binance.org:8545/",
        presale_contract_address="",
        expected_chain_id=97,
    )
    result = verifier.verify_presale_transaction("0x" + "a" * 64)
    assert result.valid is False
    assert "contract address is not configured" in result.reason


def test_verifier_rejects_mainnet_chain_id_before_rpc():
    verifier = presale_contract.BlockchainTransactionVerifier(
        rpc_url="https://data-seed-prebsc-1-s1.binance.org:8545/",
        presale_contract_address="0x" + "1" * 40,
        expected_chain_id=56,
    )
    result = verifier.verify_presale_transaction("0x" + "a" * 64)
    assert result.valid is False
    assert "Testnet" in result.reason


def test_wallet_address_validation_rejects_non_hex():
    assert presale_contract.normalize_address("0x" + "g" * 40) == ""
    assert presale_contract.normalize_address("0x" + "a" * 40) == "0x" + "a" * 40

def test_event_parser_requires_receipt_log_index(monkeypatch):
    monkeypatch.setattr(presale_contract, "TOKENS_PURCHASED_TOPIC0", "0x" + "1" * 64)
    verifier = presale_contract.BlockchainTransactionVerifier(
        presale_contract_address="0x" + "2" * 40,
        expected_chain_id=97,
    )
    log = {
        "address": "0x" + "2" * 40,
        "topics": ["0x" + "1" * 64, "0x" + "0" * 24 + "3" * 40,
                   "0x" + "0" * 24 + "4" * 40, "0x" + "0" * 63 + "1"],
        "data": "0x" + ("0" * 64) * 4,
    }
    assert verifier._parse_tokens_purchased_log(log) is None
