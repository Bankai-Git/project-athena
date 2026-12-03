BEGIN;

-- Running upgrade 0010_analysis_skipped -> 0011_learning_internet

ALTER TABLE learning_topics ADD COLUMN session_start TIMESTAMP WITH TIME ZONE;

ALTER TABLE learning_topics DROP CONSTRAINT uq_learning_topics_key_night;

ALTER TABLE learning_topics ADD CONSTRAINT uq_learning_topics_key_session UNIQUE (topic_key, session_start);

ALTER TABLE learning_exams DROP CONSTRAINT uq_learning_exams_night;

CREATE INDEX ix_learning_exams_started_at ON learning_exams (started_at);

CREATE TABLE learning_outages (
    outage_id UUID NOT NULL, 
    session_start TIMESTAMP WITH TIME ZONE NOT NULL, 
    started_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    ended_at TIMESTAMP WITH TIME ZONE, 
    detail TEXT, 
    PRIMARY KEY (outage_id)
);

CREATE INDEX ix_learning_outages_session ON learning_outages (session_start);

CREATE TABLE learning_makeup_offers (
    offer_id UUID NOT NULL, 
    session_start TIMESTAMP WITH TIME ZONE NOT NULL, 
    lost_minutes INTEGER NOT NULL, 
    offered_at TIMESTAMP WITH TIME ZONE, 
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    decision VARCHAR(16), 
    decided_by VARCHAR(64), 
    decided_at TIMESTAMP WITH TIME ZONE, 
    PRIMARY KEY (offer_id), 
    CONSTRAINT ck_learning_makeup_offers_decision CHECK (decision IS NULL OR decision IN ('approved', 'declined', 'expired')), 
    UNIQUE (session_start)
);

CREATE TABLE learning_makeup_windows (
    makeup_id UUID NOT NULL, 
    for_session TIMESTAMP WITH TIME ZONE, 
    start_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    end_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    approved_by VARCHAR(64) NOT NULL, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (makeup_id)
);

GRANT SELECT ON learning_makeup_windows TO PUBLIC;

UPDATE alembic_version SET version_num='0011_learning_internet' WHERE alembic_version.version_num = '0010_analysis_skipped';

COMMIT;

