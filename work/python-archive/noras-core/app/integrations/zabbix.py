"""Map Zabbix webhook alerts into Core Events.

Zabbix polls network devices over SNMP and evaluates triggers. When an Action
fires, the N.O.R.A.S. webhook media type posts the alert here. Every field is
treated as untrusted evidence from an external system.
"""

import hmac
from datetime import datetime
from typing import Literal
from zoneinfo import ZoneInfo

from pydantic import BaseModel, ConfigDict, Field, field_validator

from app.events.schemas import EventInput

ZABBIX_SOURCE = "zabbix"
ZABBIX_DATE_FORMAT = "%Y.%m.%d %H:%M:%S"


class ZabbixTag(BaseModel):
    model_config = ConfigDict(extra="ignore", str_strip_whitespace=True)

    tag: str = Field(max_length=256)
    value: str = Field(default="", max_length=256)


class ZabbixWebhookInput(BaseModel):
    """Body sent by `zabbix/media-types/noras-core-webhook.yaml`."""

    model_config = ConfigDict(extra="forbid", str_strip_whitespace=True)

    event_id: str = Field(pattern=r"^\d{1,20}$")
    event_value: Literal["0", "1"]
    event_update: bool = False
    event_date: str = Field(pattern=r"^\d{4}\.\d{2}\.\d{2}$")
    event_time: str = Field(pattern=r"^\d{2}:\d{2}:\d{2}$")
    recovery_date: str | None = Field(default=None, pattern=r"^\d{4}\.\d{2}\.\d{2}$")
    recovery_time: str | None = Field(default=None, pattern=r"^\d{2}:\d{2}:\d{2}$")
    update_date: str | None = Field(default=None, pattern=r"^\d{4}\.\d{2}\.\d{2}$")
    update_time: str | None = Field(default=None, pattern=r"^\d{2}:\d{2}:\d{2}$")
    event_name: str = Field(min_length=1, max_length=2048)
    severity: str = Field(default="", max_length=64)
    nseverity: int = Field(ge=0, le=5)
    opdata: str = Field(default="", max_length=2048)
    tags: list[ZabbixTag] = Field(default_factory=list, max_length=100)
    host: str = Field(min_length=1, max_length=256)
    host_name: str = Field(default="", max_length=256)
    host_ip: str = Field(default="", max_length=64)
    trigger_id: str = Field(default="", pattern=r"^\d{0,20}$")
    update_action: str = Field(default="", max_length=256)
    update_message: str = Field(default="", max_length=2048)

    @field_validator(
        "recovery_date", "recovery_time", "update_date", "update_time", mode="before"
    )
    @classmethod
    def blank_is_missing(cls, value: object) -> object:
        if isinstance(value, str) and not value.strip():
            return None
        return value


def is_authorized(authorization: str | None, expected_token: str) -> bool:
    """Check `Authorization: Bearer <token>` in constant time."""
    if not expected_token or not authorization:
        return False
    scheme, _, supplied = authorization.partition(" ")
    if scheme.lower() != "bearer" or not supplied:
        return False
    return hmac.compare_digest(supplied.strip().encode(), expected_token.encode())


def _timestamp(date_text: str, time_text: str, zone: ZoneInfo) -> datetime:
    naive = datetime.strptime(f"{date_text} {time_text}", ZABBIX_DATE_FORMAT)
    return naive.replace(tzinfo=zone)


def to_event_input(alert: ZabbixWebhookInput, zone: ZoneInfo) -> EventInput:
    """Convert one webhook delivery into a deduplicable Core Event.

    Zabbix `{EVENT.DATE}`/`{EVENT.TIME}` carry no offset, so `zone` must match
    the Zabbix server timezone (`ZABBIX_TIMEZONE`).
    """
    started_at = _timestamp(alert.event_date, alert.event_time, zone)
    if alert.event_update:
        kind = "problem_update"
        occurred_at = (
            _timestamp(alert.update_date, alert.update_time, zone)
            if alert.update_date and alert.update_time
            else started_at
        )
        source_event_id = f"{alert.event_id}:update:{occurred_at.isoformat()}"
    elif alert.event_value == "1":
        kind = "problem"
        occurred_at = started_at
        source_event_id = f"{alert.event_id}:problem"
    else:
        kind = "recovery"
        occurred_at = (
            _timestamp(alert.recovery_date, alert.recovery_time, zone)
            if alert.recovery_date and alert.recovery_time
            else started_at
        )
        source_event_id = f"{alert.event_id}:recovery"

    payload: dict[str, object] = {
        "zabbix_event_id": alert.event_id,
        "status": kind,
        "problem_started_at": started_at.isoformat(),
        "name": alert.event_name,
        "severity": alert.severity,
        "severity_level": alert.nseverity,
        "operational_data": alert.opdata,
        "tags": [tag.model_dump() for tag in alert.tags],
        "host": {
            "technical_name": alert.host,
            "visible_name": alert.host_name,
            "ip": alert.host_ip,
        },
        "trigger_id": alert.trigger_id,
        "evidence_trust": "untrusted_external",
    }
    if alert.event_update:
        payload["update"] = {
            "action": alert.update_action,
            "message": alert.update_message,
        }

    return EventInput(
        source=ZABBIX_SOURCE,
        source_event_id=source_event_id,
        event_type=f"zabbix.{kind}",
        occurred_at=occurred_at,
        payload=payload,
    )
