import unittest
from unittest import mock

from app.integrations.oxidized import ConfigBackupScheduler, describe, parse_config_change


class FakeTimer:
    made = []

    def __init__(self, delay, fn, args=()):
        self.delay, self.fn, self.args, self.cancelled = delay, fn, args, False
        FakeTimer.made.append(self)

    def start(self):
        pass

    def cancel(self):
        self.cancelled = True


class ParseTests(unittest.TestCase):
    def test_vty_and_console_lines(self):
        c = parse_config_change("47: *Nov 27 06:30:00: %SYS-5-CONFIG_I: Configured from console by admin "
                                "on vty0 (192.168.100.1)")
        self.assertEqual(c, {"by": "admin", "via": "vty0", "from": "192.168.100.1"})
        self.assertEqual(describe(c), "config changed by admin via vty0 (192.168.100.1)")
        c = parse_config_change("%SYS-5-CONFIG_I: Configured from console by console")
        self.assertEqual((c["by"], c["via"], c["from"]), ("console", "console", ""))
        self.assertIsNone(parse_config_change("%LINK-3-UPDOWN: Interface Gi1/0/1, changed state to down"))


class DebounceTests(unittest.TestCase):
    def test_edits_in_a_row_give_one_backup(self):
        FakeTimer.made = []
        calls = []
        s = ConfigBackupScheduler(lambda node, user, msg: calls.append((node, user, msg)), quiet=20,
                                  timer=FakeTimer)
        change = {"by": "admin", "via": "vty0", "from": ""}
        s.changed("sw-2960s-01", change)
        s.changed("sw-2960s-01", change)
        self.assertTrue(FakeTimer.made[0].cancelled)
        FakeTimer.made[1].fn(*FakeTimer.made[1].args)
        self.assertEqual(calls, [("sw-2960s-01", "admin", "config changed by admin via vty0")])

    def test_oxidized_down_is_only_logged(self):
        def boom(*a):
            raise OSError("down")
        s = ConfigBackupScheduler(boom, timer=FakeTimer)
        s._fire("sw", {"by": "a", "via": "vty0", "from": ""})   # must not raise


class ClientTests(unittest.TestCase):
    def test_redirect_after_put_is_success(self):
        import urllib.error
        from app.integrations.oxidized import OxidizedClient
        err = urllib.error.HTTPError("u", 303, "See Other", {}, None)
        with mock.patch("urllib.request.urlopen", side_effect=err):
            OxidizedClient("http://o").backup_now("sw")          # must not raise
        with mock.patch("urllib.request.urlopen", side_effect=urllib.error.HTTPError("u", 500, "x", {}, None)):
            with self.assertRaises(urllib.error.HTTPError):
                OxidizedClient("http://o").backup_now("sw")


class EndpointTests(unittest.TestCase):
    def test_config_line_is_queued_for_the_right_switch(self):
        from app.api import routes
        queued = []
        with mock.patch.dict("os.environ", {"TOPOLOGY_EVENT_TOKEN": "t"}), \
                mock.patch.object(routes, "_network_switches", lambda: [{"host": "sw-2960s-01", "name": "SW"}]), \
                mock.patch("app.integrations.oxidized.scheduler",
                           lambda: mock.Mock(changed=lambda h, c: queued.append(h))), \
                mock.patch("app.integrations.zabbix_sender.send"):
            out = routes.syslog_config_changes(
                [{"message": "%SYS-5-CONFIG_I: Configured from console by admin on vty0 (192.168.100.1)"},
                 {"message": "%SYS-5-RELOAD: x"}], authorization="Bearer t")
        self.assertEqual((out, queued), ({"queued": 1, "skipped": 1}, ["sw-2960s-01"]))


class ConfigToExternalAITests(unittest.TestCase):
    CONFIG = ("! Chassis type: WS-C2960S-48TD-L\n! Processor ID: FOC1719X38F\nversion 12.2\n"
              "username admin privilege 15 secret 5 [REDACTED]\nsnmp-server group NORAS-RO v3 priv\n"
              "interface FastEthernet0\n ip address 192.168.100.2 255.255.255.0\n!\n"
              "interface GigabitEthernet1/0/1\n shutdown\nend")

    def test_config_goes_out_without_serials_credentials_or_addresses(self):
        import json
        from app.analysis.sanitize import sanitize_tool_result
        out = json.loads(sanitize_tool_result("get_device_config", json.dumps(
            {"backed_up": {"at": "2026-11-27 07:32:45 +07", "by": "admin", "what": "x (192.168.100.1)"},
             "config": self.CONFIG})))
        cfg = out["config"]
        for leak in ("FOC1719X38F", "username", "snmp-server", "192.168.100.2", "Chassis"):
            self.assertNotIn(leak, cfg)
        self.assertIn("interface GigabitEthernet1/0/1", cfg)
        self.assertIn("[IP]", cfg)
        self.assertNotIn("192.168.100.1", out["backed_up"]["what"])

    def test_diff_goes_out_without_credentials(self):
        import json
        from app.analysis.sanitize import sanitize_tool_result
        diff = "@@ -1,2 +1,3 @@\n-! Last configuration change at x\n+archive\n+ path flash:noras-arch\n" \
               "+username bob secret 5 [REDACTED]\n ip default-gateway 192.168.100.1"
        out = json.loads(sanitize_tool_result("get_config_changes", json.dumps(
            {"changes": [{"at": "t", "by": "admin", "what": "w", "extra": "drop"}], "latest_diff": diff})))
        self.assertEqual(out["changes"], [{"at": "t", "by": "admin", "what": "w"}])
        self.assertIn("+archive", out["latest_diff"])
        self.assertFalse(any("username" in l or "192.168" in l or "Last configuration" in l
                             for l in out["latest_diff"]))


if __name__ == "__main__":
    unittest.main()
