// N.O.R.A.S. neighbours (2026-11-26): Zabbix SNMP walk text (CDP + LLDP + ifName + LLDP local
// ports) -> JSON array of {proto, local_port, name, remote_port, ip, platform}, sorted and merged.
var CDP = '1.3.6.1.4.1.9.9.23.1.2.1.1.', LREM = '1.0.8802.1.1.2.1.4.1.1.',
    LMAN = '1.0.8802.1.1.2.1.4.2.1.3.', LLOC = '1.0.8802.1.1.2.1.3.7.1.4.', IFN = '1.3.6.1.2.1.31.1.1.1.1.';
var cdp = {}, lrem = {}, lip = {}, lloc = {}, ifname = {};
function hexip(v) {
    var b = v.replace(/[^0-9A-Fa-f ]/g, '').trim().split(/\s+/);
    if (b.length !== 4) return '';
    return b.map(function (h) { return parseInt(h, 16); }).join('.');
}
function port(n) {   // GigabitEthernet2/0/1 and Gi2/0/1 -> Gi2/0/1
    var t = String(n || '').trim(), names = [['TenGigabitEthernet', 'Te'], ['TwoGigabitEthernet', 'Tw'],
        ['GigabitEthernet', 'Gi'], ['FastEthernet', 'Fa'], ['Ethernet', 'Eth'], ['Port-channel', 'Po']];
    for (var x = 0; x < names.length; x++)
        if (t.indexOf(names[x][0]) === 0) return names[x][1] + t.substr(names[x][0].length);
    return t;
}
function short(n) { return String(n || '').replace(/\(.*\)$/, '').replace(/\..*$/, '').trim(); }
var lines = value.split('\n');
for (var i = 0; i < lines.length; i++) {
    var m = lines[i].match(/^\.?([0-9.]+) = ([A-Za-z0-9-]+): ?(.*)$/);
    if (!m) continue;
    var oid = m[1], type = m[2], val = m[3].replace(/^"(.*)"$/, '$1');
    if (oid.indexOf(CDP) === 0) {
        var p = oid.substr(CDP.length).split('.'), col = p[0], key = p[1] + '.' + p[2];
        cdp[key] = cdp[key] || {ifindex: p[1]};
        if (col === '4') cdp[key].ip = type === 'Hex-STRING' ? hexip(val) : (type === 'IpAddress' ? val : '');
        if (col === '6') cdp[key].name = val;
        if (col === '7') cdp[key].remote_port = val;
        if (col === '8') cdp[key].platform = val;
    } else if (oid.indexOf(LREM) === 0) {
        var q = oid.substr(LREM.length).split('.'), c2 = q[0], k2 = q[2] + '.' + q[3];
        lrem[k2] = lrem[k2] || {localnum: q[2]};
        if (c2 === '7') lrem[k2].port_id = val;
        if (c2 === '8') lrem[k2].port_desc = val;
        if (c2 === '9') lrem[k2].name = val;
        if (c2 === '10') lrem[k2].platform = val.split('\n')[0];
    } else if (oid.indexOf(LMAN) === 0) {
        var r = oid.substr(LMAN.length).split('.');   // time.local.rem.subtype.len.a.b.c.d
        if (r[3] === '1' && r[4] === '4') lip[r[1] + '.' + r[2]] = r.slice(5, 9).join('.');
    } else if (oid.indexOf(LLOC) === 0) {
        lloc[oid.substr(LLOC.length)] = val;
    } else if (oid.indexOf(IFN) === 0) {
        ifname[oid.substr(IFN.length)] = val;
    }
}
var out = {}, k;
for (k in cdp) {
    var c = cdp[k];
    if (!c.name) continue;
    var lp = port(ifname[c.ifindex] || ('ifIndex ' + c.ifindex));
    out[lp + '|' + short(c.name).toLowerCase()] = {proto: 'cdp', local_port: lp, name: short(c.name),
        remote_port: port(c.remote_port), ip: c.ip || '', platform: c.platform || ''};
}
for (k in lrem) {
    var l = lrem[k];
    if (!l.name) continue;
    var lp2 = port(lloc[l.localnum] || ('port ' + l.localnum)), id = lp2 + '|' + short(l.name).toLowerCase();
    if (out[id]) { out[id].proto = 'cdp+lldp'; if (!out[id].ip) out[id].ip = lip[k] || ''; continue; }
    out[id] = {proto: 'lldp', local_port: lp2, name: short(l.name), remote_port: port(l.port_desc || l.port_id),
        ip: lip[k] || '', platform: l.platform || ''};
}
var list = [];
for (k in out) list.push(out[k]);
list.sort(function (a, b) { return (a.local_port + a.name) < (b.local_port + b.name) ? -1 : 1; });
return JSON.stringify(list);
