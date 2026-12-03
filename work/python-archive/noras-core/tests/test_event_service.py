from datetime import UTC, datetime
from uuid import uuid4

import unittest

from app.events.domain import EventConflictError, StoredEvent
from app.events.schemas import EventInput
from app.events.service import EventService


class MemoryEventRepository:
    def __init__(self):
        self.records: dict[tuple[str, str], StoredEvent] = {}

    def store_if_new(self, event: StoredEvent) -> tuple[StoredEvent, bool]:
        key = (event.source, event.source_event_id)
        existing = self.records.get(key)
        if existing is None:
            self.records[key] = event
            return event, True
        if existing.fingerprint != event.fingerprint:
            raise EventConflictError
        return existing, False


class EventServiceTests(unittest.TestCase):
    def setUp(self):
        self.repository = MemoryEventRepository()
        self.service = EventService(self.repository)

    def event(self, **overrides):
        data = {
            "source": "simulated-router",
            "source_event_id": "event-001",
            "event_type": "interface.state_change",
            "occurred_at": "2026-11-13T09:00:00+07:00",
            "payload": {"interface": "Gi0/1", "state": "down"},
        }
        data.update(overrides)
        return EventInput.model_validate(data)

    def test_new_event_is_stored(self):
        record, created = self.service.ingest(self.event())
        self.assertTrue(created)
        self.assertEqual(record.source, "simulated-router")
        self.assertEqual(record.occurred_at.tzinfo, UTC)
        self.assertEqual(len(self.repository.records), 1)

    def test_reordered_payload_is_same_event(self):
        first, created = self.service.ingest(self.event(payload={"a": 1, "b": 2}))
        replay, replay_created = self.service.ingest(self.event(payload={"b": 2, "a": 1}))
        self.assertTrue(created)
        self.assertFalse(replay_created)
        self.assertEqual(first.event_id, replay.event_id)

    def test_same_id_with_different_payload_conflicts(self):
        self.service.ingest(self.event())
        with self.assertRaises(EventConflictError):
            self.service.ingest(self.event(payload={"interface": "Gi0/1", "state": "up"}))

    def test_event_id_is_scoped_by_source(self):
        first, _ = self.service.ingest(self.event(source="router-a"))
        second, created = self.service.ingest(self.event(source="router-b"))
        self.assertTrue(created)
        self.assertNotEqual(first.event_id, second.event_id)

    def test_timestamp_without_timezone_is_invalid(self):
        with self.assertRaises(ValueError):
            self.event(occurred_at="2026-11-13T09:00:00")

    def test_unexpected_fields_are_rejected(self):
        with self.assertRaises(ValueError):
            self.event(unexpected="no")


if __name__ == "__main__":
    unittest.main()
