"""Remove secrets from text before it leaves the host (Core's own layer).

hermes-tools redacts its answers too; Core applies this again to everything it sends
to the external AI, so one missed pattern in either place is not enough to leak.
"""

import re

_PATTERNS = [
    # keyword followed by a value: password=x, secret 5 <hash>, community: "x", ...
    re.compile(r"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|authpass\w*|privpass\w*|"
               r"community|psk|key-string|pre-shared-key)\b(\s*[:=]\s*|\s+(?:[0-9]\s+)?)"
               r"(\"[^\"]*\"|'[^']*'|\S+)"),
    re.compile(r"(?i)\b(snmp-server\s+(?:community|user|host)\s+)(\S+(?:\s+\S+){0,8})"),
    re.compile(r"(?i)\bbearer\s+[A-Za-z0-9._~+/-]{8,}=*"),
    re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----.*?-----END [A-Z ]*PRIVATE KEY-----", re.S),
    re.compile(r"\b(?:eyJ[A-Za-z0-9_-]{10,}\.){2}[A-Za-z0-9_-]{10,}\b"),  # JWT
]
MARK = "[REDACTED]"


def redact(text: str) -> str:
    for pattern in _PATTERNS:
        if pattern.groups == 3:
            text = pattern.sub(lambda m: m.group(1) + m.group(2) + MARK, text)
        elif pattern.groups == 2:
            text = pattern.sub(lambda m: m.group(1) + MARK, text)
        else:
            text = pattern.sub(MARK, text)
    return text
