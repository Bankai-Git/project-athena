BEGIN;

-- Running upgrade 0006_learning_exams -> 0007_daily_reports

CREATE TABLE daily_reports (
    report_date DATE NOT NULL, 
    period_from TIMESTAMP WITH TIME ZONE NOT NULL, 
    period_to TIMESTAMP WITH TIME ZONE NOT NULL, 
    data JSONB NOT NULL, 
    report TEXT NOT NULL, 
    attempts INTEGER DEFAULT '0' NOT NULL, 
    sent_at TIMESTAMP WITH TIME ZONE, 
    error TEXT, 
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL, 
    PRIMARY KEY (report_date)
);

UPDATE alembic_version SET version_num='0007_daily_reports' WHERE alembic_version.version_num = '0006_learning_exams';

COMMIT;

