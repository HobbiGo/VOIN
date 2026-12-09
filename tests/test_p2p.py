import unittest
import sys
import os
import tempfile

# Tambahkan root path agar bisa import node.py
sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), '..')))

class TestP2PNode(unittest.TestCase):
    def test_node_import(self):
        """Memastikan node.py bisa di-import tanpa error."""
        # CI-only dummy addresses satisfy fail-closed startup validation.
        # They are not production Treasury or contract configuration.
        os.environ.setdefault("TREASURY_ADDRESS", "0x1111111111111111111111111111111111111111")
        os.environ.setdefault("VOIN_PRESALE_CONTRACT", "0x2222222222222222222222222222222222222222")
        if not (os.getenv("VOIN_TOKENS_PURCHASED_TOPIC0") or "").strip():
            os.environ["VOIN_TOKENS_PURCHASED_TOPIC0"] = "0x" + "0" * 64
        os.environ.setdefault("VOIN_DB_PATH", os.path.join(tempfile.gettempdir(), "voin-ci-node-import.db"))
        try:
            import node
            self.assertTrue(node.app is not None)
        except Exception as e:
            self.fail(f"Gagal import node.py: {e}")

if __name__ == '__main__':
    unittest.main()
