BEGIN;

-- Running upgrade 0005_learning_topics -> 0006_learning_exams

CREATE TABLE learning_exams (
    exam_id UUID NOT NULL, 
    night DATE NOT NULL, 
    status VARCHAR(16) DEFAULT 'running' NOT NULL, 
    questions INTEGER, 
    correct INTEGER, 
    certified BOOLEAN, 
    certificate JSONB, 
    details JSONB, 
    report TEXT, 
    error TEXT, 
    started_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    finished_at TIMESTAMP WITH TIME ZONE, 
    reported_at TIMESTAMP WITH TIME ZONE, 
    PRIMARY KEY (exam_id), 
    CONSTRAINT uq_learning_exams_night UNIQUE (night), 
    CONSTRAINT ck_learning_exams_status CHECK (status IN ('running', 'completed', 'no_learning', 'failed'))
);

UPDATE alembic_version SET version_num='0006_learning_exams' WHERE alembic_version.version_num = '0005_learning_topics';

COMMIT;

