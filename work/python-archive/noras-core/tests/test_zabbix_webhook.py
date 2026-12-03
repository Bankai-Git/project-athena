import unittest
from datetime import UTC, datetime
from zoneinfo import ZoneInfo

from pydantic import ValidationError

from app.events.service import EventService
from app.integrations.zabbix import ZabbixWebhookInput, is_authorized, to_event_input
from test_event_service import MemoryEventRepository

BANGKOK = ZoneInfo("Asia/Bangkok")


def alert(**overrides) -> ZabbixWebhookInput:
    data = {
        "event_id": "1234",
        "event_value": "1",
        "event_update": False,
        "event_date": "2026.11.24",
        "event_time": "18:30:00",
        "recovery_date": "",
        "recovery_time": "",
        "update_date": "",
        "update_time": "",
        "event_name": "Interface Gi0/1(uplink): Link down",
        "severity": "Average",
        "nseverity": 3,
        "opdata": "Current state: down",
        "tags": [{"tag": "interface", "value": "Gi0/1"}],
        "host": "core-sw-01",
        "host_name": "Core Switch 01",
        "host_ip": "10.0.0.2",
        "trigger_id": "20001",
        "update_action": "",
        "update_message": "",
    }
    data.update(overrides)
    return ZabbixWebhookInput.model_validate(data)


class ZabbixMappingTests(unittest.TestCase):
    def test_problem_maps_to_event_with_server_timezone(self):
        event = to_event_input(alert(), BANGKOK)
        self.assertEqual(event.source, "zabbix")
        self.assertEqual(event.source_event_id, "1234:problem")
        self.assertEqual(event.event_type, "zabbix.problem")
        self.assertEqual(event.occurred_at, datetime(2026, 11, 24, 11, 30, tzinfo=UTC))
        self.assertEqual(event.payload["host"]["technical_name"], "core-sw-01")
        self.assertEqual(event.payload["severity_level"], 3)
        self.assertEqual(event.payload["evidence_trust"], "untrusted_external")

    def test_recovery_uses_recovery_time_and_separate_identity(self):
        event = to_event_input(
            alert(event_value="0", recovery_date="2026.11.24", recovery_time="18:45:10"),
            BANGKOK,
        )
        self.assertEqual(event.source_event_id, "1234:recovery")
        self.assertEqual(event.event_type, "zabbix.recovery")
        self.assertEqual(event.occurred_at, datetime(2026, 11, 24, 11, 45, 10, tzinfo=UTC))

    def test_update_identity_includes_update_time(self):
        first = to_event_input(
            alert(event_update=True, update_date="2026.11.24", update_time="19:00:00",
                  update_action="acknowledged", update_message="checking"),
            BANGKOK,
        )
        second = to_event_input(
            alert(event_update=True, update_date="2026.11.24", update_time="19:05:00"),
            BANGKOK,
        )
        self.assertEqual(first.event_type, "zabbix.problem_update")
        self.assertNotEqual(first.source_event_id, second.source_event_id)
        self.assertEqual(first.payload["update"]["action"], "acknowledged")

    def test_webhook_retry_is_deduplicated(self):
        service = EventService(MemoryEventRepository())
        first, created = service.ingest(to_event_input(alert(), BANGKOK))
        replay, replay_created = service.ingest(to_event_input(alert(), BANGKOK))
        self.assertTrue(created)
        self.assertFalse(replay_created)
        self.assertEqual(first.event_id, replay.event_id)

    def test_invalid_alert_is_rejected(self):
        with self.assertRaises(ValidationError):
            alert(event_id="12; DROP")
        with self.assertRaises(ValidationError):
            alert(event_date="24/11/2026")
        with self.assertRaises(ValidationError):
            alert(unexpected="field")


class ZabbixAuthorizationTests(unittest.TestCase):
    def test_bearer_token_must_match(self):
        self.assertTrue(is_authorized("Bearer secret-token", "secret-token"))
        self.assertTrue(is_authorized("bearer secret-token", "secret-token"))
        self.assertFalse(is_authorized("Bearer wrong", "secret-token"))
        self.assertFalse(is_authorized("Basic secret-token", "secret-token"))
        self.assertFalse(is_authorized(None, "secret-token"))

    def test_unconfigured_token_rejects_everything(self):
        self.assertFalse(is_authorized("Bearer ", ""))
        self.assertFalse(is_authorized("Bearer anything", ""))


if __name__ == "__main__":
    unittest.main()
