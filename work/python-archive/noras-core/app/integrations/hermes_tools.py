"""Client for hermes-tools (SERVER UBUNTU 1): fixed, read-only, redacted data tools."""

import json
import urllib.error
import urllib.request
from typing import Any


class HermesToolsError(Exception):
    """A data tool could not answer."""


class HermesToolsClient:
    def __init__(self, base_url: str, token: str, *, timeout: float = 60) -> None:
        self._base = base_url.rstrip("/")
        self._token = token
        self._timeout = timeout

    def call(self, name: str, args: dict[str, Any]) -> str:
        """Return the tool's redacted result text."""
        request = urllib.request.Request(
            f"{self._base}/tools/{name}", json.dumps(args).encode(),
            headers={"Content-Type": "application/json", "Authorization": f"Bearer {self._token}"})
        try:
            with urllib.request.urlopen(request, timeout=self._timeout) as response:
                return str(json.load(response)["result"])
        except urllib.error.HTTPError as exc:
            try:
                detail = json.load(exc).get("error", "")
            except ValueError:
                detail = ""
            raise HermesToolsError(f"hermes-tools {name}: HTTP {exc.code} {detail}".strip()) from exc
        except (urllib.error.URLError, TimeoutError, OSError, ValueError, KeyError) as exc:
            raise HermesToolsError(f"hermes-tools {name}: {exc.__class__.__name__}") from exc
