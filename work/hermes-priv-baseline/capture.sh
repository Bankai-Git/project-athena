#!/bin/bash
# Hermes least privilege (spec/SPEC-hermes-least-privilege.md): capture what Hermes-side code sees,
# before and after the change.  Usage: bash capture.sh before|after
# Runs everything through the hermes / hermes-tools containers, so it uses role hermes exactly
# as Hermes does. Never prints secrets: tool outputs are reduced to their shape + row counts,
# probes print only "ok" / "denied" / the error class.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/${1:?before|after}"
mkdir -p "$out"
HOST=sw-2960s-01

# 1. hermes-tools data tools (read-only ones), called like Core calls them
tok=$(docker exec noras-server-ubuntu-1-hermes-tools-1 printenv HERMES_TOOLS_TOKEN)
for t in get_host get_interfaces get_host_items get_open_problems get_recent_events get_netbox_device \
         collect_context device_specs skill_catalog notebook get_config_changes; do
    docker exec -e T="$tok" -e TOOL="$t" -e H="$HOST" hermes sh -c \
        'curl -s -m 60 -X POST "http://hermes-tools:8650/tools/$TOOL" -H "Authorization: Bearer $T" -H "Content-Type: application/json" -d "{\"host\":\"$H\",\"hours\":24}"' 2>&1 \
      | python3 -c '
import json, sys
raw = sys.stdin.read()
try:
    v = json.loads(raw)
except Exception:
    print("NOT-JSON", raw[:200].replace("\n", " ")); sys.exit()
def shape(x, d=0):
    if isinstance(x, dict):
        return {k: shape(v, d + 1) for k, v in sorted(x.items())} if d < 2 else "dict"
    if isinstance(x, list):
        return "list[rows]" if x else "list[empty]"
    return type(x).__name__
if isinstance(v, dict) and isinstance(v.get("result"), str):   # the tool result is JSON text
    try:
        v = json.loads(v["result"])
    except Exception:
        v = {"result_text_start": v["result"][:60]}
err = "permission denied" in raw.lower()
print(json.dumps({"permission_denied": err, "shape": shape(v)}, ensure_ascii=False, sort_keys=True))
' > "$out/tool-$t.txt"
done

# 2. memory-guard: an outbound web call naming an internal host must still be blocked
docker exec hermes sh -c 'echo "{\"tool_name\":\"web_search\",\"tool_input\":{\"query\":\"sw-2960s-01 cdp\"},\"session_id\":\"\"}" | /opt/noras-hooks/memory-guard' \
    > "$out/guard-internal-host.txt" 2>&1

# 3. skill noras-data examples + cache check, as Hermes runs them
docker exec hermes sh -c '
psql service=noras_cache -XAtq -c "SELECT count(*) FROM noras_zabbix.problems_open" 2>&1 | sed "s/^[0-9][0-9]*$/rows/"
psql service=noras_cache -XAtq -c "SELECT count(*) FROM pg_views WHERE schemaname='"'"'noras_zabbix'"'"'" 2>&1
psql service=netbox_cache -XAtq -c "SELECT count(*) FROM dcim_device" 2>&1 | sed "s/^[0-9][0-9]*$/rows/"
psql service=noras_cache -XAtq -c "SELECT count(*) FROM learning_makeup_windows" 2>&1 | sed "s/^[0-9][0-9]*$/rows/"
psql service=noras_cache -XAtq -c "SELECT count(u.username) FROM zabbix.acknowledges a JOIN zabbix.users u USING (userid)" 2>&1 | sed "s/^[0-9][0-9]*$/rows/"
' > "$out/skill-examples.txt"
docker exec hermes bash /opt/data/skills/noras/noras-data/scripts/check_cache.sh > "$out/check_cache.txt" 2>&1

# 4. permission probe (the spec's denied / allowed lists)
bash "$here/probe.sh" > "$out/probe.txt" 2>&1
echo "captured into $out"
