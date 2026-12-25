import json
from pathlib import Path
import unittest

from canonical_protocol import (
    CanonicalEncodingError, account_state_root, block_hash, encode_account_state, encode_block_header,
    encode_transaction, transaction_id, transaction_merkle_root,
)

VECTORS = json.loads((Path(__file__).parent / "vectors" / "canonical_v1.json").read_text())

class CanonicalProtocolVectors(unittest.TestCase):
    def test_transaction_vectors(self):
        for name in ("transaction_simple", "transaction_fee_nonce"):
            vector = VECTORS[name]
            self.assertEqual(encode_transaction(vector["fields"]).hex(), vector["encoded_hex"])
            self.assertEqual(transaction_id(vector["fields"]), vector["transaction_id"])

    def test_merkle_vector(self):
        self.assertEqual(transaction_merkle_root(VECTORS["merkle"]["transaction_ids"]), VECTORS["merkle"]["root"])

    def test_block_header_vector(self):
        vector = VECTORS["block_header"]
        self.assertEqual(encode_block_header(vector["fields"]).hex(), vector["encoded_hex"])
        self.assertEqual(block_hash(vector["fields"]), vector["block_hash"])

    def test_account_state_vector(self):
        vector = VECTORS["account_state"]["fields"]
        encoded = encode_account_state(vector["chain_id"], vector["protocol_version"],
            vector["total_supply"], vector["accounts"])
        self.assertEqual(encoded.hex(), VECTORS["account_state"]["encoded_hex"])
        self.assertEqual(account_state_root(vector["chain_id"], vector["protocol_version"],
            vector["total_supply"], vector["accounts"]), VECTORS["account_state"]["state_root"])

    def test_empty_merkle_root_is_deterministic(self):
        self.assertEqual(transaction_merkle_root([]),
            "fa7d9d5793fbfce70075e4dd8889581f3bc537132be3902eee849be472567e62")

    def test_missing_fields_and_overflow_are_rejected(self):
        tx = dict(VECTORS["transaction_simple"]["fields"])
        del tx["fee"]
        with self.assertRaises(CanonicalEncodingError):
            encode_transaction(tx)
        tx = dict(VECTORS["transaction_simple"]["fields"])
        tx["amount"] = 1 << 64
        with self.assertRaises(CanonicalEncodingError):
            encode_transaction(tx)
        tx = dict(VECTORS["transaction_simple"]["fields"])
        tx["sender"] = ""
        with self.assertRaises(CanonicalEncodingError):
            encode_transaction(tx)

if __name__ == "__main__":
    unittest.main()
