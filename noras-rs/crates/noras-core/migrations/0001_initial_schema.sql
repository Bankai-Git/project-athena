BEGIN;

CREATE TABLE alembic_version (
    version_num VARCHAR(32) NOT NULL, 
    CONSTRAINT alembic_version_pkc PRIMARY KEY (version_num)
);

-- Running upgrade  -> 0001_initial_schema

CREATE TABLE events (
    event_id UUID NOT NULL, 
    source VARCHAR(128) NOT NULL, 
    source_event_id VARCHAR(256) NOT NULL, 
    event_type VARCHAR(128) NOT NULL, 
    occurred_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    received_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    payload JSONB NOT NULL, 
    fingerprint VARCHAR(64) NOT NULL, 
    PRIMARY KEY (event_id), 
    CONSTRAINT uq_events_source_event UNIQUE (source, source_event_id)
);

CREATE INDEX ix_events_occurred_at ON events (occurred_at);

CREATE INDEX ix_events_event_type_occurred_at ON events (event_type, occurred_at);

CREATE TABLE incidents (
    incident_id UUID NOT NULL, 
    title VARCHAR(250) NOT NULL, 
    status VARCHAR(32) NOT NULL, 
    summary TEXT, 
    primary_event_id UUID, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    resolved_at TIMESTAMP WITH TIME ZONE, 
    PRIMARY KEY (incident_id), 
    FOREIGN KEY(primary_event_id) REFERENCES events (event_id) ON DELETE SET NULL
);

CREATE INDEX ix_incidents_status_updated_at ON incidents (status, updated_at);

CREATE TABLE audit_records (
    audit_id UUID NOT NULL, 
    actor VARCHAR(128) NOT NULL, 
    action VARCHAR(128) NOT NULL, 
    entity_type VARCHAR(64) NOT NULL, 
    entity_id UUID, 
    occurred_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    details JSONB NOT NULL, 
    PRIMARY KEY (audit_id)
);

CREATE INDEX ix_audit_records_entity ON audit_records (entity_type, entity_id, occurred_at);

CREATE INDEX ix_audit_records_occurred_at ON audit_records (occurred_at);

CREATE TABLE learning_records (
    learning_id UUID NOT NULL, 
    title VARCHAR(250) NOT NULL, 
    status VARCHAR(16) NOT NULL, 
    current_revision INTEGER NOT NULL, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (learning_id), 
    CONSTRAINT ck_learning_records_status CHECK (status IN ('active', 'superseded', 'outdated'))
);

CREATE INDEX ix_learning_records_status_updated_at ON learning_records (status, updated_at);

CREATE TABLE learning_revisions (
    revision_id UUID NOT NULL, 
    learning_id UUID NOT NULL, 
    revision INTEGER NOT NULL, 
    content TEXT NOT NULL, 
    evidence_refs JSONB NOT NULL, 
    change_summary TEXT, 
    actor VARCHAR(128) NOT NULL, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (revision_id), 
    CONSTRAINT uq_learning_revision UNIQUE (learning_id, revision), 
    FOREIGN KEY(learning_id) REFERENCES learning_records (learning_id) ON DELETE RESTRICT
);

CREATE TABLE outbox_records (
    outbox_id UUID NOT NULL, 
    message_type VARCHAR(128) NOT NULL, 
    payload JSONB NOT NULL, 
    status VARCHAR(16) NOT NULL, 
    attempts INTEGER NOT NULL, 
    available_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    delivered_at TIMESTAMP WITH TIME ZONE, 
    last_error TEXT, 
    PRIMARY KEY (outbox_id), 
    CONSTRAINT ck_outbox_records_status CHECK (status IN ('pending', 'processing', 'delivered', 'failed'))
);

CREATE INDEX ix_outbox_records_ready ON outbox_records (status, available_at);

INSERT INTO alembic_version (version_num) VALUES ('0001_initial_schema') RETURNING alembic_version.version_num;

COMMIT;

