BEGIN;

-- Running upgrade 0022_auditor -> 0023_auditor_models
-- 2026-12-04 (user decisions, grill-me Q1–Q6): the auditor switches Gemini models by itself
-- (overload, per-minute limit, daily quota, refusal) and counts its own tokens per model, since
-- the free tier's limits cannot be read through the API. Limits come from NORAS_AUDITOR_LIMITS
-- (the Admin copies them from AI Studio) or are learned from the 429s (90 % of what was used).

CREATE TABLE auditor.model_calls (
    call_id BIGSERIAL NOT NULL,
    at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    model VARCHAR(64) NOT NULL,
    outcome VARCHAR(16) NOT NULL,
    input_tokens BIGINT DEFAULT 0 NOT NULL,
    output_tokens BIGINT DEFAULT 0 NOT NULL,
    thought_tokens BIGINT DEFAULT 0 NOT NULL,
    est_input_tokens BIGINT DEFAULT 0 NOT NULL,
    error TEXT DEFAULT '' NOT NULL,
    PRIMARY KEY (call_id)
);
CREATE INDEX ix_auditor_model_calls ON auditor.model_calls (model, at);

CREATE TABLE auditor.model_state (
    model VARCHAR(64) NOT NULL,
    pause_until TIMESTAMP WITH TIME ZONE,
    learned_rpm INTEGER,
    learned_tpm BIGINT,
    learned_rpd INTEGER,
    chars_per_token DOUBLE PRECISION DEFAULT 3.0 NOT NULL,
    reason VARCHAR(16) DEFAULT '' NOT NULL,
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    PRIMARY KEY (model)
);

UPDATE alembic_version SET version_num='0023_auditor_models' WHERE alembic_version.version_num = '0022_auditor';

COMMIT;
