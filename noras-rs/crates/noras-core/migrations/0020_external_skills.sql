BEGIN;

-- Running upgrade 0019_learning_pauses -> 0020_external_skills
-- 2026-12-03 (user decisions): skills the Admin installs from outside (npx skills add), seen by Core
-- through hermes-tools; never examined or certified; shown on /skills.

CREATE TABLE learning.external_skills (
    name VARCHAR(128) NOT NULL,
    source VARCHAR(256) DEFAULT '' NOT NULL,
    source_url VARCHAR(512) DEFAULT '' NOT NULL,
    commit_sha VARCHAR(64) DEFAULT '' NOT NULL,
    installed_at VARCHAR(40) DEFAULT '' NOT NULL,
    updated_at VARCHAR(40) DEFAULT '' NOT NULL,
    description TEXT DEFAULT '' NOT NULL,
    findings JSONB DEFAULT '[]'::jsonb NOT NULL,
    content TEXT DEFAULT '' NOT NULL,
    seen_at TIMESTAMP WITH TIME ZONE DEFAULT now() NOT NULL,
    removed_at TIMESTAMP WITH TIME ZONE,
    PRIMARY KEY (name)
);

UPDATE alembic_version SET version_num='0020_external_skills' WHERE alembic_version.version_num = '0019_learning_pauses';

COMMIT;
