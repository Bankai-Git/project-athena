BEGIN;

-- Running upgrade 0024_session_phases -> 0025_guard_topic_checks
-- 2026-12-05 (user decisions Q1-Q5, "yes to all"): when the guard's word count says a cited page or
-- a learning search is off the topic, Core asks Gemini (redacted) whether it is about the topic by
-- meaning. Only those two rules. Gemini may let it through (a new auditor role: not tighten-only);
-- such a note still goes through Typhoon's exam and certification. Shadow first
-- (NORAS_GUARD_GEMINI_SHADOW=true): the verdict is recorded and the guard still blocks.

CREATE TABLE auditor.guard_topic_checks (
    check_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    session_id VARCHAR(128) DEFAULT '' NOT NULL,
    kind VARCHAR(16) NOT NULL,
    topic TEXT DEFAULT '' NOT NULL,
    subject TEXT DEFAULT '' NOT NULL,
    on_topic BOOLEAN,
    reason TEXT DEFAULT '' NOT NULL,
    model VARCHAR(64) DEFAULT '' NOT NULL,
    shadow BOOLEAN NOT NULL,
    applied BOOLEAN DEFAULT false NOT NULL,
    error TEXT DEFAULT '' NOT NULL,
    PRIMARY KEY (check_id),
    CONSTRAINT ck_guard_topic_checks_kind CHECK (kind IN ('page', 'search'))
);
CREATE INDEX ix_guard_topic_checks_at ON auditor.guard_topic_checks (at);

UPDATE alembic_version SET version_num='0025_guard_topic_checks' WHERE alembic_version.version_num = '0024_session_phases';

COMMIT;
