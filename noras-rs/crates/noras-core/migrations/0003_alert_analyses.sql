BEGIN;

-- Running upgrade 0002_incident_management -> 0003_alert_analyses

CREATE TABLE alert_analyses (
    analysis_id UUID NOT NULL, 
    event_id UUID NOT NULL, 
    zabbix_event_id VARCHAR(20) NOT NULL, 
    status VARCHAR(16) DEFAULT 'pending' NOT NULL, 
    model VARCHAR(128), 
    result TEXT, 
    error TEXT, 
    requested_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    completed_at TIMESTAMP WITH TIME ZONE, 
    zabbix_delivered_at TIMESTAMP WITH TIME ZONE, 
    zabbix_delivery_error TEXT, 
    PRIMARY KEY (analysis_id), 
    CONSTRAINT uq_alert_analyses_event UNIQUE (event_id), 
    CONSTRAINT ck_alert_analyses_status CHECK (status IN ('pending', 'analyzing', 'completed', 'failed')), 
    FOREIGN KEY(event_id) REFERENCES events (event_id) ON DELETE RESTRICT
);

CREATE INDEX ix_alert_analyses_zabbix_event_id ON alert_analyses (zabbix_event_id);

CREATE INDEX ix_alert_analyses_status_requested_at ON alert_analyses (status, requested_at);

UPDATE alembic_version SET version_num='0003_alert_analyses' WHERE alembic_version.version_num = '0002_incident_management';

COMMIT;

