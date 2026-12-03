BEGIN;

-- Running upgrade 0018_cert_appeals -> 0019_learning_pauses
-- 2026-12-03 (user decisions): an alert pauses learning; each pause is kept so the learning
-- session (night window or make-up) is extended by the time it lost.

CREATE TABLE learning_pauses (
    started_at TIMESTAMP WITH TIME ZONE NOT NULL,
    ended_at TIMESTAMP WITH TIME ZONE NOT NULL,
    purpose VARCHAR(120) DEFAULT '' NOT NULL,
    PRIMARY KEY (started_at, purpose)
);

UPDATE alembic_version SET version_num='0019_learning_pauses' WHERE alembic_version.version_num = '0018_cert_appeals';

COMMIT;
