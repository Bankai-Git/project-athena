BEGIN;

-- Running upgrade 0025_guard_topic_checks -> 0026_auditor_caps
-- 2026-12-05 (user, grill Q6-Q9): every question the auditor asks Gemini for a capped job is counted
-- here (job + key, e.g. guard + topic, steer + topic_id); a question refused at its cap is kept with
-- capped = true and counted in the night report. Learned per-minute limits are cleared: they were
-- guessed from 429s (TPM 1000, RPM 1) and hid models that work.

CREATE TABLE auditor.job_asks (
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    job VARCHAR(32) NOT NULL,
    key TEXT DEFAULT '' NOT NULL,
    capped BOOLEAN DEFAULT false NOT NULL
);
CREATE INDEX ix_auditor_job_asks ON auditor.job_asks (job, key, at);

UPDATE auditor.model_state SET learned_rpm = NULL, learned_tpm = NULL, updated_at = now();

UPDATE alembic_version SET version_num='0026_auditor_caps' WHERE alembic_version.version_num = '0025_guard_topic_checks';

COMMIT;
