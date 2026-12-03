BEGIN;

-- Running upgrade 0016_learning_notes -> 0017_hermes_runs
-- 2026-12-01: Core remembers the Hermes runs it started, so a Core restart can stop the runs it
-- lost (that day a recreated Core left a learning run going inside Hermes next to the new one).

CREATE TABLE hermes_runs (
    run_id VARCHAR(64) NOT NULL,
    started_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    purpose VARCHAR(120) DEFAULT '' NOT NULL,
    PRIMARY KEY (run_id)
);

UPDATE alembic_version SET version_num='0017_hermes_runs' WHERE alembic_version.version_num = '0016_learning_notes';

COMMIT;
