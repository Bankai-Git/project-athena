"""Draw the switches' neighbours on the Zabbix map and record them in NetBox (user request 2026-11-26).

Zabbix collects the neighbours: template "NORAS Neighbors by SNMP" walks CDP/LLDP on every
switch and keeps item `noras.neighbors` = JSON [{proto, local_port, name, remote_port, ip,
platform}]. A new neighbour raises an Information problem that reaches Discord.

Near real time (user request 2026-11-26):
  * every TOPOLOGY_SYNC_SECONDS (30 s) Core asks Zabbix to walk CDP/LLDP now, then syncs;
  * a switch port that comes up sends syslog (TCP) to fluent-bit-mgmt, which posts it to
    Core (/integrations/topology/link-events); Core then checks and syncs a few times over
    the next minute, because a new device sends its first CDP/LLDP a few seconds after link up.
Each run, with Core's read-only Zabbix token (the map is shared read-write with user
noras-core), does: with Core's read-only Zabbix token (the map is
shared read-write with user noras-core), does:
  * map "Local network": each neighbour gets an element next to its switch - the Zabbix host
    when one matches by IP or name, otherwise an image with name, platform and IP - and a link
    "local port <-> remote port". A neighbour that is gone keeps its element; its link turns
    grey and dashed. Nothing is ever deleted.
  * NetBox: the neighbour device (role "Discovered", same site as the switch), both
    interfaces and the cable between them; the IP becomes the device's primary IPv4.
Changes made by hand stay: the job only adds elements/links and restyles its own links.
"""

import json
import logging
import re
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

logger = logging.getLogger(__name__)

NEIGHBOR_KEY = "noras.neighbors"
LINK_UP, LINK_GONE = "00AA00", "AAAAAA"
GONE_MARK = " (ไม่พบล่าสุด)"
LONG = (("Te", "TenGigabitEthernet"), ("Tw", "TwoGigabitEthernet"), ("Gi", "GigabitEthernet"),
        ("Fa", "FastEthernet"), ("Po", "Port-channel"))


def long_port(name: str) -> str:
    """Gi2/0/1 -> GigabitEthernet2/0/1 (NetBox interface names)."""
    for short, full in LONG:
        if re.fullmatch(rf"{short}\d.*", name or ""):
            return full + name[len(short):]
    return name


def short_name(name: str) -> str:
    return re.sub(r"\..*$", "", str(name or "")).strip().lower()


def icon_for(platform: str) -> str:
    p = (platform or "").lower()
    if any(w in p for w in ("aironet", "ap software", " air-", "access point")):
        return "Satellite_antenna_(64)"  # this Zabbix has no access-point icon
    if any(w in p for w in ("isr", "router", "asr", " c8", "c1100")):
        return "Router_symbol_(64)"
    if any(w in p for w in ("ws-c", "catalyst", "switch", "c9200", "c9300")):
        return "Switch_(64)"
    return "Network_(64)"


def _host_of(el: dict) -> str:
    return str((el.get("elements") or [{}])[0].get("hostid", "")) if str(el.get("elementtype")) == "0" else ""


def _label_name(el: dict) -> str:
    return short_name(str(el.get("label", "")).split("\n")[0])


def find_element(selements: list[dict], neighbor: dict, hostid: str | None) -> dict | None:
    """The map element of a neighbour: its Zabbix host, or an image whose label starts with its name."""
    for el in selements:
        if hostid and _host_of(el) == str(hostid):
            return el
    for el in selements:
        if str(el.get("elementtype")) == "4" and _label_name(el) == short_name(neighbor["name"]):
            return el
    return None


def match_host(hosts: list[dict], neighbor: dict) -> str | None:
    """Zabbix host of a neighbour: same IP on an interface, else same host/visible name."""
    ip, name = neighbor.get("ip"), short_name(neighbor.get("name"))
    for h in hosts:
        if ip and any(i.get("ip") == ip for i in h.get("interfaces", [])):
            return str(h["hostid"])
    for h in hosts:
        if name and name in (short_name(h.get("host")), short_name(h.get("name"))):
            return str(h["hostid"])
    return None


