BEGIN;

-- Running upgrade 0014_proposals_traces -> 0015_devices
-- 2026-11-30 (user decision): NORAS owns the device network behind the switch (eno50,
-- 192.168.10.0/24) and always knows who is connected; Link/Unlink connects a device to Zabbix.

CREATE TABLE devices (
    mac VARCHAR(17) NOT NULL,
    ip VARCHAR(45) DEFAULT '' NOT NULL,
    hostname VARCHAR(64) DEFAULT '' NOT NULL,
    vendor VARCHAR(128) DEFAULT '' NOT NULL,
    os_guess TEXT DEFAULT '' NOT NULL,
    open_ports TEXT DEFAULT '' NOT NULL,
    online BOOLEAN DEFAULT true NOT NULL,
    source VARCHAR(16) DEFAULT '' NOT NULL,
    first_seen TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    last_seen TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    profiled_at TIMESTAMP WITH TIME ZONE,
    notified_at TIMESTAMP WITH TIME ZONE,
    zabbix_hostid VARCHAR(32),
    zabbix_host VARCHAR(128),
    templates TEXT DEFAULT '' NOT NULL,
    linked_at TIMESTAMP WITH TIME ZONE,
    linked_by VARCHAR(128),
    PRIMARY KEY (mac)
);

CREATE TABLE device_events (
    event_id BIGSERIAL NOT NULL,
    mac VARCHAR(17) NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    event VARCHAR(16) NOT NULL,
    actor VARCHAR(128) DEFAULT '' NOT NULL,
    detail JSONB DEFAULT '{}' NOT NULL,
    PRIMARY KEY (event_id)
);

CREATE INDEX ix_device_events_mac_at ON device_events (mac, at);

UPDATE alembic_version SET version_num='0015_devices' WHERE alembic_version.version_num = '0014_proposals_traces';

COMMIT;
