"""
VOIN SECURITY GATEWAY ENGINE V1.1.1 (BSC Mainnet / Chain ID 56)
"""

from security.network_context import get_network_context


import re

from security.api import VOINSecurityAPIEngine
from security.api_integration import VOINSecurityAPIIntegration
from security.http_server import VOINSecurityHTTPServer
from security.integration import VOINSecurityIntegration
from security.middleware import VOINSecurityMiddleware

_EVM_ADDRESS_RE = re.compile(r"^0x[0-9a-fA-F]{40}$")
_ZERO_ADDRESS = "0x" + ("0" * 40)


class VOINSecurityGateway:
    VERSION = "1.1.1"
    DEFAULT_HOST = "127.0.0.1"
    DEFAULT_PORT = 8080

    def __init__(
        self,
        api_engine,
        security_integration,
        host=DEFAULT_HOST,
        port=DEFAULT_PORT
    ):
        if not isinstance(api_engine, VOINSecurityAPIEngine):
            raise TypeError("Invalid VOIN Security API Engine")

        if not isinstance(security_integration, VOINSecurityIntegration):
            raise TypeError("Invalid VOIN Security Integration Engine")

        if not isinstance(host, str) or not host.strip():
            raise ValueError("Invalid host")

        if isinstance(port, bool) or not isinstance(port, int) or not (0 <= port <= 65535):
            raise ValueError("Port must be an integer between 0 and 65535")

        self.api_engine = api_engine
        self.security_integration = security_integration

        self.api_integration = VOINSecurityAPIIntegration(
            api_engine=self.api_engine,
            security_integration=self.security_integration
        )

        self.http_server = VOINSecurityHTTPServer(
            api_integration=self.api_integration,
            host=host.strip(),
            port=port
        )

        self.middleware = VOINSecurityMiddleware(
            lambda environ, start_response:
                self.http_server.application(environ, start_response)
        )

    @staticmethod
    def _normalize_wallet(wallet_address, *, allow_zero: bool = False) -> str:
        if not isinstance(wallet_address, str):
            raise ValueError("Invalid wallet address")

        cleaned = wallet_address.strip()
        if not _EVM_ADDRESS_RE.match(cleaned):
            raise ValueError("Invalid EVM wallet address format")

        normalized = cleaned.lower()
        if not allow_zero and normalized == _ZERO_ADDRESS:
            raise ValueError("Zero address is not allowed")

        return normalized

    @staticmethod
    def _normalize_challenge_id(challenge_id) -> str:
        if not isinstance(challenge_id, str) or not challenge_id.strip():
            raise ValueError("Invalid challenge ID")
        return challenge_id.strip()

    @staticmethod
    def _normalize_signature(signature):
        if isinstance(signature, str):
            cleaned = signature.strip()
            return cleaned if cleaned else signature
        return signature

    def create_wallet_authentication(self, wallet_address):
        normalized_wallet = self._normalize_wallet(wallet_address)
        return self.api_integration.create_wallet_authentication(
            wallet_address=normalized_wallet
        )

    def verify_wallet_authentication(
        self,
        wallet_address,
        challenge_id,
        signature
    ):
        normalized_wallet = self._normalize_wallet(wallet_address)
        normalized_challenge_id = self._normalize_challenge_id(challenge_id)
        normalized_signature = self._normalize_signature(signature)
        return self.api_integration.verify_wallet_authentication(
            wallet_address=normalized_wallet,
            challenge_id=normalized_challenge_id,
            signature=normalized_signature
        )

    def handle_api_request(
        self,
        method,
        path,
        headers=None,
        query=None
    ):
        return self.api_integration.handle_api_request(
            method=method,
            path=path,
            headers=headers,
            query=query
        )

    def application(self, environ, start_response):
        return self.middleware(environ, start_response)

    def create_server(self):
        return self.http_server.create_server()

    def serve_forever(self):
        return self.http_server.serve_forever()

    def close(self):
        return self.http_server.close()

    def engine_info(self):
        return {
            "engine": "VOIN Security Gateway",
            "version": self.VERSION,
            "chain_id": get_network_context()["chain_id"],
            "security_integration": self.security_integration.VERSION,
            "api_integration": self.api_integration.VERSION,
            "http_server": self.http_server.VERSION,
            "middleware": self.middleware.VERSION,
            "wallet_authentication": True,
            "api_access": True,
            "http_access": True,
            "wsgi_support": True,
            "middleware_enabled": True,
            "request_validation": True,
            "request_id": True,
            "security_headers": True,
            "nonce_protection": True,
            "replay_protection": True,
            "digital_signature": True,
            "persistent_storage": True,
            "security_audit": True,
            "rate_limiting": True,
            "host": self.http_server.host,
            "port": self.http_server.port,
            "status": get_network_context()["status"]
        }
