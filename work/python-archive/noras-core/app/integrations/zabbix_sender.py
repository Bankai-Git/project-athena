"""Minimal Zabbix sender (trapper protocol) - Core pushes a value to a trapper item at once.

Used for the switches' error-level syslog (2026-11-26): the trapper item `noras.syslog.alert`
accepts values only from container "core" (item setting "allowed hosts").
"""

import json
import socket
import struct


class ZabbixSenderError(Exception):
    """The server did not accept the value."""


def _packet(payload: dict) -> bytes:
    body = json.dumps(payload).encode()
    return b"ZBXD\x01" + struct.pack("<Q", len(body)) + body


def send(server: str, port: int, host: str, key: str, value: str, *, timeout: float = 5) -> dict:
    with socket.create_connection((server, port), timeout=timeout) as sock:
        sock.sendall(_packet({"request": "sender data",
                              "data": [{"host": host, "key": key, "value": value}]}))
        head = sock.recv(13)
        if len(head) < 13 or not head.startswith(b"ZBXD"):
            raise ZabbixSenderError("unexpected answer from Zabbix")
        size = struct.unpack("<Q", head[5:13])[0]
        data = b""
        while len(data) < size:
            chunk = sock.recv(size - len(data))
            if not chunk:
                break
            data += chunk
    answer = json.loads(data or b"{}")
    info = str(answer.get("info", ""))
    if answer.get("response") != "success" or "processed: 1" not in info:
        raise ZabbixSenderError(f"Zabbix did not process the value: {info or answer}")
    return answer


def send_many(server: str, port: int, values: list[tuple[str, str, str]], *, timeout: float = 10) -> str:
    """Several values in one request ([(host, key, value)]). Returns Zabbix's info line
    ("processed: n; failed: m; ..."); values for items that do not exist yet just fail."""
    with socket.create_connection((server, port), timeout=timeout) as sock:
        sock.sendall(_packet({"request": "sender data",
                              "data": [{"host": h, "key": k, "value": v} for h, k, v in values]}))
        head = sock.recv(13)
        if len(head) < 13 or not head.startswith(b"ZBXD"):
            raise ZabbixSenderError("unexpected answer from Zabbix")
        size = struct.unpack("<Q", head[5:13])[0]
        data = b""
        while len(data) < size:
            chunk = sock.recv(size - len(data))
            if not chunk:
                break
            data += chunk
    answer = json.loads(data or b"{}")
    if answer.get("response") != "success":
        raise ZabbixSenderError(f"Zabbix refused the values: {answer}")
    return str(answer.get("info", ""))
