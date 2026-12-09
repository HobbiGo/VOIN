"""
VOIN NETWORK SECURITY ENGINE V1.1.1

Provides defensive network peer management (BSC Mainnet / Chain ID 56).

Features:
- Peer identity validation & normalization
- Trusted peer registration
- Endpoint validation
- Duplicate peer prevention
- Peer trust revocation
- Security event logging
- Peer status reporting
- SQLite peer persistence
- Peer recovery after restart

Note:
This module manages peer trust metadata.
It does not establish P2P connections
or cryptographically authenticate peers.
"""

from security.network_context import get_network_context


import copy
import ipaddress
import re
import time
from urllib.parse import urlparse

ZERO_PEER_ID = "0x" + ("0" * 40)


class VOINNetworkSecurityEngine:

    VERSION = "1.1.1"

    def __init__(
        self,
        audit_engine=None,
        storage_engine=None
    ):

        self.audit_engine = audit_engine
        self.storage_engine = storage_engine

        self.trusted_peers = {}
        self.security_events = []

        self._load_persistent_peers()

    # --------------------------------------------------
    # INTERNAL HELPERS
    # --------------------------------------------------

    @staticmethod
    def _now_ts() -> int:
        return int(time.time())

    @classmethod
    def normalize_peer_id(cls, peer_id) -> str | None:
        if not cls.validate_peer_identity(peer_id):
            return None
        return peer_id.strip().lower()

    # --------------------------------------------------
    # PEER RECOVERY
    # --------------------------------------------------

    def _load_persistent_peers(self):

        if self.storage_engine is None:
            return

        try:
            peers = self.storage_engine.list_network_peers()

            if not isinstance(peers, (list, tuple)):
                return

            for peer in peers:

                if not isinstance(peer, dict):
                    continue

                peer_id = self.normalize_peer_id(peer.get("peer_id"))
                endpoint = peer.get("endpoint")
                status = peer.get("status")

                if peer_id is None:
                    continue

                if not self.validate_endpoint(endpoint):
                    continue

                if status not in {"TRUSTED", "REVOKED"}:
                    continue

                registered_at = peer.get("registered_at")
                updated_at = peer.get("updated_at")

                self.trusted_peers[peer_id] = {
                    "peer_id": peer_id,
                    "endpoint": endpoint.strip(),
                    "status": status,
                    "registered_at": (
                        int(registered_at)
                        if isinstance(registered_at, (int, float))
                        and not isinstance(registered_at, bool)
                        else registered_at
                    ),
                    "updated_at": (
                        int(updated_at)
                        if isinstance(updated_at, (int, float))
                        and not isinstance(updated_at, bool)
                        else updated_at
                    ),
                }

        except Exception:
            # Storage recovery failure must not crash initialization.
            return

    # --------------------------------------------------
    # VALIDATION
    # --------------------------------------------------

    @staticmethod
    def validate_peer_identity(peer_id, *, allow_zero: bool = False):

        if not isinstance(peer_id, str):
            return False

        cleaned = peer_id.strip()

        if len(cleaned) != 42:
            return False

        if not re.fullmatch(r"0x[a-fA-F0-9]{40}", cleaned):
            return False

        if not allow_zero and cleaned.lower() == ZERO_PEER_ID:
            return False

        return True

    @staticmethod
    def validate_endpoint(endpoint):

        if not isinstance(endpoint, str):
            return False

        if not endpoint or endpoint != endpoint.strip():
            return False

        if any(
            ord(char) < 32 or ord(char) == 127
            for char in endpoint
        ):
            return False

        try:

            parsed = urlparse(endpoint)

            if parsed.scheme not in {"http", "https"}:
                return False

            if not parsed.hostname:
                return False

            if parsed.username or parsed.password:
                return False

            if parsed.query or parsed.fragment:
                return False

            if parsed.path not in {"", "/"}:
                return False

            port = parsed.port

            if port is not None and not 1 <= port <= 65535:
                return False

            hostname = parsed.hostname.lower()

            if not hostname:
                return False

            # Validate IP addresses when hostname is an IP.
            try:
                ipaddress.ip_address(hostname)

            except ValueError:

                if len(hostname) > 253:
                    return False

                labels = hostname.rstrip(".").split(".")

                if not labels:
                    return False

                for label in labels:

                    if not label:
                        return False

                    if len(label) > 63:
                        return False

                    if label.startswith("-") or label.endswith("-"):
                        return False

                    if not re.fullmatch(
                        r"[a-z0-9-]+",
                        label
                    ):
                        return False

            return True

        except (ValueError, TypeError, AttributeError):

            return False

    # --------------------------------------------------
    # EVENT LOGGING
    # --------------------------------------------------

    def _record_event(
        self,
        event_type,
        peer_id,
        details=None
    ):

        normalized_id = (
            peer_id.strip().lower()
            if isinstance(peer_id, str)
            else str(peer_id)
        )

        event = {
            "event_type": event_type,
            "peer_id": normalized_id,
            "details": copy.deepcopy(details or {}),
            "timestamp": self._now_ts()
        }

        self.security_events.append(event)

        # Persistent storage event logging.
        if self.storage_engine is not None:

            try:
                self.storage_engine.log_network_event(
                    event_type,
                    normalized_id,
                    event["details"]
                )

            except Exception:
                pass

        # Audit logging.
        if self.audit_engine is not None:

            record_method = getattr(
                self.audit_engine,
                "record_event",
                None
            )

            if callable(record_method):

                try:
                    record_method(
                        event_type=event_type,
                        details=copy.deepcopy(event)
                    )

                except Exception:
                    pass

        return copy.deepcopy(event)

    def _record_persistent_event_locally(
        self,
        event_type,
        peer_id,
        details=None
    ):

        """
        Record an event locally and in the audit engine.

        The storage engine has already recorded persistent
        registration/revocation events. Therefore this method
        must not call storage_engine.log_network_event().
        """

        normalized_id = (
            peer_id.strip().lower()
            if isinstance(peer_id, str)
            else str(peer_id)
        )

        event = {
            "event_type": event_type,
            "peer_id": normalized_id,
            "details": copy.deepcopy(details or {}),
            "timestamp": self._now_ts()
        }

        self.security_events.append(event)

        if self.audit_engine is not None:

            record_method = getattr(
                self.audit_engine,
                "record_event",
                None
            )

            if callable(record_method):

                try:
                    record_method(
                        event_type=event_type,
                        details=copy.deepcopy(event)
                    )

                except Exception:
                    pass

        return copy.deepcopy(event)

    # --------------------------------------------------
    # PEER REGISTRATION
    # --------------------------------------------------

    def register_peer(self, peer_id, endpoint):

        if not self.validate_peer_identity(peer_id):

            self._record_event(
                "INVALID_PEER_IDENTITY",
                str(peer_id)
            )

            return {
                "success": False,
                "error": "Invalid peer identity"
            }

        normalized_id = peer_id.strip().lower()

        if not self.validate_endpoint(endpoint):

            self._record_event(
                "INVALID_PEER_ENDPOINT",
                normalized_id
            )

            return {
                "success": False,
                "error": "Invalid peer endpoint"
            }

        clean_endpoint = endpoint.strip()

        existing_peer = self.trusted_peers.get(normalized_id)

        if existing_peer is not None:

            self._record_event(
                "DUPLICATE_PEER",
                normalized_id
            )

            return {
                "success": False,
                "error": "Peer already registered"
            }

        registered_at = self._now_ts()
        updated_at = registered_at

        if self.storage_engine is not None:

            try:

                existing_peer = self.storage_engine.get_network_peer(
                    normalized_id
                )

                if existing_peer is not None:

                    self.trusted_peers[normalized_id] = {
                        "peer_id": normalized_id,
                        "endpoint": existing_peer["endpoint"],
                        "status": existing_peer["status"],
                        "registered_at": existing_peer["registered_at"],
                        "updated_at": existing_peer["updated_at"]
                    }

                    self._record_event(
                        "DUPLICATE_PEER",
                        normalized_id
                    )

                    return {
                        "success": False,
                        "error": "Peer already registered"
                    }

                self.storage_engine.save_network_peer(
                    normalized_id,
                    clean_endpoint
                )

                saved_peer = self.storage_engine.get_network_peer(
                    normalized_id
                )

                if not isinstance(saved_peer, dict):
                    raise RuntimeError(
                        "Peer persistence verification failed"
                    )

                registered_at = saved_peer["registered_at"]
                updated_at = saved_peer["updated_at"]

            except Exception:

                self._record_event(
                    "PEER_STORAGE_ERROR",
                    normalized_id
                )

                return {
                    "success": False,
                    "error": "Peer persistence failed"
                }

        self.trusted_peers[normalized_id] = {
            "peer_id": normalized_id,
            "endpoint": clean_endpoint,
            "status": "TRUSTED",
            "registered_at": registered_at,
            "updated_at": updated_at
        }

        if self.storage_engine is not None:

            self._record_persistent_event_locally(
                "PEER_REGISTERED",
                normalized_id
            )

        else:

            self._record_event(
                "PEER_REGISTERED",
                normalized_id
            )

        return {
            "success": True,
            "peer_id": normalized_id,
            "status": "TRUSTED"
        }

    # --------------------------------------------------
    # PEER REVOCATION
    # --------------------------------------------------

    def revoke_peer(self, peer_id):

        normalized_id = self.normalize_peer_id(peer_id)
        lookup_id = normalized_id if normalized_id is not None else str(peer_id)

        peer = self.trusted_peers.get(lookup_id)

        if peer is None:

            self._record_event(
                "UNKNOWN_PEER_REVOCATION",
                lookup_id
            )

            return {
                "success": False,
                "error": "Peer not found"
            }

        if peer["status"] == "REVOKED":

            return {
                "success": False,
                "error": "Peer already revoked"
            }

        updated_at = self._now_ts()

        if self.storage_engine is not None:

            try:

                success = self.storage_engine.revoke_network_peer(
                    normalized_id
                )

                if not success:

                    return {
                        "success": False,
                        "error": "Peer persistence update failed"
                    }

                saved_peer = self.storage_engine.get_network_peer(
                    normalized_id
                )

                if not isinstance(saved_peer, dict):
                    raise RuntimeError(
                        "Peer update verification failed"
                    )

                updated_at = saved_peer["updated_at"]

            except Exception:

                self._record_event(
                    "PEER_STORAGE_ERROR",
                    normalized_id,
                    {"operation": "revoke"}
                )

                return {
                    "success": False,
                    "error": "Peer persistence update failed"
                }

        peer["status"] = "REVOKED"
        peer["updated_at"] = updated_at

        if self.storage_engine is not None:

            self._record_persistent_event_locally(
                "PEER_REVOKED",
                normalized_id
            )

        else:

            self._record_event(
                "PEER_REVOKED",
                normalized_id
            )

        return {
            "success": True,
            "peer_id": normalized_id,
            "status": "REVOKED"
        }

    # --------------------------------------------------
    # PEER STATUS
    # --------------------------------------------------

    def is_trusted_peer(self, peer_id):

        normalized_id = self.normalize_peer_id(peer_id)
        if normalized_id is None:
            return False

        peer = self.trusted_peers.get(normalized_id)

        return bool(
            peer
            and peer.get("status") == "TRUSTED"
        )

    def get_peer(self, peer_id):

        normalized_id = self.normalize_peer_id(peer_id)
        if normalized_id is None:
            return None

        peer = self.trusted_peers.get(normalized_id)

        if peer is None:
            return None

        return copy.deepcopy(peer)

    def list_peers(self):

        return copy.deepcopy(
            list(self.trusted_peers.values())
        )

    # --------------------------------------------------
    # SECURITY EVENTS
    # --------------------------------------------------

    def get_security_events(self):

        return copy.deepcopy(
            self.security_events
        )

    # --------------------------------------------------
    # ENGINE INFORMATION
    # --------------------------------------------------

    def engine_info(self):

        return {
            "engine": "VOIN Network Security Engine",
            "version": self.VERSION,
            "chain_id": get_network_context()["chain_id"],
            "peer_identity_validation": True,
            "trusted_peer_management": True,
            "endpoint_validation": True,
            "duplicate_peer_protection": True,
            "security_event_logging": True,
            "persistent_peer_storage": (
                self.storage_engine is not None
            ),
            "peer_recovery": (
                self.storage_engine is not None
            ),
            "p2p_network": False,
            "status": get_network_context()["status"]
        }
