import json
import unittest

from app.topology.mapper import (GONE_MARK, LINK_GONE, LINK_UP, TopologyMapper, icon_for, long_port,
                                 match_host, plan_links, plan_new_elements, sync_netbox)

SW = {"selementid": "10", "elementtype": "0", "elements": [{"hostid": "10703"}], "x": "361", "y": "75",
      "label": "{HOST.NAME}"}
NORAS = {"selementid": "9", "elementtype": "0", "elements": [{"hostid": "10084"}], "x": "111", "y": "75"}
R1 = {"proto": "cdp", "local_port": "Gi2/0/1", "name": "R1-ISR4321", "remote_port": "Gi0/0/1",
      "ip": "192.168.100.10", "platform": "cisco ISR4321/K9"}
AP = {"proto": "lldp", "local_port": "Gi2/0/6", "name": "ap-2700-01", "remote_port": "Gi0", "ip": "",
      "platform": "Cisco AP Software, ap3g2-k9w7"}
ICONS = {"Router_symbol_(64)": "130", "Satellite_antenna_(64)": "120", "Network_(64)": "100"}


class PlanTests(unittest.TestCase):
    def test_helpers(self):
        self.assertEqual(long_port("Gi2/0/1"), "GigabitEthernet2/0/1")
        self.assertEqual(long_port("Fa0"), "FastEthernet0")
        self.assertEqual(icon_for("cisco ISR4321/K9"), "Router_symbol_(64)")
        self.assertEqual(icon_for("Cisco AP Software, ap3g2"), "Satellite_antenna_(64)")
        hosts = [{"hostid": "5", "host": "r1-isr4321", "name": "x", "interfaces": [{"ip": "10.0.0.1"}]}]
        self.assertEqual(match_host(hosts, R1), "5")                  # by name (domain/case ignored)
        hosts = [{"hostid": "6", "host": "other", "name": "y", "interfaces": [{"ip": "192.168.100.10"}]}]
        self.assertEqual(match_host(hosts, R1), "6")                  # by IP first
        self.assertIsNone(match_host(hosts, AP))

    def test_new_neighbours_become_elements_once(self):
        switches = [{"hostid": "10703", "neighbors": [R1, AP]}]
        hosts = [{"hostid": "6", "host": "r1", "name": "R1", "interfaces": [{"ip": "192.168.100.10"}]}]
        new = plan_new_elements([NORAS, SW], switches, hosts, ICONS)
        self.assertEqual([x["element"]["elementtype"] for x in new], [0, 4])  # host, then image
        self.assertEqual(new[0]["element"]["elements"], [{"hostid": "6"}])
        self.assertTrue(new[1]["element"]["label"].startswith("ap-2700-01\n"))
        self.assertEqual(new[1]["element"]["iconid_off"], "120")
        placed = [NORAS, SW, dict(new[0]["element"], selementid="11"), dict(new[1]["element"], selementid="12")]
        self.assertEqual(plan_new_elements(placed, switches, hosts, ICONS), [])  # idempotent

    def test_links_added_then_marked_gone_never_deleted(self):
        ap_el = {"selementid": "12", "elementtype": "4", "label": "ap-2700-01\nCisco AP"}
        manual = {"linkid": "1", "selementid1": "9", "selementid2": "10", "label": "eno49 ↔ Fa0 · mgmt",
                  "color": "00AA00", "drawtype": "0"}
        els = [NORAS, SW, ap_el]
        links, changed = plan_links(els, [manual], [{"hostid": "10703", "neighbors": [AP]}], [])
        self.assertTrue(changed)
        new = links[-1]
        self.assertEqual((new["label"], new["color"]), ("Gi2/0/6 ⇄ Gi0", LINK_UP))
        stored = [dict(l, linkid=str(i + 1)) for i, l in enumerate(links)]
        links2, changed2 = plan_links(els, stored, [{"hostid": "10703", "neighbors": [AP]}], [])
        ap_link = next(l for l in links2 if l["selementid2"] == "12")
        self.assertEqual(ap_link["color"], LINK_UP)
        links3, _ = plan_links(els, stored, [{"hostid": "10703", "neighbors": []}], [])
        gone = next(l for l in links3 if l["selementid2"] == "12")
        self.assertEqual((gone["color"], gone["drawtype"]), (LINK_GONE, 2))
        self.assertTrue(gone["label"].endswith(GONE_MARK))
        self.assertEqual(len(links3), len(stored))
        hand = next(l for l in links3 if l["linkid"] == "1")      # hand-drawn link untouched
        self.assertEqual(hand, dict(manual, linkid="1"))


