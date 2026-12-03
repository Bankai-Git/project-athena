"""Any OpenAI-compatible chat API used as the external AI (user decision 2026-11-25).

Nothing here is specific to one provider: the base URL, model and key come from
EXTERNAL_AI_* settings, so the external AI can always be swapped or removed
(EXTERNAL_AI_ENABLED=false keeps the whole analysis on the host).
"""

import json
import time
import urllib.error
import urllib.request
from typing import Any


# Pauses before retrying a transient failure (network error, 429, 5xx); then fall back.
RETRY_PAUSES = (2.0, 5.0)


class ExternalAIError(Exception):
    """The external AI did not answer usefully; Core falls back to local Hermes."""


class ExternalAIClient:
    def __init__(self, base_url: str, api_key: str, model: str, *, timeout: float = 120) -> None:
        # Data may only leave the host encrypted (user requirement 2026-11-25).
        self.encrypted = base_url.strip().lower().startswith("https://")
        self._url = base_url.rstrip("/") + "/chat/completions"
        self._key = api_key
        self.model = model
        self._timeout = timeout

    def chat(self, messages: list[dict[str, Any]], tools: list[dict[str, Any]] | None = None,
             tool_choice: str = "auto", *, max_tokens: int = 1500,
             temperature: float = 0.3) -> dict:
        """Return the assistant message (may hold `tool_calls`)."""
        if not self.encrypted:
            raise ExternalAIError("refusing to send: EXTERNAL_AI_BASE_URL is not https://")
        body: dict[str, Any] = {"model": self.model, "messages": messages,
                                "temperature": temperature, "max_tokens": max_tokens}
        if tools:
            body["tools"] = tools
            body["tool_choice"] = tool_choice
        payload = json.dumps(body).encode()
        data = None
        for pause in RETRY_PAUSES + (None,):
            request = urllib.request.Request(self._url, payload, headers={
                "Content-Type": "application/json", "Authorization": f"Bearer {self._key}"})
            try:
                with urllib.request.urlopen(request, timeout=self._timeout) as response:
                    data = json.load(response)
                break
            except urllib.error.HTTPError as exc:
                error = f"external AI HTTP {exc.code}"
                retry = exc.code == 429 or exc.code >= 500
            except (urllib.error.URLError, TimeoutError, OSError) as exc:
                # Seen 2026-11-25: one transient URLError mid-analysis; the next call worked.
                reason = getattr(exc, "reason", exc)
                error = f"external AI request failed: {exc.__class__.__name__} ({reason})"[:200]
                retry = True
            except ValueError as exc:
                raise ExternalAIError("external AI sent invalid JSON") from exc
            if not retry or pause is None:
                raise ExternalAIError(error)
            time.sleep(pause)
        try:
            return dict(data["choices"][0]["message"])
        except (KeyError, IndexError, TypeError) as exc:
            raise ExternalAIError("external AI response has no message") from exc
