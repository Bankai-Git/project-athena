from dataclasses import dataclass
from datetime import UTC, datetime
from typing import Any, Mapping
from pydantic import BaseModel, ConfigDict, Field, field_validator


SYSLOG_SEVERITY = {
    0: "critical",
    1: "critical",
    2: "critical",
    3: "high",
    4: "medium",
    5: "low",
    6: "low",
    7: "low",
}


@dataclass(frozen=True, slots=True)
class NormalizedLog:
    source: str
    timestamp: datetime
    timestamp_quality: str
    severity: str
    facility: str | None
    process: str | None
    message: str
    attributes: dict[str, Any]


class SelectedLogInput(BaseModel):
    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    source: str = Field(min_length=1, max_length=128)
    source_event_id: str = Field(min_length=1, max_length=256)
    occurred_at: datetime
    event_type: str = Field(min_length=1, max_length=128)
    severity: str = Field(min_length=1, max_length=16)
    message: str = Field(max_length=20000)
    evidence_reference: str = Field(min_length=1, max_length=2048)
    timestamp_quality: str = Field(min_length=1, max_length=32)
    attributes: dict[str, Any] = Field(default_factory=dict)

    @field_validator("occurred_at")
    @classmethod
    def require_timezone(cls, value: datetime) -> datetime:
        if value.tzinfo is None or value.utcoffset() is None:
            raise ValueError("occurred_at must include a timezone.")
        return value.astimezone(UTC)


def _parse_timestamp(value: object) -> datetime | None:
    if isinstance(value, datetime):
        parsed = value
    elif isinstance(value, str):
        try:
            parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
        except ValueError:
            return None
    else:
        return None
    if parsed.tzinfo is None or parsed.utcoffset() is None:
        return None
    return parsed.astimezone(UTC)


def normalize_log(record: Mapping[str, object], *, received_at: datetime | None = None) -> NormalizedLog:
    """Normalize one selected syslog record; preserve source fields as untrusted data."""
    received = (received_at or datetime.now(UTC)).astimezone(UTC)
    timestamp = _parse_timestamp(record.get("timestamp")) or _parse_timestamp(record.get("time"))
    timestamp_quality = "source" if timestamp is not None else "collector_received"
    timestamp = timestamp or received

    source_value = record.get("source_address") or record.get("host")
    source = str(source_value).strip() if source_value is not None else "unknown"
    pri = record.get("severity", record.get("pri"))
    try:
        numeric_severity = int(pri) if pri is not None else -1
        severity = SYSLOG_SEVERITY.get(numeric_severity, "unknown")
    except (TypeError, ValueError):
        severity = "unknown"

    known_fields = {"source_address", "host", "timestamp", "time", "severity", "pri", "facility", "ident", "pid", "message"}
    attributes = {str(key): value for key, value in record.items() if key not in known_fields}
    return NormalizedLog(
        source=source or "unknown",
        timestamp=timestamp,
        timestamp_quality=timestamp_quality,
        severity=severity,
        facility=str(record["facility"]) if record.get("facility") is not None else None,
        process=str(record["ident"]) if record.get("ident") is not None else None,
        message=str(record.get("message", "")),
        attributes=attributes,
    )