class FakeZabbix:
    def __init__(self, neighbors):
        self.calls = []
        self.map = {"sysmapid": "1", "selements": [dict(NORAS), dict(SW)], "links": []}
        self.neighbors = neighbors

    def call(self, method, params):
        self.calls.append(method)
        if method == "item.get":
            return [{"hostid": "10703", "lastvalue": json.dumps(self.neighbors),
                     "hosts": [{"hostid": "10703", "host": "sw-2960s-01", "name": "SW-2960S-01 · Cisco"}]}]
        if method == "map.get":
            return [json.loads(json.dumps(self.map))]
        if method == "host.get":
            return []
        if method == "image.get":
            return [{"imageid": v, "name": k} for k, v in ICONS.items()]
        if method == "map.update":
            if "selements" in params:
                self.map["selements"] = [dict(e, selementid=e.get("selementid", str(20 + i)))
                                         for i, e in enumerate(params["selements"])]
            if "links" in params:
                self.map["links"] = [dict(l, linkid=l.get("linkid", str(50 + i)))
                                     for i, l in enumerate(params["links"])]
            return {"sysmapids": ["1"]}
        raise AssertionError(method)


class MapperTests(unittest.TestCase):
    def test_sync_draws_neighbour_and_is_idempotent(self):
        z = FakeZabbix([AP])
        r = TopologyMapper(z).sync()
        self.assertEqual((r["added"], r["links_changed"]), (1, True))
        self.assertEqual(len(z.map["selements"]), 3)
        self.assertEqual(z.map["links"][0]["label"], "Gi2/0/6 ⇄ Gi0")
        z.calls.clear()
        r2 = TopologyMapper(z).sync()
        self.assertEqual((r2["added"], r2["links_changed"]), (0, False))
        self.assertNotIn("map.update", z.calls)

    def test_no_neighbours_no_changes(self):
        z = FakeZabbix([])
        TopologyMapper(z).sync()
        self.assertNotIn("map.update", z.calls)


class FakeNetBox:
    def __init__(self):
        self.objs = {"dcim/devices/": [{"id": 1, "name": "SW-2960S-01", "site": {"id": 3}}]}
        self.posts = []

    def first(self, path, **q):
        for o in self.objs.get(path, []):
            if all(str(o.get(k.replace("__ie", ""), "")).lower() == str(v).lower() for k, v in q.items()
                   if not k.endswith("_id")) and all(o.get(k[:-3]) == v for k, v in q.items() if k.endswith("_id")):
                return o
        return None

    def request(self, method, path, body=None):
        self.posts.append((method, path))
        if method == "POST":
            o = dict(body, id=len(self.posts) + 100)
            if path == "dcim/interfaces/":
                o["device"] = body["device"]
            self.objs.setdefault(path, []).append(o)
            return o
        return {}

    def get_or_create(self, path, query, body):
        return self.first(path, **query) or self.request("POST", path, body)


class NetBoxTests(unittest.TestCase):
    def test_device_interfaces_cable_and_ip(self):
        nb = FakeNetBox()
        done = sync_netbox(nb, "SW-2960S-01", dict(R1))
        self.assertEqual(done, "device, cable, ip")
        posted = [p for m, p in nb.posts if m == "POST"]
        for must in ("dcim/devices/", "dcim/cables/", "ipam/ip-addresses/"):
            self.assertIn(must, posted)
        dev = next(o for o in nb.objs["dcim/devices/"] if o["name"] == "R1-ISR4321")
        self.assertEqual((dev["site"], dev["role"] is not None), (3, True))
        names = {o["name"] for o in nb.objs["dcim/interfaces/"]}
        self.assertEqual(names, {"GigabitEthernet2/0/1", "GigabitEthernet0/0/1"})

    def test_switch_missing_in_netbox(self):
        self.assertEqual(sync_netbox(FakeNetBox(), "SW-OTHER", dict(R1)), "switch not in NetBox")