def plan_new_elements(selements: list[dict], switches: list[dict], hosts: list[dict],
                      icons: dict[str, str]) -> list[dict]:
    """Elements to add: [{switch_hostid, element}] for neighbours not yet on the map."""
    new: list[dict] = []
    for sw in switches:
        anchor = next((e for e in selements if _host_of(e) == str(sw["hostid"])), None)
        if anchor is None:
            continue
        slot = 0
        for n in sw["neighbors"]:
            hostid = match_host(hosts, n)
            if find_element(selements, n, hostid) or any(
                    short_name(n["name"]) == x["key"] for x in new):
                continue
            x = max(20, int(anchor["x"]) - 260 + slot * 130)
            y = int(anchor["y"]) + 170 + (slot // 6) * 130
            slot += 1
            if hostid:
                el = {"elementtype": 0, "elements": [{"hostid": hostid}],
                      "iconid_off": icons.get(icon_for(n.get("platform", ""))) or icons.get("Network_(64)"),
                      "label": "{HOST.NAME}\n{HOST.CONN}", "x": x, "y": y}
            else:
                label = n["name"] + ("\n" + n["platform"][:40] if n.get("platform") else "") + \
                    ("\n" + n["ip"] if n.get("ip") else "")
                el = {"elementtype": 4, "iconid_off": icons.get(icon_for(n.get("platform", "")))
                      or icons.get("Network_(64)"), "label": label, "x": x, "y": y}
            new.append({"key": short_name(n["name"]), "element": el})
    return new


def plan_links(selements: list[dict], links: list[dict], switches: list[dict],
               hosts: list[dict]) -> tuple[list[dict], bool]:
    """All links after the sync and whether anything changed. Only '⇄' links are ours."""
    out = [dict(l) for l in links]
    changed = False
    seen: set[tuple] = set()
    for sw in switches:
        sw_el = next((e for e in selements if _host_of(e) == str(sw["hostid"])), None)
        if sw_el is None:
            continue
        for n in sw["neighbors"]:
            el = find_element(selements, n, match_host(hosts, n))
            if el is None:
                continue
            pair = {str(sw_el["selementid"]), str(el["selementid"])}
            label = f"{n['local_port']} ⇄ {n.get('remote_port') or '?'}"
            link = next((l for l in out if {str(l["selementid1"]), str(l["selementid2"])} == pair), None)
            if link is None:
                out.append({"selementid1": sw_el["selementid"], "selementid2": el["selementid"],
                            "drawtype": 0, "color": LINK_UP, "label": label})
                changed = True
            elif "⇄" in str(link.get("label", "")) and (
                    link.get("label") != label or str(link.get("color")) != LINK_UP
                    or str(link.get("drawtype")) != "0"):
                link.update({"label": label, "color": LINK_UP, "drawtype": 0})
                changed = True
            seen.add(tuple(sorted(pair)))
    for link in out:
        pair = tuple(sorted({str(link["selementid1"]), str(link["selementid2"])}))
        label = str(link.get("label", ""))
        if "⇄" in label and pair not in seen and "linkid" in link and not label.endswith(GONE_MARK):
            link.update({"label": label + GONE_MARK, "color": LINK_GONE, "drawtype": 2})
            changed = True
    return out, changed


def _clean_element(el: dict) -> dict:
    return {k: v for k, v in el.items() if k not in ("sysmapid", "permission")}


def _clean_link(link: dict) -> dict:
    out = {k: link[k] for k in ("linkid", "selementid1", "selementid2", "drawtype", "color", "label")
           if k in link}
    if link.get("linktriggers"):
        out["linktriggers"] = [{k: t[k] for k in ("triggerid", "drawtype", "color")}
                               for t in link["linktriggers"]]
    return out


class NetBoxClient:
    def __init__(self, url: str, token: str, *, timeout: float = 15) -> None:
        self._url, self._token, self._timeout = url.rstrip("/"), token, timeout

    def request(self, method: str, path: str, body: Any = None) -> Any:
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(f"{self._url}/api/{path.lstrip('/')}", data, method=method, headers={
            "Authorization": f"Bearer {self._token}", "Content-Type": "application/json",
            "Accept": "application/json"})
        with urllib.request.urlopen(req, timeout=self._timeout) as r:
            raw = r.read()
        return json.loads(raw) if raw else None

    def first(self, path: str, **query) -> dict | None:
        res = self.request("GET", f"{path}?{urllib.parse.urlencode(dict(query, limit=1))}")
        return (res or {}).get("results", [None])[0] if (res or {}).get("results") else None

    def get_or_create(self, path: str, query: dict, body: dict) -> dict:
        return self.first(path, **query) or self.request("POST", path, body)


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")[:100] or "unknown"


def sync_netbox(nb: NetBoxClient, switch_name: str, n: dict) -> str:
    """Neighbour device, both interfaces and the cable in NetBox. Returns what was done."""
    sw = nb.first("dcim/devices/", name__ie=switch_name)
    if sw is None:
        return "switch not in NetBox"
    dev = nb.first("dcim/devices/", name__ie=n["name"])
    done = []
    if dev is None:
        platform = n.get("platform") or "unknown"
        maker_name = "Cisco" if "cisco" in platform.lower() else "Unknown"
        maker = nb.get_or_create("dcim/manufacturers/", {"slug": slug(maker_name)},
                                 {"name": maker_name, "slug": slug(maker_name)})
        model = (platform.split()[-1] if platform.split() else "unknown")[:100]
        dtype = nb.get_or_create("dcim/device-types/", {"manufacturer_id": maker["id"], "slug": slug(model)},
                                 {"manufacturer": maker["id"], "model": model, "slug": slug(model)})
        role = nb.get_or_create("dcim/device-roles/", {"slug": "discovered"},
                                {"name": "Discovered", "slug": "discovered", "color": "9e9e9e"})
        dev = nb.request("POST", "dcim/devices/", {
            "name": n["name"], "device_type": dtype["id"], "role": role["id"], "site": sw["site"]["id"],
            "status": "active", "comments": f"Auto-discovered by N.O.R.A.S. ({n.get('proto')}) on "
                                            f"{switch_name} {n['local_port']}. Platform: {platform}."})
        done.append("device")
    a = nb.get_or_create("dcim/interfaces/", {"device_id": sw["id"], "name": long_port(n["local_port"])},
                         {"device": sw["id"], "name": long_port(n["local_port"]), "type": "other"})
    b = nb.get_or_create("dcim/interfaces/", {"device_id": dev["id"], "name": long_port(n.get("remote_port") or "unknown")},
                         {"device": dev["id"], "name": long_port(n.get("remote_port") or "unknown"),
                          "type": "other"})
    if not a.get("cable") and not b.get("cable"):
        nb.request("POST", "dcim/cables/", {
            "a_terminations": [{"object_type": "dcim.interface", "object_id": a["id"]}],
            "b_terminations": [{"object_type": "dcim.interface", "object_id": b["id"]}],
            "status": "connected", "description": f"{n.get('proto')} (N.O.R.A.S.)"})
        done.append("cable")
    if n.get("ip") and not dev.get("primary_ip4"):
        ip = nb.first("ipam/ip-addresses/", address=n["ip"]) or nb.request("POST", "ipam/ip-addresses/", {
            "address": f"{n['ip']}/32", "assigned_object_type": "dcim.interface", "assigned_object_id": b["id"],
            "status": "active", "description": f"{n['name']} (CDP/LLDP)"})
        if (ip.get("assigned_object_id") == b["id"]):
            nb.request("PATCH", f"dcim/devices/{dev['id']}/", {"primary_ip4": ip["id"]})
            done.append("ip")
    return ", ".join(done) or "unchanged"


class TopologyMapper:
    def __init__(self, zabbix: Any, netbox: NetBoxClient | None = None, *,
                 map_name: str = "Local network") -> None:
        self._z, self._nb, self._map = zabbix, netbox, map_name

    def _switches(self) -> list[dict]:
        items = self._z.call("item.get", {"output": ["hostid", "lastvalue"], "filter": {"key_": NEIGHBOR_KEY},
                                          "selectHosts": ["hostid", "host", "name"]}) or []
        out = []
        for it in items:
            try:
                neighbors = json.loads(it.get("lastvalue") or "[]")
            except ValueError:
                neighbors = []
            host = (it.get("hosts") or [{}])[0]
            out.append({"hostid": str(it["hostid"]), "host": host.get("host", ""), "name": host.get("name", ""),
                        "neighbors": [n for n in neighbors if isinstance(n, dict) and n.get("name")]})
        return out

    def check_now(self) -> int:
        """Ask Zabbix to walk CDP/LLDP on every switch right now (Core's token may do this)."""
        items = self._z.call("item.get", {"output": ["itemid"], "filter": {"key_": NEIGHBOR_KEY + ".raw"}}) or []
        if items:
            self._z.call("task.create", [{"type": 6, "request": {"itemid": it["itemid"]}} for it in items])
        return len(items)

    def _map_state(self) -> dict | None:
        res = self._z.call("map.get", {"output": ["sysmapid", "width", "height"], "filter": {"name": self._map},
                                       "selectSelements": "extend", "selectLinks": "extend"})
        return res[0] if res else None

    def sync(self) -> dict:
        switches = self._switches()
        smap = self._map_state()
        result = {"switches": len(switches), "neighbors": sum(len(s["neighbors"]) for s in switches),
                  "added": 0, "links_changed": False, "netbox": []}
        if smap is None or not result["neighbors"] and not smap.get("links"):
            return result
        hosts = self._z.call("host.get", {"output": ["hostid", "host", "name"], "selectInterfaces": ["ip"]}) or []
        names = sorted({icon_for(n.get("platform", "")) for s in switches for n in s["neighbors"]} | {"Network_(64)"})
        icons = {i["name"]: i["imageid"] for i in self._z.call("image.get", {
            "output": ["imageid", "name"], "filter": {"name": names}}) or []}
        new = plan_new_elements(smap["selements"], switches, hosts, icons)
        if new:
            self._z.call("map.update", {"sysmapid": smap["sysmapid"], "selements":
                                        [_clean_element(e) for e in smap["selements"]] + [x["element"] for x in new]})
            result["added"] = len(new)
            smap = self._map_state()
        links, changed = plan_links(smap["selements"], smap.get("links", []), switches, hosts)
        if changed:
            self._z.call("map.update", {"sysmapid": smap["sysmapid"], "links": [_clean_link(l) for l in links]})
            result["links_changed"] = True
        if self._nb is not None:
            for sw in switches:
                for n in sw["neighbors"]:
                    try:
                        result["netbox"].append(f"{n['name']}: {sync_netbox(self._nb, sw['name'].split(' ')[0] or sw['host'], n)}")
                    except (urllib.error.URLError, OSError, ValueError, KeyError) as exc:
                        result["netbox"].append(f"{n['name']}: failed ({exc.__class__.__name__})")
        if new or changed:
            logger.info("Topology: %s", result)
        return result
