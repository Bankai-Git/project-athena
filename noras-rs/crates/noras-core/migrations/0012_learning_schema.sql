BEGIN;

-- Running upgrade 0011_learning_internet -> 0012_learning_schema

CREATE TABLE learning.skills (
    name VARCHAR(64) NOT NULL, 
    description TEXT DEFAULT '' NOT NULL, 
    content TEXT DEFAULT '' NOT NULL, 
    device VARCHAR(128) DEFAULT '' NOT NULL, 
    device_class VARCHAR(64) DEFAULT '' NOT NULL, 
    layers VARCHAR(64) DEFAULT '' NOT NULL, 
    kind VARCHAR(64) DEFAULT '' NOT NULL, 
    sources JSONB DEFAULT '[]' NOT NULL, 
    confidence VARCHAR(16) DEFAULT '' NOT NULL, 
    created_at TIMESTAMP WITH TIME ZONE, 
    created_by VARCHAR(128) DEFAULT '' NOT NULL, 
    session_kind VARCHAR(32) DEFAULT '' NOT NULL, 
    topic TEXT DEFAULT '' NOT NULL, 
    topic_origin VARCHAR(32) DEFAULT '' NOT NULL, 
    topic_by VARCHAR(128) DEFAULT '' NOT NULL, 
    updated_at TIMESTAMP WITH TIME ZONE, 
    patch_count INTEGER DEFAULT '0' NOT NULL, 
    cert_status VARCHAR(16) DEFAULT 'pending' NOT NULL, 
    cert_reason TEXT DEFAULT '' NOT NULL, 
    cert_at TIMESTAMP WITH TIME ZONE, 
    certifier VARCHAR(128) DEFAULT '' NOT NULL, 
    next_update TIMESTAMP WITH TIME ZONE, 
    deleted_at TIMESTAMP WITH TIME ZONE, 
    deleted_by VARCHAR(128), 
    synced_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (name)
);

CREATE TABLE learning.skill_events (
    event_id UUID NOT NULL, 
    skill VARCHAR(64) NOT NULL, 
    at TIMESTAMP WITH TIME ZONE NOT NULL, 
    event VARCHAR(32) NOT NULL, 
    actor VARCHAR(128) DEFAULT '' NOT NULL, 
    detail JSONB DEFAULT '{}' NOT NULL, 
    PRIMARY KEY (event_id), 
    CONSTRAINT uq_skill_events UNIQUE (skill, at, event)
);

CREATE INDEX ix_learning_skill_events_skill ON learning.skill_events (skill);

CREATE TABLE learning.update_requests (
    request_id UUID NOT NULL, 
    skill VARCHAR(64) NOT NULL, 
    requested_by VARCHAR(128) NOT NULL, 
    requested_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    status VARCHAR(16) DEFAULT 'queued' NOT NULL, 
    topic_id UUID, 
    PRIMARY KEY (request_id)
);

UPDATE alembic_version SET version_num='0012_learning_schema' WHERE alembic_version.version_num = '0011_learning_internet';

COMMIT;