if __name__ == "__main__":
    unittest.main()


class LinkEventTests(unittest.IsolatedAsyncioTestCase):
    def request(self, body):
        import asyncio
        from types import SimpleNamespace

        class Req:
            app = SimpleNamespace(state=SimpleNamespace(topology_wake=asyncio.Event()))

            async def json(self):
                return body
        return Req()

    async def test_link_up_wakes_the_job_and_needs_the_token(self):
        import os
        from fastapi import HTTPException
        from app.api.routes import topology_link_events
        os.environ["TOPOLOGY_EVENT_TOKEN"] = "t0ken"
        up = [{"message": "123: *Nov 26 16:01:02.345: %LINK-3-UPDOWN: Interface GigabitEthernet2/0/6, "
                          "changed state to up"}, {"message": "%SYS-5-CONFIG_I: Configured"}]
        req = self.request(up)
        self.assertEqual(await topology_link_events(req, "Bearer t0ken"), {"link_up": 1, "woken": True})
        self.assertTrue(req.app.state.topology_wake.is_set())
        down = self.request([{"message": "%LINK-3-UPDOWN: Interface Gi2/0/6, changed state to down"}])
        self.assertEqual((await topology_link_events(down, "Bearer t0ken"))["woken"], False)
        with self.assertRaises(HTTPException) as ctx:
            await topology_link_events(self.request(up), "Bearer wrong")
        self.assertEqual(ctx.exception.status_code, 401)

    def test_check_now_asks_zabbix_for_every_switch(self):
        class Z:
            calls = []

            def call(self, method, params):
                self.calls.append((method, params))
                return [{"itemid": "52436"}] if method == "item.get" else {"taskids": ["1"]}
        z = Z()
        self.assertEqual(TopologyMapper(z).check_now(), 1)
        self.assertEqual(z.calls[1], ("task.create", [{"type": 6, "request": {"itemid": "52436"}}]))


class SyslogAlertTests(unittest.TestCase):
    def test_only_error_level_and_never_link_up(self):
        from app.api.routes import syslog_alert_value
        self.assertEqual(syslog_alert_value("41: Nov 26 21:00:01.1 ICT: %LINK-3-UPDOWN: Interface Gi2/0/5, changed state to down"),
                         "SEV3 %LINK-3-UPDOWN: Interface Gi2/0/5, changed state to down")
        self.assertIsNone(syslog_alert_value("%LINK-3-UPDOWN: Interface Gi2/0/5, changed state to up"))
        self.assertIsNone(syslog_alert_value("%SYS-5-CONFIG_I: Configured from console"))
        self.assertTrue(syslog_alert_value("%PLATFORM_ENV-1-FAN: Faulty fan detected").startswith("SEV1 "))
        self.assertTrue(syslog_alert_value("%SNMP-3-AUTHFAIL: Authentication failure for SNMP req").startswith("SEV3 "))

    def test_switch_is_found_by_name_or_is_the_only_one(self):
        from app.api.routes import pick_switch
        one = [{"host": "sw-2960s-01", "name": "SW-2960S-01 · Cisco"}]
        two = one + [{"host": "sw-core-02", "name": "SW-CORE-02"}]
        self.assertEqual(pick_switch("%LINK-3-UPDOWN: x", one), "sw-2960s-01")
        self.assertEqual(pick_switch("SW-CORE-02: %LINK-3-UPDOWN: x", two), "sw-core-02")
        self.assertIsNone(pick_switch("%LINK-3-UPDOWN: x", two))

    def test_sender_packet(self):
        import json, struct
        from app.integrations.zabbix_sender import _packet
        p = _packet({"request": "sender data", "data": []})
        self.assertEqual(p[:5], b"ZBXD\x01")
        self.assertEqual(struct.unpack("<Q", p[5:13])[0], len(p) - 13)
        self.assertEqual(json.loads(p[13:])["request"], "sender data")
