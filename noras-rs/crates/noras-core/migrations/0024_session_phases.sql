BEGIN;

-- Running upgrade 0023_auditor_models -> 0024_session_phases
-- 2026-12-04 (user decisions, grill-me Q1–Q8): a phase that finishes early moves the next one up
-- (learning -> written exam -> practical exam), each phase keeps its normal length from its real
-- start, and the session closes as soon as the practical exam is done or skipped. The real times
-- are kept here; closed_at ends the session for Core (resolutions and background review may run).

CREATE TABLE learning.session_phases (
    session_start TIMESTAMP WITH TIME ZONE NOT NULL,
    idle_since TIMESTAMP WITH TIME ZONE,
    learning_ended_at TIMESTAMP WITH TIME ZONE,
    learning_end_reason TEXT DEFAULT '' NOT NULL,
    written_started_at TIMESTAMP WITH TIME ZONE,
    written_ended_at TIMESTAMP WITH TIME ZONE,
    practical_started_at TIMESTAMP WITH TIME ZONE,
    practical_ended_at TIMESTAMP WITH TIME ZONE,
    closed_at TIMESTAMP WITH TIME ZONE,
    planned_end TIMESTAMP WITH TIME ZONE,
    PRIMARY KEY (session_start)
);

UPDATE alembic_version SET version_num='0024_session_phases' WHERE alembic_version.version_num = '0023_auditor_models';

COMMIT;
