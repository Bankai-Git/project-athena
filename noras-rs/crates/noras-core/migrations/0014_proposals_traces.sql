BEGIN;

-- Running upgrade 0013_practical_exams -> 0014_proposals_traces
-- 2026-11-30 (user decisions): skills Hermes proposes outside the learning flow become learning
-- topics; every hybrid alert analysis keeps a masked trace for later fine-tuning.

CREATE TABLE learning.skill_proposals (
    proposal_id UUID NOT NULL,
    at TIMESTAMP WITH TIME ZONE NOT NULL,
    skill VARCHAR(64) DEFAULT '' NOT NULL,
    action VARCHAR(16) DEFAULT '' NOT NULL,
    content TEXT DEFAULT '' NOT NULL,
    why_not_saved TEXT DEFAULT '' NOT NULL,
    status VARCHAR(16) DEFAULT 'queued' NOT NULL,
    topic_id UUID,
    PRIMARY KEY (proposal_id),
    CONSTRAINT uq_skill_proposals UNIQUE (at, skill)
);

CREATE TABLE analysis_traces (
    analysis_id UUID NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    tool_model VARCHAR(128) DEFAULT '' NOT NULL,
    answer_model VARCHAR(128) DEFAULT '' NOT NULL,
    tool_calls INTEGER DEFAULT 0 NOT NULL,
    messages JSONB NOT NULL,
    PRIMARY KEY (analysis_id)
);

CREATE INDEX ix_analysis_traces_created_at ON analysis_traces (created_at);

UPDATE alembic_version SET version_num='0014_proposals_traces' WHERE alembic_version.version_num = '0013_practical_exams';

COMMIT;
