BEGIN;

-- Running upgrade 0001_initial_schema -> 0002_incident_management

ALTER TABLE incidents ADD COLUMN severity VARCHAR(16) DEFAULT 'unclassified' NOT NULL;

ALTER TABLE incidents ADD COLUMN confidence VARCHAR(16) DEFAULT 'low' NOT NULL;

ALTER TABLE incidents ADD COLUMN classification JSONB DEFAULT '{}' NOT NULL;

CREATE TABLE incident_events (
    incident_id UUID NOT NULL, 
    event_id UUID NOT NULL, 
    relationship_type VARCHAR(32) NOT NULL, 
    reason TEXT NOT NULL, 
    linked_by VARCHAR(128) NOT NULL, 
    linked_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (incident_id, event_id), 
    FOREIGN KEY(incident_id) REFERENCES incidents (incident_id) ON DELETE CASCADE, 
    FOREIGN KEY(event_id) REFERENCES events (event_id) ON DELETE RESTRICT
);

CREATE INDEX ix_incident_events_event_id ON incident_events (event_id);

CREATE TABLE incident_evidence (
    evidence_id UUID NOT NULL, 
    incident_id UUID NOT NULL, 
    evidence_type VARCHAR(32) NOT NULL, 
    reference VARCHAR(2048) NOT NULL, 
    availability VARCHAR(24) NOT NULL, 
    description TEXT, 
    added_by VARCHAR(128) NOT NULL, 
    added_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (evidence_id), 
    CONSTRAINT ck_incident_evidence_availability CHECK (availability IN ('available', 'archived', 'expired_deleted')), 
    FOREIGN KEY(incident_id) REFERENCES incidents (incident_id) ON DELETE CASCADE
);

CREATE INDEX ix_incident_evidence_incident_id ON incident_evidence (incident_id, added_at);

UPDATE alembic_version SET version_num='0002_incident_management' WHERE alembic_version.version_num = '0001_initial_schema';

COMMIT;

