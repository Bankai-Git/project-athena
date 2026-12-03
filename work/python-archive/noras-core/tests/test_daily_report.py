import json
import unittest
from datetime import date

from app.analysis.daily_report import build

BASE = {"problems": 0, "by_severity": {}, "top_hosts": [], "resolved": 0, "avg_resolve_min": None,
        "open_now": [], "fixes": [], "changes": 0, "changes_by": [], "changed_names": [],
        "failed_logins": 0, "logins": [], "analyses": 0, "analyses_completed": 0,
        "analyses_failed": 0, "analyses_external": 0, "analyses_fallback": 0,
        "analysis_avg_min": None, "exam": None}


class DailyReportTests(unittest.TestCase):
    def test_quiet_day_still_reports(self):
        text = build(date(2026, 11, 26), BASE, {})
        self.assertIn("เมื่อวานปกติ", text)
        self.assertIn("ทุกบริการปกติ", text)
        self.assertNotIn("LINE", text)

    def test_busy_day_sections(self):
        data = {**BASE, "problems": 3, "by_severity": {3: 2, 1: 1}, "top_hosts": [("SW1", 3)],
                "resolved": 2, "avg_resolve_min": 14,
                "open_now": [{"host": "sw1", "name": "Link down", "severity": 3}],
                "fixes": [{"user": "Admin", "problem": "Link down", "message": "SFP replaced", "closed": True}],
                "changes": 4, "changes_by": [("Admin: update trigger", 4)], "changed_names": ["Link down"],
                "failed_logins": 2, "analyses": 3, "analyses_completed": 3, "analyses_external": 3,
                "analysis_avg_min": 2.8,
                "exam": {"status": "completed", "questions": 100, "correct": 81, "certified": True,
                         "skills": ["cisco-link-updown-flap"]}}
        text = build(date(2026, 11, 26), data, {"guard_blocked": 1, "typhoon": True})
        for must in ("เกิดใหม่ 3", "ปานกลาง 2", "ยังค้างอยู่ 1", "SFP replaced", "การเปลี่ยนแปลงใน Zabbix: 4",
                     "Typhoon 3", "81/100", "Typhoon รับรอง", "ไม่สำเร็จ 2", "Typhoon ✅"):
            self.assertIn(must, text)
        self.assertNotIn("เมื่อวานปกติ", text)
        self.assertLessEqual(len(text), 4900)


if __name__ == "__main__":
    unittest.main()


class DailyReportRetryTests(unittest.TestCase):
    def test_failed_send_retries_every_few_minutes_without_giving_up(self):
        from datetime import UTC, date, datetime, timedelta
        from types import SimpleNamespace
        from unittest import mock

        import app.analysis.daily_report as mod

        row = SimpleNamespace(report="สรุป", attempts=0, error=None, sent_at=None)

        class Sess:
            def __init__(self, engine): pass
            def __enter__(self): return self
            def __exit__(self, *a): return False
            def begin(self): return self
            def get(self, model, key): return row

        sent = []

        class Notifier:
            fail = True
            def send(self, text):
                if self.fail:
                    raise OSError("portal")
                sent.append(text)

        notifier = Notifier()
        r = mod.DailyReporter(None, notifier)
        r.due = lambda now: date(2026, 11, 26)
        t0 = datetime(2026, 11, 25, 22, 30, tzinfo=UTC)
        with mock.patch.object(mod, "Session", Sess):
            for minute in range(0, 60):  # an hour of outage: one try per RETRY_MINUTES
                r.run(t0 + timedelta(minutes=minute))
            self.assertEqual(row.attempts, 60 // mod.RETRY_MINUTES)
            notifier.fail = False
            self.assertTrue(r.run(t0 + timedelta(minutes=60)))
        self.assertEqual(sent, ["สรุป"])
        self.assertIsNotNone(row.sent_at)
        self.assertIsNone(row.error)
