"""Discord bot "N.O.R.A.S. AI": the administrator channel since 2026-11-25 (user decision).

LINE (300 messages a month per member) and Teams (the university tenant does not allow
bots) were dropped. The bot posts to one channel through the Discord REST API, outbound
HTTPS only. There is no per-month quota, only a short rate limit (HTTP 429 with
`retry_after`). Every text is masked before it leaves the host.

Fitted to Discord's limits (user request "fit Discord as well as possible"):
* An embed description holds at most 4,096 characters, the title 256, and one message
  at most 10 embeds and 6,000 characters in total. A long report is split at line breaks
  into several embeds, and into several messages when needed, so nothing is cut off.
* Discord markdown in our text (`*`, `_`, `~`, `|`, `` ` ``, and `>`, `#`, `-` at the start
  of a line) is escaped, so host or item names such as `hermes_tools` render as written.
* Every embed carries a timestamp, which Discord shows in the reader's local time.
* Mentions are disabled (`allowed_mentions: none`), so text can never ping anyone.
"""

import json
import re
import time
import urllib.error
import urllib.request
from datetime import UTC, datetime

from app.analysis.sanitize import mask

API = "https://discord.com/api/v10"
TITLE_LIMIT, DESC_LIMIT, EMBEDS_PER_MESSAGE, MESSAGE_LIMIT = 256, 4096, 10, 6000
USER_AGENT = "DiscordBot (https://example.invalid/noras, 1.0)"
COLOR = 0x5865F2

_INLINE = re.compile(r"([\\*_~`|])")
_LINE_START = re.compile(r"^(\s*)([>#\-])", re.M)
_NUMBERED = re.compile(r"^(\s*\d+)\.(\s)", re.M)


def escape_markdown(text: str) -> str:
    text = _INLINE.sub(r"\\\1", text)
    text = _LINE_START.sub(lambda m: m.group(1) + "\\" + m.group(2), text)
    return _NUMBERED.sub(lambda m: m.group(1) + "\\." + m.group(2), text)


def _chunks(lines: list[str], limit: int) -> list[str]:
    """Join lines into blocks of at most `limit` characters, splitting only at line
    breaks (a single over-long line is cut hard)."""
    blocks, current = [], ""
    for line in lines:
        while len(line) > limit:
            if current:
                blocks.append(current)
                current = ""
            blocks.append(line[:limit])
            line = line[limit:]
        candidate = f"{current}\n{line}" if current else line
        if len(candidate) > limit:
            blocks.append(current)
            current = line
        else:
            current = candidate
    if current:
        blocks.append(current)
    return blocks or [" "]


def build_messages(text: str, title: str | None = None, *, color: int = COLOR,
                   now: datetime | None = None) -> list[dict]:
    """The message payloads (in order) for one report."""
    lines = mask(text).splitlines()
    if title is None and lines:
        title, lines = lines[0], lines[1:]
    title = escape_markdown(title or "N.O.R.A.S.")
    if len(title) > TITLE_LIMIT:
        title = title[:TITLE_LIMIT - 1] + "…"
    stamp = (now or datetime.now(UTC)).isoformat(timespec="seconds")
    blocks = _chunks([escape_markdown(line) for line in lines], DESC_LIMIT)

    messages, embeds, size = [], [], 0
    for n, block in enumerate(blocks):
        embed = {"description": block, "color": color, "timestamp": stamp}
        cost = len(block)
        if n == 0:
            embed["title"] = title
            cost += len(title)
        elif not embeds:  # first embed of a follow-up message
            embed["title"] = "(ต่อ)"
            cost += 4
        if embeds and (len(embeds) == EMBEDS_PER_MESSAGE or size + cost > MESSAGE_LIMIT):
            messages.append(embeds)
            embeds, size = [], 0
            embed.setdefault("title", "(ต่อ)")
            cost = len(block) + len(embed["title"])
        embeds.append(embed)
        size += cost
    messages.append(embeds)
    return [{"embeds": e, "allowed_mentions": {"parse": []}} for e in messages]


class DiscordNotifier:
    def __init__(self, token: str, channel_id: str, *, timeout: float = 20) -> None:
        self._token, self._channel = token.strip(), channel_id.strip()
        self._timeout = timeout

    def send(self, text: str, title: str | None = None) -> None:
        if not (self._token and self._channel.isdigit()):
            raise RuntimeError("DISCORD_BOT_TOKEN / DISCORD_CHANNEL_ID are not set")
        for payload in build_messages(text, title):
            self._post(json.dumps(payload).encode())

    def send_components(self, text: str, components: list[dict]) -> None:
        """One message with buttons (the make-up question, sessions.py)."""
        if not (self._token and self._channel.isdigit()):
            raise RuntimeError("DISCORD_BOT_TOKEN / DISCORD_CHANNEL_ID are not set")
        payload = build_messages(text)[0]
        payload["components"] = components
        self._post(json.dumps(payload).encode())

    def _post(self, body: bytes) -> None:
        for attempt in range(4):
            request = urllib.request.Request(
                f"{API}/channels/{self._channel}/messages", body,
                headers={"Content-Type": "application/json", "User-Agent": USER_AGENT,
                         "Authorization": f"Bot {self._token}"})
            try:
                with urllib.request.urlopen(request, timeout=self._timeout):
                    return
            except urllib.error.HTTPError as exc:
                if exc.code != 429 or attempt == 3:
                    raise RuntimeError(f"Discord HTTP {exc.code}") from None
                try:
                    wait = float(json.load(exc).get("retry_after", 2))
                except ValueError:
                    wait = 2.0
                time.sleep(min(wait, 30))
