"""Zabbix API client used by Core to post Hermes analyses back to Zabbix.

The analysis is added as a message on the Zabbix problem (event.acknowledge,
action "add message"). That update makes Zabbix Alerting run the action's
update operations, so Zabbix itself notifies the administrator (and Core).
"""

import json
import urllib.error
import urllib.request

ZABBIX_MESSAGE_LIMIT = 2048
ACTION_ADD_MESSAGE = 4
HEADER = "[Hermes AI วิเคราะห์]\n"


class ZabbixApiError(Exception):
    """The Zabbix API call failed."""


def format_problem_message(analysis: str) -> str:
    # Zabbix forwards this text to Discord (outside the host): never let a secret through.
    from app.analysis.redact import redact
    message = HEADER + redact(analysis.strip())
    if len(message) > ZABBIX_MESSAGE_LIMIT:
        message = message[: ZABBIX_MESSAGE_LIMIT - 1] + "…"
    return message


class ZabbixApiClient:
    def __init__(self, url: str, token: str, *, timeout: float = 15) -> None:
        self._url = url
        self._token = token
        self._timeout = timeout

    def _call(self, method: str, params: dict) -> object:
        body = json.dumps({"jsonrpc": "2.0", "method": method, "params": params, "id": 1}).encode()
        request = urllib.request.Request(self._url, body, headers={
            "Content-Type": "application/json-rpc", "Authorization": f"Bearer {self._token}"})
        try:
            with urllib.request.urlopen(request, timeout=self._timeout) as response:
                data = json.load(response)
        except (urllib.error.URLError, TimeoutError, OSError, ValueError) as exc:
            raise ZabbixApiError(f"Zabbix API request failed: {exc.__class__.__name__}") from exc
        if "error" in data:
            error = data["error"]
            raise ZabbixApiError(f"Zabbix API {method}: {error.get('message')} {error.get('data')}"[:500])
        return data.get("result")

    def call(self, method: str, params: dict) -> object:
        """Any API method, with Core's token (its user's permissions apply)."""
        return self._call(method, params)

    def add_problem_message(self, zabbix_event_id: str, analysis: str) -> None:
        self._call("event.acknowledge", {
            "eventids": [zabbix_event_id],
            "action": ACTION_ADD_MESSAGE,
            "message": format_problem_message(analysis),
        })

    def confirmed_resolutions(self, since_epoch: int, system_users: set[str]) -> list[dict]:
        """Resolved problems since `since_epoch` that a human administrator commented on.

        Returns [{eventid, host, host_groups, name, notes: [text, ...]}]. Messages from
        N.O.R.A.S. service users (Core, webhook, Discord, Teams, LINE) are not confirmations.
        """
        events = self._call("event.get", {
            "source": 0, "object": 0, "value": 1, "time_from": since_epoch,
            "output": ["eventid", "name", "r_eventid", "clock"],
            "selectAcknowledges": ["userid", "username", "message", "clock"],
            "selectHosts": ["host", "name"], "sortfield": ["eventid"], "sortorder": "ASC",
            "limit": 200,
        }) or []
        hostids = {h.get("hostid") for e in events for h in e.get("hosts", []) if h.get("hostid")}
        groups: dict[str, list[str]] = {}
        if hostids:
            for h in self._call("host.get", {"hostids": sorted(hostids), "output": ["hostid"],
                                             "selectHostGroups": ["name"]}) or []:
                groups[h["hostid"]] = [g["name"] for g in h.get("hostgroups", [])]
        # Match service users by id: the User role cannot see an administrator's name, so a
        # hidden name must count as a human, and a known service id never does.
        system_ids = {u["userid"] for u in self._call("user.get", {"output": ["userid", "username"]}) or []
                      if u.get("username") in system_users}
        out = []
        for e in events:
            if str(e.get("r_eventid", "0")) in ("", "0"):
                continue  # still open
            notes = [a["message"].strip() for a in e.get("acknowledges", [])
                     if a.get("message", "").strip() and a.get("userid") not in system_ids
                     and a.get("username") not in system_users]
            host = (e.get("hosts") or [{}])[0]
            if notes:
                out.append({"eventid": str(e["eventid"]), "name": e.get("name", ""),
                            "host": host.get("host", ""), "host_name": host.get("name", ""),
                            "host_groups": groups.get(host.get("hostid"), []), "notes": notes})
        return out
