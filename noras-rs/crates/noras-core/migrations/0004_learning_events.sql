BEGIN;

-- Running upgrade 0003_alert_analyses -> 0004_learning_events

CREATE TABLE learning_events (
    learning_id UUID NOT NULL, 
    zabbix_event_id VARCHAR(20) NOT NULL, 
    host VARCHAR(255) NOT NULL, 
    problem_name TEXT NOT NULL, 
    admin_note TEXT NOT NULL, 
    status VARCHAR(16) DEFAULT 'pending' NOT NULL, 
    result TEXT, 
    error TEXT, 
    requested_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    completed_at TIMESTAMP WITH TIME ZONE, 
    PRIMARY KEY (learning_id), 
    CONSTRAINT uq_learning_events_zabbix_event UNIQUE (zabbix_event_id), 
    CONSTRAINT ck_learning_events_status CHECK (status IN ('pending', 'learning', 'completed', 'failed'))
);

UPDATE alembic_version SET version_num='0004_learning_events' WHERE alembic_version.version_num = '0003_alert_analyses';

COMMIT;

