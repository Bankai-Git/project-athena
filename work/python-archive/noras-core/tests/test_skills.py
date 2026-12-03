import unittest
from datetime import UTC, datetime, timedelta
from types import SimpleNamespace
from unittest import mock

from app.analysis import skills as cat

SKILL = """---
name: cisco-2960s-logging-troubleshooting
description: Syslog & troubleshooting for WS-C2960S-48TD-L IOS 12.2(55)SE7.
---
## Syslog messages
- %LINK-3-UPDOWN: Interface changed state; check cable with TDR
src: https://www.cisco.com/c/en/x/swlog.html, https://community.cisco.com/t5/x/td-p/1 | conf: กลาง | 2026-11-27
"""


class ClassifyTests(unittest.TestCase):
    def test_device_class_layers_kind(self):
        c = cat.classify("cisco-2960s-logging-troubleshooting", SKILL)
        self.assertEqual(c["device_class"], "Switch L2 (Access)")
        self.assertIn("WS-C2960S", c["device"])
        self.assertEqual(c["layers"], "L1, L7/Mgmt")
        self.assertEqual(c["kind"], "Troubleshooting")
        self.assertEqual(cat.classify("Cisco ISR 2900 series router: WAN problems")["device_class"], "Router")
        self.assertEqual(cat.classify("Aironet 2700 radio")["device_class"], "Access Point")
        self.assertEqual(cat.classify("generic text")["device_class"], "ทั่วไป")

    def test_parse_sources_and_tiers(self):
        p = cat.parse_skill(SKILL)
        self.assertEqual(p["confidence"], "กลาง")
        self.assertEqual({s["domain"]: s["tier"] for s in p["sources"]},
                         {"www.cisco.com": "A", "community.cisco.com": "B"})
        self.assertTrue(p["description"].startswith("Syslog"))


def row(**k):
    now = datetime(2026, 11, 27, 4, 0, tzinfo=UTC)
    base = dict(name="s1", description="d", content=SKILL, device="Cisco WS-C2960S", device_class="Switch L2 (Access)",
                layers="L1", kind="Troubleshooting", sources=cat.parse_skill(SKILL)["sources"], confidence="กลาง",
                created_at=now - timedelta(days=3), created_by=cat.CREATOR, session_kind="learning",
                topic="WS-C2960S-48TD-L IOS 12.2(55)SE7: common problems", topic_origin="inventory",
                topic_by=cat.ORIGIN_TH["inventory"], updated_at=now, patch_count=1, cert_status="failed",
                cert_reason="หลักฐานไม่พอ", cert_at=now, certifier="typhoon", next_update=now + timedelta(days=90))
    base.update(k)
    return SimpleNamespace(**base)


class CardTests(unittest.TestCase):
    def test_card_has_every_field_the_admin_asked_for(self):
        now = datetime(2026, 11, 27, 5, 0, tzinfo=UTC)
        text = cat.card(row(), 3, None, now)
        for must in ("สร้างเมื่อ", "เรียนมาแล้ว 3 วัน", "ผู้สร้าง: Hermes", "ผู้สอน", "www.cisco.com (tier A)",
                     "ผู้ตรวจรับรอง: Typhoon", "หัวข้อมาจาก: Zabbix", "อัปเดตครั้งถัดไป", "Class: Switch L2",
                     "Layer: L1", "เนื้อหาเต็ม", "%LINK-3-UPDOWN", "❌"):
            self.assertIn(must, text)

    def test_status_codes(self):
        self.assertEqual(cat.status_code(row(cert_status="certified"), None), 1)
        self.assertEqual(cat.status_code(row(), "learning"), 4)
        self.assertEqual(cat.status_code(row(), "queued"), 5)
        req = SimpleNamespace(status="queued", requested_by="Admin", requested_at=datetime.now(UTC))
        self.assertIn("รออัปเดตตามที่ Admin สั่ง", cat.card(row(), 5, req, datetime.now(UTC)))


class AdminCheckTests(unittest.TestCase):
    def test_only_a_super_admin_passes_and_session_is_closed(self):
        from app.api import skills_admin as sa
        calls = []

        def fake(method, params, token=None):
            calls.append(method)
            return {"user.login": "tok", "user.checkAuthentication": {"type": "3", "username": "Admin"},
                    "user.logout": True}[method]
        with mock.patch.object(sa, "_zabbix", fake):
            self.assertEqual(sa.verify_super_admin("Admin", "pw"), "Admin")
        self.assertEqual(calls, ["user.login", "user.checkAuthentication", "user.logout"])

        def normal(method, params, token=None):
            return {"user.login": "tok", "user.checkAuthentication": {"type": "1"}, "user.logout": True}[method]
        with mock.patch.object(sa, "_zabbix", normal):
            with self.assertRaises(PermissionError):
                sa.verify_super_admin("bob", "pw")
        with self.assertRaises(PermissionError):
            sa.verify_super_admin("", "")


if __name__ == "__main__":
    unittest.main()
