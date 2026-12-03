import hashlib
import json
from datetime import UTC, datetime
from uuid import uuid4

from app.events.domain import EventRepository, StoredEvent
from app.events.schemas import EventInput


class EventService:
    def __init__(self, repository: EventRepository) -> None:
        self._repository = repository

    def ingest(self, event: EventInput) -> tuple[StoredEvent, bool]:
        canonical_data = event.model_dump(mode="json")
        serialized = json.dumps(
            canonical_data,
            sort_keys=True,
            separators=(",", ":"),
            ensure_ascii=False,
        ).encode("utf-8")
        fingerprint = hashlib.sha256(serialized).hexdigest()
        stored = StoredEvent(
            event_id=uuid4(),
            source=event.source,
            source_event_id=event.source_event_id,
            event_type=event.event_type,
            occurred_at=event.occurred_at,
            received_at=datetime.now(UTC),
            payload=event.payload,
            fingerprint=fingerprint,
        )
        return self._repository.store_if_new(stored)
