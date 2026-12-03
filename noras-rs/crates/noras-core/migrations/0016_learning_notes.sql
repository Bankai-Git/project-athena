BEGIN;

-- Running upgrade 0015_devices -> 0016_learning_notes
-- 2026-12-01 (user decision): Hermes' notes are kept 90 days as the reference of the skills
-- written from them (guard note.jsonl -> hermes-tools notebook -> Core, every 5 minutes).

CREATE TABLE learning.notes (
    at TIMESTAMP WITH TIME ZONE NOT NULL,
    session_id VARCHAR(128) DEFAULT '' NOT NULL,
    content TEXT DEFAULT '' NOT NULL,
    sources JSONB DEFAULT '[]'::jsonb NOT NULL,
    skills JSONB DEFAULT '[]'::jsonb NOT NULL,
    expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
    PRIMARY KEY (at, session_id)
);

CREATE INDEX ix_learning_notes_expires_at ON learning.notes (expires_at);

UPDATE alembic_version SET version_num='0016_learning_notes' WHERE alembic_version.version_num = '0015_devices';

COMMIT;
