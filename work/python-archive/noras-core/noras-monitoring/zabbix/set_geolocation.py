"""Place the N.O.R.A.S. hosts on the Zabbix Geomap (idempotent).

The location comes from one of three sources, in this order:
  1. NORAS_GEO_LATLON="13.9207,100.646"   exact position typed by hand
  2. browser (default)                     a one-shot page on http://127.0.0.1:8765
                                           asks your own browser for its location
                                           (Wi-Fi/GPS), sends it back, then the
                                           page shuts down
  3. NORAS_GEO_SOURCE=ip                   public-IP lookup (ipinfo.io), city level only

It then sets inventory location/lat/lon on every N.O.R.A.S. host (all run on one
machine) and points every Geomap widget's initial view at that position.

Usage (from the NORAS directory):
  ZABBIX_API_PASSWORD=... .venv/bin/python noras-core/noras-monitoring/zabbix/set_geolocation.py
"""
import http.server
import json
import os
import urllib.request

URL = os.getenv("ZABBIX_API_URL", "http://127.0.0.1:8080/api_jsonrpc.php")
HOSTS = ["Zabbix server", "noras-postgres", "netbox", "noras-loki", "oxidized"]
ZOOM = 17
PORT = 8765
MAX_ACCURACY_M = float(os.getenv("NORAS_GEO_MAX_ACCURACY", "200"))

PAGE = """<!doctype html><meta charset="utf-8"><title>NORAS location</title>
<body style="font:18px sans-serif;max-width:640px;margin:40px auto">
<h2>ตำแหน่งเครื่อง N.O.R.A.S.</h2>
<p id="s">กำลังขอตำแหน่ง… กด <b>Allow / อนุญาต</b> ที่เบราว์เซอร์</p>
<script>
const s = document.getElementById('s');
navigator.geolocation.getCurrentPosition(p => {
  const c = p.coords;
  fetch('/location', {method: 'POST', headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({lat: c.latitude, lon: c.longitude, accuracy: c.accuracy})})
  .then(r => r.text()).then(t => { s.textContent = t; });
}, e => {
  s.textContent = 'ไม่ได้ตำแหน่ง: ' + e.message;
  fetch('/location', {method: 'POST', body: JSON.stringify({error: e.message})});
}, {enableHighAccuracy: true, timeout: 30000, maximumAge: 0});
</script>"""


def call(method, params, token=None):
    req = urllib.request.Request(URL, json.dumps(
        {"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).encode(),
        headers={"Content-Type": "application/json-rpc"})
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req, timeout=30) as r:
        body = json.load(r)
    if "error" in body:
        raise RuntimeError(f"{method}: {body['error']}")
    return body["result"]


def from_browser():
    result = {}

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def reply(self, code, text, ctype="text/plain; charset=utf-8"):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.end_headers()
            self.wfile.write(text.encode())

        def do_GET(self):
            self.reply(200, PAGE, "text/html; charset=utf-8")

        def do_POST(self):
            data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            result.update(data)
            if "error" in data:
                self.reply(200, "ยกเลิก: " + data["error"])
            elif data["accuracy"] > MAX_ACCURACY_M:
                self.reply(200, f"ไม่ใช้: ความแม่นยำ ±{data['accuracy']:.0f} ม. หยาบเกิน "
                                f"{MAX_ACCURACY_M:.0f} ม. (น่าจะมาจาก IP)")
            else:
                self.reply(200, f"บันทึกแล้ว ±{data['accuracy']:.0f} ม. ปิดหน้านี้ได้")

    srv = http.server.HTTPServer(("127.0.0.1", PORT), Handler)
    print(f"Open http://127.0.0.1:{PORT} in your browser and allow location access...")
    try:
        while not result:
            srv.handle_request()
    finally:
        srv.server_close()
    if "error" in result:
        raise SystemExit("browser gave no location: " + result["error"])
    if result["accuracy"] > MAX_ACCURACY_M:
        raise SystemExit(f"accuracy ±{result['accuracy']:.0f} m is worse than {MAX_ACCURACY_M:.0f} m; "
                         "nothing changed")
    return (f"{result['lat']:.6f}", f"{result['lon']:.6f}",
            f"browser ±{result['accuracy']:.0f} m")


if os.getenv("NORAS_GEO_LATLON"):
    try:
        # Zabbix inventory lat/lon hold 16 chars; 6 decimals is ~0.1 m.
        lat, lon = (f"{float(s):.6f}" for s in os.environ["NORAS_GEO_LATLON"].split(","))
    except ValueError:
        raise SystemExit("NORAS_GEO_LATLON must be real numbers, e.g. 13.9207,100.646")
    place = "manual"
elif os.getenv("NORAS_GEO_SOURCE") == "ip":
    with urllib.request.urlopen("https://ipinfo.io/json", timeout=10) as r:
        info = json.load(r)
    lat, lon = info["loc"].split(",")
    place = "public IP " + ", ".join(x for x in (info.get("city"), info.get("region")) if x)
else:
    lat, lon, place = from_browser()

token = call("user.login", {"username": os.getenv("ZABBIX_API_USER", "Admin"),
                            "password": os.environ["ZABBIX_API_PASSWORD"]})
inventory = {"location": f"N.O.R.A.S. host ({place})", "location_lat": lat, "location_lon": lon}
for h in call("host.get", {"output": ["hostid", "host"], "filter": {"host": HOSTS}}, token):
    call("host.update", {"hostid": h["hostid"], "inventory_mode": 1, "inventory": inventory}, token)
    print("located", h["host"])

for d in call("dashboard.get", {"output": "extend", "selectPages": "extend"}, token):
    changed = False
    for p in d["pages"]:
        for w in p["widgets"]:
            if w["type"] != "geomap":
                continue
            w["fields"] = [f for f in w["fields"] if f["name"] != "default_view"]
            w["fields"].append({"type": "1", "name": "default_view", "value": f"{lat},{lon},{ZOOM}"})
            changed = True
    if changed:
        pages = [{k: p[k] for k in ("dashboard_pageid", "name", "display_period", "widgets")}
                 for p in d["pages"]]
        for p in pages:
            p["widgets"] = [{k: w[k] for k in ("widgetid", "type", "name", "x", "y", "width",
                                                "height", "view_mode", "fields")} for w in p["widgets"]]
        call("dashboard.update", {"dashboardid": d["dashboardid"], "pages": pages}, token)
        print("geomap view set on dashboard", d["name"])
print(f"location: {place} {lat},{lon}")
