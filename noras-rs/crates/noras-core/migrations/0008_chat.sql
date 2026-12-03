BEGIN;

-- Running upgrade 0007_daily_reports -> 0008_chat

CREATE TABLE chat_threads (
    thread_id VARCHAR(32) NOT NULL, 
    zabbix_event_id VARCHAR(20), 
    host VARCHAR(255), 
    context TEXT, 
    created_by VARCHAR(64), 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (thread_id)
);

CREATE TABLE chat_messages (
    message_id BIGSERIAL NOT NULL, 
    thread_id VARCHAR(32) NOT NULL, 
    role VARCHAR(16) NOT NULL, 
    author VARCHAR(64), 
    content TEXT NOT NULL, 
    model VARCHAR(128), 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (message_id), 
    CONSTRAINT ck_chat_messages_role CHECK (role IN ('user', 'assistant'))
);

CREATE INDEX ix_chat_messages_thread_id ON chat_messages (thread_id);

UPDATE alembic_version SET version_num='0008_chat' WHERE alembic_version.version_num = '0007_daily_reports';

COMMIT;

