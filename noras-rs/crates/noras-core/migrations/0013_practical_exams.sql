BEGIN;

-- Running upgrade 0012_learning_schema -> 0013_practical_exams

CREATE TABLE learning.practical_exams (
    exam_id UUID NOT NULL, 
    session_start TIMESTAMP WITH TIME ZONE NOT NULL, 
    started_at TIMESTAMP WITH TIME ZONE NOT NULL, 
    finished_at TIMESTAMP WITH TIME ZONE, 
    status VARCHAR(16) NOT NULL, 
    details JSONB DEFAULT '{}' NOT NULL, 
    PRIMARY KEY (exam_id)
);

CREATE INDEX ix_learning_practical_exams_session_start ON learning.practical_exams (session_start);

UPDATE alembic_version SET version_num='0013_practical_exams' WHERE alembic_version.version_num = '0012_learning_schema';

COMMIT;

