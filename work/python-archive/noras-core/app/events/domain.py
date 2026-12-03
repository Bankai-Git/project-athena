from dataclasses import dataclass
from datetime import datetime
from typing import Protocol
from uuid import UUID


class EventConflictError(Exception):
    """An idempotency key was reused with different event data."""


@dataclass(frozen=True, slots=True)
class StoredEvent:
    event_id: UUID
    source: str
    source_event_id: str
    event_type: str
    occurred_at: datetime
    received_at: datetime
    payload: dict[str, object]
    fingerprint: str


class EventRepository(Protocol):
    def store_if_new(self, event: StoredEvent) -> tuple[StoredEvent, bool]: ...
