"""Try the SNMPv3 passphrases against SW-2960S-01 directly (asks without echo, stores nothing).

OK    -> the switch accepts them: fix Zabbix by re-running setup_switch_monitoring.py with them.
ERROR -> the switch has different passphrases: set `snmp-server user noras-zabbix ...` again.

Usage (from the NORAS directory):
  .tools/bin/uv run --no-project --with pysnmp --with cryptography python -I noras-core/noras-monitoring/zabbix/check_switch_snmpv3.py
"""
import asyncio
import getpass

from pysnmp.hlapi.v3arch.asyncio import (ContextData, ObjectIdentity, ObjectType, SnmpEngine,
                                         UdpTransportTarget, UsmUserData, get_cmd,
                                         usmAesCfb128Protocol, usmHMACSHAAuthProtocol)


async def main() -> None:
    auth = getpass.getpass("SNMPv3 auth passphrase of noras-zabbix: ")
    priv = getpass.getpass("SNMPv3 priv passphrase of noras-zabbix: ")
    err, status, _, binds = await get_cmd(
        SnmpEngine(),
        UsmUserData("noras-zabbix", auth, priv, authProtocol=usmHMACSHAAuthProtocol,
                    privProtocol=usmAesCfb128Protocol),
        await UdpTransportTarget.create(("192.168.100.2", 161), timeout=3, retries=1),
        ContextData(), ObjectType(ObjectIdentity("1.3.6.1.2.1.1.5.0")))
    if err or status:
        print(f"ERROR: {err or status.prettyPrint()}")
    else:
        print(f"OK: sysName = {binds[0][1]}")


asyncio.run(main())
