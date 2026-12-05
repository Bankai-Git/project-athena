BEGIN;

-- Running upgrade 0020_external_skills -> 0021_topic_supervision
-- 2026-12-04 (user decisions, grill-me Q1–Q9): Typhoon verifies each chosen topic and splits a big
-- one into sub-topics learned in order (topic_plans); it watches Hermes while it learns and checks
-- each note against the guard's policy (topic_watch); a topic remembers when it started, so each
-- note is judged against the topic it was taken for.

CREATE TABLE learning.topic_plans (
    parent_key VARCHAR(255) NOT NULL,
    parent_topic TEXT DEFAULT '' NOT NULL,
    origin VARCHAR(32) DEFAULT '' NOT NULL,
    status VARCHAR(16) NOT NULL,
    verdict JSONB DEFAULT '{}'::jsonb NOT NULL,
    subtopics JSONB DEFAULT '[]'::jsonb NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    decided_by VARCHAR(128),
    PRIMARY KEY (parent_key)
);

CREATE TABLE learning.topic_watch (
    watch_id UUID NOT NULL,
    topic_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    kind VARCHAR(16) NOT NULL,
    verdict JSONB DEFAULT '{}'::jsonb NOT NULL,
    steered BOOLEAN DEFAULT false NOT NULL,
    note_hash VARCHAR(64) DEFAULT '' NOT NULL,
    PRIMARY KEY (watch_id)
);
CREATE INDEX ix_topic_watch_topic ON learning.topic_watch (topic_id, at);
CREATE INDEX ix_topic_watch_note ON learning.topic_watch (note_hash);

ALTER TABLE learning_topics ADD COLUMN started_at TIMESTAMP WITH TIME ZONE;
ALTER TABLE learning_topics ADD COLUMN supervision JSONB DEFAULT '{}'::jsonb NOT NULL;

UPDATE alembic_version SET version_num='0021_topic_supervision' WHERE alembic_version.version_num = '0020_external_skills';

COMMIT;
