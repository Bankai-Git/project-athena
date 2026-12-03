//! Bring database `noras` to the newest schema. The history is Alembic's (table
//! alembic_version keeps working): each revision is the SQL Alembic generated for it
//! (`alembic upgrade prev:rev --sql`, 2026-11-29), run in its own transaction.
use anyhow::Context;

pub const REVISIONS: [(&str, &str); 20] = [
    ("0001_initial_schema", include_str!("../migrations/0001_initial_schema.sql")),
    ("0002_incident_management", include_str!("../migrations/0002_incident_management.sql")),
    ("0003_alert_analyses", include_str!("../migrations/0003_alert_analyses.sql")),
    ("0004_learning_events", include_str!("../migrations/0004_learning_events.sql")),
    ("0005_learning_topics", include_str!("../migrations/0005_learning_topics.sql")),
    ("0006_learning_exams", include_str!("../migrations/0006_learning_exams.sql")),
    ("0007_daily_reports", include_str!("../migrations/0007_daily_reports.sql")),
    ("0008_chat", include_str!("../migrations/0008_chat.sql")),
    ("0009_chat_clear", include_str!("../migrations/0009_chat_clear.sql")),
    ("0010_analysis_skipped", include_str!("../migrations/0010_analysis_skipped.sql")),
    ("0011_learning_internet", include_str!("../migrations/0011_learning_internet.sql")),
    ("0012_learning_schema", include_str!("../migrations/0012_learning_schema.sql")),
    ("0013_practical_exams", include_str!("../migrations/0013_practical_exams.sql")),
    ("0014_proposals_traces", include_str!("../migrations/0014_proposals_traces.sql")),
    ("0015_devices", include_str!("../migrations/0015_devices.sql")),
    ("0016_learning_notes", include_str!("../migrations/0016_learning_notes.sql")),
    ("0017_hermes_runs", include_str!("../migrations/0017_hermes_runs.sql")),
    ("0018_cert_appeals", include_str!("../migrations/0018_cert_appeals.sql")),
    ("0019_learning_pauses", include_str!("../migrations/0019_learning_pauses.sql")),
    ("0020_external_skills", include_str!("../migrations/0020_external_skills.sql")),
];

/// The revision body without Alembic's own BEGIN/COMMIT (the runner owns the transaction).
pub fn body(sql: &str) -> String {
    sql.lines().filter(|l| !matches!(l.trim(), "BEGIN;" | "COMMIT;")).collect::<Vec<_>>().join("\n")
}

/// Revisions still to apply after `current` (None = empty database).
pub fn pending(current: Option<&str>) -> anyhow::Result<Vec<(&'static str, &'static str)>> {
    let start = match current {
        None => 0,
        Some(c) => REVISIONS.iter().position(|(r, _)| *r == c).map(|i| i + 1)
            .with_context(|| format!("unknown schema revision {c} (newer than this program?)"))?,
    };
    Ok(REVISIONS[start..].to_vec())
}

pub async fn run() -> anyhow::Result<()> {
    let url = crate::db::database_url().context("DATABASE_URL is not set")?;
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await?;
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('public.alembic_version') IS NOT NULL").fetch_one(&pool).await?;
    let current: Option<String> = if exists {
        sqlx::query_scalar("SELECT version_num FROM alembic_version LIMIT 1").fetch_optional(&pool).await?
    } else {
        None
    };
    let todo = pending(current.as_deref())?;
    if todo.is_empty() {
        tracing::info!("Database schema is current ({})", current.unwrap_or_default());
        return Ok(());
    }
    for (rev, sql) in todo {
        let mut tx = pool.begin().await?;
        sqlx::raw_sql(&body(sql)).execute(&mut *tx).await.with_context(|| format!("revision {rev}"))?;
        tx.commit().await?;
        tracing::info!("Database schema: applied {rev}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chain() {
        assert_eq!(pending(Some("0013_practical_exams")).unwrap().len(), 7);
        assert_eq!(pending(Some("0014_proposals_traces")).unwrap().len(), 6);
        assert_eq!(pending(Some("0015_devices")).unwrap().len(), 5);
        assert_eq!(pending(Some("0016_learning_notes")).unwrap().len(), 4);
        assert_eq!(pending(Some("0017_hermes_runs")).unwrap().len(), 3);
        assert_eq!(pending(Some("0018_cert_appeals")).unwrap().len(), 2);
        assert_eq!(pending(Some("0019_learning_pauses")).unwrap().len(), 1);
        assert_eq!(pending(Some("0020_external_skills")).unwrap().len(), 0);
        assert_eq!(pending(Some("0011_learning_internet")).unwrap()[0].0, "0012_learning_schema");
        assert_eq!(pending(None).unwrap().len(), 20);
        assert!(pending(Some("9999_x")).is_err());
        for (rev, sql) in REVISIONS {
            let b = body(sql);
            assert!(!b.contains("BEGIN;") && b.contains("alembic_version") && b.contains(rev), "{rev}");
        }
    }
}
