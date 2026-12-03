BEGIN;

-- Running upgrade 0004_learning_events -> 0005_learning_topics

CREATE TABLE learning_topics (
    topic_id UUID NOT NULL, 
    topic_key VARCHAR(255) NOT NULL, 
    night DATE NOT NULL, 
    origin VARCHAR(32) NOT NULL, 
    topic TEXT NOT NULL, 
    status VARCHAR(16) DEFAULT 'pending' NOT NULL, 
    result TEXT, 
    error TEXT, 
    requested_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    completed_at TIMESTAMP WITH TIME ZONE, 
    PRIMARY KEY (topic_id), 
    CONSTRAINT uq_learning_topics_key_night UNIQUE (topic_key, night), 
    CONSTRAINT ck_learning_topics_status CHECK (status IN ('pending', 'learning', 'completed', 'failed'))
);

UPDATE alembic_version SET version_num='0005_learning_topics' WHERE alembic_version.version_num = '0004_learning_events';

COMMIT;

