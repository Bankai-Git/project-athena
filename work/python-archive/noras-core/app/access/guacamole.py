"""Guacamole device connections, kept in sync with Zabbix (user decision 2026-11-27).

Every Zabbix host in group "NORAS/Network devices" gets one SSH connection in Guacamole (schema
guacamole of database noras), named like the Zabbix host, readable by user group
"noras-admins". No device user name or password is stored: the terminal asks at each login.
Each session is recorded (typescript + screen, without key presses, so passwords are not kept).

Zabbix map -> host menu "NORAS -> Open CLI" -> Core GET /cli/<host> -> redirect to that
connection in Guacamole (login there). A config change made in it logs %SYS-5-CONFIG_I, so
Oxidized backs the device up at once (app/integrations/oxidized.py).
"""

import base64
import logging
import os

from sqlalchemy import text
from sqlalchemy.engine import Engine

logger = logging.getLogger(__name__)

ADMIN_GROUP = "noras-admins"
REC = "/var/lib/guacamole/recordings"
PUBLIC_URL = os.getenv("GUACAMOLE_PUBLIC_URL", "http://127.0.0.1:8095/guacamole")


def connection_params(ip: str, host: str) -> dict[str, str]:
    stamp = "${GUAC_DATE}-${GUAC_TIME}-${GUAC_USERNAME}-" + host
    return {
        "hostname": ip, "port": "22",
        "server-alive-interval": "30", "scrollback": "5000",
        # Look and keys like PuTTY's defaults (user request 2026-11-27): Courier-like font
        # (Liberation Mono has Courier New's metrics), light grey on black, xterm, Backspace = ^?.
        # Select = copy and right-click = paste already work as in PuTTY.
        "font-name": "Liberation Mono", "font-size": "11", "color-scheme": "gray-black",
        "terminal-type": "xterm", "backspace": "127",
        "typescript-path": REC, "typescript-name": stamp,
        "recording-path": REC, "recording-name": stamp,
        "recording-include-keys": "false",
    }


def client_url(connection_id: int) -> str:
    ident = base64.b64encode(f"{connection_id}\0c\0postgresql".encode()).decode().rstrip("=")
    return f"{PUBLIC_URL}/#/client/{ident}"


def sync_connections(engine: Engine, devices: list[dict]) -> int:
    """devices: [{host, ip}]. Creates missing connections and keeps their address current.
    Never deletes (a removed device keeps its history). Returns the number created."""
    created = 0
    with engine.begin() as db:
        group = db.execute(text("SELECT entity_id FROM guacamole.guacamole_entity "
                                "WHERE name = :g AND type = 'USER_GROUP'"), {"g": ADMIN_GROUP}).scalar()
        for d in devices:
            host, ip = d.get("host"), d.get("ip")
            if not host or not ip:
                continue
            cid = db.execute(text("SELECT connection_id FROM guacamole.guacamole_connection "
                                  "WHERE connection_name = :n AND parent_id IS NULL"), {"n": host}).scalar()
            if cid is None:
                cid = db.execute(text("INSERT INTO guacamole.guacamole_connection "
                                      "(connection_name, protocol) VALUES (:n, 'ssh') RETURNING connection_id"),
                                 {"n": host}).scalar()
                created += 1
                if group is not None:
                    db.execute(text("INSERT INTO guacamole.guacamole_connection_permission "
                                    "(entity_id, connection_id, permission) VALUES (:e, :c, 'READ')"),
                               {"e": group, "c": cid})
            have = dict(db.execute(text("SELECT parameter_name, parameter_value FROM "
                                        "guacamole.guacamole_connection_parameter WHERE connection_id = :c"),
                                   {"c": cid}).all())
            for k, v in connection_params(ip, host).items():
                if k not in have:
                    db.execute(text("INSERT INTO guacamole.guacamole_connection_parameter VALUES (:c, :k, :v)"),
                               {"c": cid, "k": k, "v": v})
                elif k == "hostname" and have[k] != v:       # the device moved: follow Zabbix
                    db.execute(text("UPDATE guacamole.guacamole_connection_parameter SET parameter_value = :v "
                                    "WHERE connection_id = :c AND parameter_name = :k"), {"c": cid, "k": k, "v": v})
    if created:
        logger.info("Guacamole: %d device connection(s) created", created)
    return created


def connection_id(engine: Engine, host: str) -> int | None:
    with engine.connect() as db:
        return db.execute(text("SELECT connection_id FROM guacamole.guacamole_connection "
                               "WHERE connection_name = :n AND parent_id IS NULL"), {"n": host}).scalar()


def zabbix_devices(zabbix) -> list[dict]:
    """[{host, ip}] for hosts in NORAS/Network devices (their SNMP or agent interface address)."""
    groups = zabbix.call("hostgroup.get", {"output": ["groupid"],
                                           "filter": {"name": ["NORAS/Network devices"]}}) or []
    if not groups:
        return []
    hosts = zabbix.call("host.get", {"output": ["host"], "groupids": [g["groupid"] for g in groups],
                                     "selectInterfaces": ["ip", "dns", "useip", "main"]}) or []
    out = []
    for h in hosts:
        main = next((i for i in h.get("interfaces", []) if i.get("main") == "1"), None)
        if main:
            out.append({"host": h["host"], "ip": main["ip"] if main.get("useip") == "1" else main["dns"]})
    return out
