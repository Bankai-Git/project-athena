---
name: cisco-2960s-logging-troubleshooting
description: Syslog&troubleshooting for WS-C2960S-48TD-L IOS 12.2(55)SE7.
---
## Syslog messages
- %LINK-3-UPDOWN: Interface … changed state to …
- %POWER-2-POE: Power on/off events on a port
- %SYS-5-CONFIG_I: Config changes from console or vty

## Syslog format
The syslog buffer follows Cisco format: seq_no:timestamp:%facility‑severity‑MNEMONIC:description (hostname). Example: 00:00:46: %LINK‑3‑UPDOWN: Interface GigabitEthernet1/0/1, changed state to up. %LINK messages are severity “notifications” (level 5). Use ‘show logging’ to view the buffer; configure timestamps with ‘service timestamps log datetime localtime msec’.

## Common problems
- Link flaps due to faulty cables or SFPs, or link‑state tracking mis‑config.
- PoE power starvation causing cameras or APs to disconnect
- High CPU when console logging is enabled at a high rate

## Troubleshooting steps
1. Verify cable integrity; run a TDR or swap cables.
2. Check power inline status and adjust power inline settings (auto/static).
3. Reduce console logging severity or forward logs to a syslog server.
4. Monitor the log buffer with `show logging` and clear it with `clear logging` if needed.
5. Use `show interface status` and `show interface counters errors` to confirm link state and error counts.

### 3560-CG troubleshooting note
- For WS-C3560CG-8TC-S, link-flap diagnostics are identical to 2960S but use `GigabitEthernet0/1` syntax.
- After clearing the err‑disable state with `clear interface GigabitEthernet0/1 errdisable`, verify that `show interface GigabitEthernet0/1` reports `Errdisable` until cleared.
- Ensure `logging host <syslog‑ip>` is configured to forward logs; otherwise flap messages stay on console.

src: https://www.cisco.com/c/en/us/td/docs/switches/lan/catalyst2960/software/release/12-2_55_se/configuration/guide/scg_2960/swlog.html, https://community.cisco.com/t5/routing-and-sd-wan/link-updown-messages/td-p/5192889 | conf: กลาง | 2026-11-29