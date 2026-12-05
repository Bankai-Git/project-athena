BEGIN;

-- Running upgrade 0021_topic_supervision -> 0022_auditor
-- 2026-12-04 (user decisions, grill-me Q1–Q15): an independent auditor AI (Gemini, free tier,
-- data redacted) watches Typhoon and Hermes: topic plans, steering hints, exam leaks, grading,
-- appeals and certificates. Every learning/exam call to Typhoon is kept (masked) for it; it may
-- hold a certified note for the Admin and add guard rules that only tighten (shadow mode first:
-- findings and proposals only). Hermes' role gets no grant on this schema; the guard reads the
-- active rules with its own role (noras_guard).

-- the schema is created by the database superuser (Core's role may not create schemas):
-- CREATE SCHEMA auditor AUTHORIZATION <core role>
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = 'auditor') THEN
        CREATE SCHEMA auditor;
    END IF;
END $$;

CREATE TABLE auditor.ai_calls (
    call_id BIGSERIAL NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    purpose VARCHAR(32) DEFAULT '' NOT NULL,
    model VARCHAR(128) DEFAULT '' NOT NULL,
    prompt TEXT DEFAULT '' NOT NULL,
    answer TEXT DEFAULT '' NOT NULL,
    PRIMARY KEY (call_id)
);
CREATE INDEX ix_auditor_ai_calls_at ON auditor.ai_calls (at);

CREATE TABLE auditor.exam_material (
    exam_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    session_start TIMESTAMP WITH TIME ZONE NOT NULL,
    questions JSONB DEFAULT '[]'::jsonb NOT NULL,
    answers JSONB DEFAULT '{}'::jsonb NOT NULL,
    removed JSONB DEFAULT '[]'::jsonb NOT NULL,
    PRIMARY KEY (exam_id)
);

CREATE TABLE auditor.findings (
    finding_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    session_start TIMESTAMP WITH TIME ZONE,
    stage VARCHAR(16) NOT NULL,
    kind VARCHAR(32) NOT NULL,
    severity VARCHAR(16) NOT NULL,
    subject TEXT DEFAULT '' NOT NULL,
    reason_th TEXT DEFAULT '' NOT NULL,
    detail JSONB DEFAULT '{}'::jsonb NOT NULL,
    action VARCHAR(16) DEFAULT 'none' NOT NULL,
    shadow BOOLEAN DEFAULT true NOT NULL,
    PRIMARY KEY (finding_id)
);
CREATE INDEX ix_auditor_findings_session ON auditor.findings (session_start, at);

-- a certified note held for the Admin: held -> released (used by the next skill writing) | rejected
CREATE TABLE auditor.holds (
    exam_id UUID NOT NULL,
    note VARCHAR(64) NOT NULL,
    status VARCHAR(16) DEFAULT 'held' NOT NULL,
    text TEXT DEFAULT '' NOT NULL,
    reason_th TEXT DEFAULT '' NOT NULL,
    finding_id UUID,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    decided_by VARCHAR(128),
    decided_at TIMESTAMP WITH TIME ZONE,
    PRIMARY KEY (exam_id, note)
);

-- rules the guard adds to its own checks (tighten only): proposed (shadow) | active | revoked
CREATE TABLE auditor.guard_rules (
    rule_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    kind VARCHAR(16) NOT NULL,
    pattern TEXT NOT NULL,
    reason_th TEXT DEFAULT '' NOT NULL,
    example TEXT DEFAULT '' NOT NULL,
    status VARCHAR(16) DEFAULT 'proposed' NOT NULL,
    finding_id UUID,
    decided_by VARCHAR(128),
    decided_at TIMESTAMP WITH TIME ZONE,
    PRIMARY KEY (rule_id),
    CONSTRAINT ck_guard_rule_kind CHECK (kind IN ('search_query', 'fetch_url', 'note_text'))
);

CREATE TABLE auditor.night_audits (
    session_start TIMESTAMP WITH TIME ZONE NOT NULL,
    ready_at TIMESTAMP WITH TIME ZONE NOT NULL,
    status VARCHAR(16) DEFAULT 'pending' NOT NULL,
    attempts INTEGER DEFAULT 0 NOT NULL,
    last_error TEXT DEFAULT '' NOT NULL,
    report JSONB DEFAULT '{}'::jsonb NOT NULL,
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (session_start)
);

CREATE TABLE auditor.usage (
    day DATE NOT NULL,
    calls INTEGER DEFAULT 0 NOT NULL,
    tokens BIGINT DEFAULT 0 NOT NULL,
    limit_noticed BOOLEAN DEFAULT false NOT NULL,
    PRIMARY KEY (day)
);

REVOKE ALL ON SCHEMA auditor FROM PUBLIC;
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'noras_guard') THEN
        GRANT USAGE ON SCHEMA auditor TO noras_guard;
        GRANT SELECT (kind, pattern, status) ON auditor.guard_rules TO noras_guard;
    END IF;
END $$;

UPDATE alembic_version SET version_num='0022_auditor' WHERE alembic_version.version_num = '0021_topic_supervision';

COMMIT;
