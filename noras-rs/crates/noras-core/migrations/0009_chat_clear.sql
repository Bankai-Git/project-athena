BEGIN;

-- Running upgrade 0008_chat -> 0009_chat_clear

ALTER TABLE chat_threads ADD COLUMN cleared_at TIMESTAMP WITH TIME ZONE;

ALTER TABLE chat_threads ADD COLUMN cleared_by VARCHAR(64);

UPDATE alembic_version SET version_num='0009_chat_clear' WHERE alembic_version.version_num = '0008_chat';

COMMIT;

