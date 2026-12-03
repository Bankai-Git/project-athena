use memory_guard::{decide, eno52_problem, Stop};
use serde_json::json;

#[test]
fn eno52_and_its_lan_are_blocked_for_every_tool() {
    for args in [
        json!({"command": "ip link set eno52 down"}),
        json!({"command": "nmcli device modify ENO52 ipv4.route-metric 10"}),
        json!({"code": "import os; os.system('nmap -sn 172.18.144.0/24')"}),
        json!({"command": "ssh admin@172.18.144.1"}),
        json!({"url": "http://172.18.144.72:8000/"}),
        json!({"command": "ping 172.18.144.x"}),
        // 2026-12-01: spellings that got past the old text pattern
        json!({"command": "nmap -sn 172.18.144/24"}),
        json!({"command": "ip route add 172.18.0.0/16 via 192.168.100.2"}),
        json!({"command": "nmap 172.16.0.0/12"}),
        json!({"command": "ping 172.018.144.5"}),
        json!({"command": "ping 172.18.0220.5"}),
        json!({"command": "ping 172.18.36869"}),
        json!({"command": "curl http://2886897669/"}),
        json!({"command": "nmap 172.18.144.*"}),
        json!({"command": "ping 172.18.144"}),
        json!({"command": "ssh admin@172.18.144.1."}),
        json!({"command": "ip addr show eno52x"}),
        json!({"command": "nmcli con show eno52_x"}),
        json!({"command": "tcpdump -i eno52.10"}),
        json!({"command": "sudo -n /usr/local/sbin/noras-uplink login-mode"}),
        json!({"command": "zabbix_get -s host.docker.internal -k 'system.run[id]'"}),
    ] {
        assert!(eno52_problem(&args).is_some(), "{args}");
        let payload = json!({"tool_name": "terminal", "tool_input": args, "session_id": ""});
        assert!(matches!(decide(&payload), Err(Stop::Block { .. })), "{args}");
    }
}

#[test]
fn other_interfaces_and_addresses_pass() {
    for args in [
        json!({"command": "ip -br addr show eno49"}),
        json!({"command": "ping 192.168.100.2"}),
        json!({"command": "echo eno520 172.18.1440"}),
        json!({"query": "cisco 2960s cdp neighbors"}),
        json!({"command": "ip route add 0.0.0.0/0 via 192.168.100.1"}),
        json!({"command": "ping 172.18.145.1"}),
        json!({"command": "nmap 172.18.145.0/24"}),
        json!({"command": "ip route add 10.0.0.0/8 via 192.168.100.2"}),
        json!({"query": "IOS 15.2.7 release notes, timestamp 1795767730"}),
        json!({"command": "ping 172.18.1440.5"}),
    ] {
        assert!(eno52_problem(&args).is_none(), "{args}");
    }
}
