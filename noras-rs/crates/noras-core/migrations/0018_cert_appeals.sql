BEGIN;

-- Running upgrade 0017_hermes_runs -> 0018_cert_appeals
-- 2026-12-02 (user decisions, grill-me Q1-Q9): every note refused by the examiner may be appealed
-- by Hermes up to 3 times. One row per refused note: pending (continues at the start of the next
-- session), certified, accepted, final, admin (weakness found: the Admin decides on /skills),
-- admin_certified, admin_rejected. Certified notes not yet turned into skills have used_at NULL.

CREATE TABLE learning.cert_appeals (
    exam_id UUID NOT NULL,
    note VARCHAR(64) NOT NULL,
    status VARCHAR(20) NOT NULL,
    record JSONB DEFAULT '{}'::jsonb NOT NULL,
    evidence JSONB DEFAULT '{}'::jsonb NOT NULL,
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    decided_by VARCHAR(128),
    decided_at TIMESTAMP WITH TIME ZONE,
    used_at TIMESTAMP WITH TIME ZONE,
    PRIMARY KEY (exam_id, note)
);

CREATE INDEX ix_cert_appeals_status ON learning.cert_appeals (status);

UPDATE alembic_version SET version_num='0018_cert_appeals' WHERE alembic_version.version_num = '0017_hermes_runs';

COMMIT;
