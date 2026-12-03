BEGIN;

-- Running upgrade 0009_chat_clear -> 0010_analysis_skipped

ALTER TABLE alert_analyses DROP CONSTRAINT ck_alert_analyses_status;

ALTER TABLE alert_analyses ADD CONSTRAINT ck_alert_analyses_status CHECK (status IN ('pending', 'analyzing', 'completed', 'failed', 'skipped'));

UPDATE alembic_version SET version_num='0010_analysis_skipped' WHERE alembic_version.version_num = '0009_chat_clear';

COMMIT;

