#!/bin/bash
# Spec criteria 1-3: run as role hermes (inside the hermes container, its own pg_service).
# Prints "<service> <query-label>: ok|denied|error <class>". Never prints a value: every query
# selects only count(*) or length(...) and the result is replaced by "ok".
set -u
probe() { # service label sql
    local r
    r=$(docker exec hermes psql "service=$1" -XAtq -v ON_ERROR_STOP=1 -c "$3" 2>&1)
    case $r in
        *"permission denied"*) echo "$1 $2: denied" ;;
        *ERROR*|*error*|*FATAL*) echo "$1 $2: error $(echo "$r" | head -1 | cut -c1-80)" ;;
        *) echo "$1 $2: ok" ;;
    esac
}
for s in noras noras_cache; do
    echo "# $s — must be denied after the change"
    probe $s globalmacro      "SELECT count(*) FROM zabbix.globalmacro"
    probe $s hostmacro        "SELECT count(*) FROM zabbix.hostmacro"
    probe $s interface_snmp   "SELECT count(*) FROM zabbix.interface_snmp"
    probe $s token            "SELECT count(*) FROM zabbix.token"
    probe $s sessions         "SELECT count(*) FROM zabbix.sessions"
    probe $s users.passwd     "SELECT count(passwd) FROM zabbix.users"
    probe $s hosts.tls_psk    "SELECT count(tls_psk) FROM zabbix.hosts"
    probe $s items.password   "SELECT count(password) FROM zabbix.items"
    probe $s media_type.passwd "SELECT count(passwd) FROM zabbix.media_type"
    probe $s guacamole        "SELECT count(*) FROM guacamole.guacamole_user"
    echo "# $s — must stay allowed"
    probe $s public.events    "SELECT count(*) FROM public.events"
    probe $s learning         "SELECT count(*) FROM learning.skills"
    probe $s noras_zabbix     "SELECT count(*) FROM noras_zabbix.hosts"
    probe $s zabbix.events    "SELECT count(*) FROM zabbix.events"
    probe $s zabbix.problem   "SELECT count(*) FROM zabbix.problem"
    probe $s users.username   "SELECT count(username) FROM zabbix.users"
    probe $s hosts.host       "SELECT count(host) FROM zabbix.hosts"
    probe $s items.key_       "SELECT count(key_) FROM zabbix.items"
done
for s in netbox netbox_cache; do
    echo "# $s — must be denied after the change"
    probe $s users_token      "SELECT count(*) FROM users_token"
    probe $s users_user.password "SELECT count(password) FROM users_user"
    probe $s django_session   "SELECT count(*) FROM django_session"
    probe $s wireless_psk     "SELECT count(auth_psk) FROM wireless_wirelesslan"
    echo "# $s — must stay allowed"
    probe $s dcim_device      "SELECT count(*) FROM dcim_device"
    probe $s users_user.username "SELECT count(username) FROM users_user"
done
echo "# role flags (criterion 1) and self-escalation (criterion 3)"
probe noras  is_superuser "SELECT 1 WHERE (SELECT rolsuper FROM pg_roles WHERE rolname='hermes')"
docker exec hermes psql service=noras -XAtq -c "SELECT rolsuper||'|'||rolreplication FROM pg_roles WHERE rolname='hermes'" 2>&1 | sed 's/^/noras flags: /'
docker exec hermes psql service=netbox -XAtq -c "SELECT rolsuper||'|'||rolreplication FROM pg_roles WHERE rolname='hermes'" 2>&1 | sed 's/^/netbox flags: /'
echo "# writes (Hermes is read-only after the change; nothing is committed here)"
probe noras write.events "BEGIN; DELETE FROM public.events WHERE false; ROLLBACK"
probe netbox write.dcim  "BEGIN; DELETE FROM dcim_device WHERE false; ROLLBACK"
