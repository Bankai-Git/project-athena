//! PostgreSQL access (database `noras`). Plain SQL with sqlx; the tables are the ones the
//! Alembic migrations created (see migrate.rs).
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::time::Duration;

pub type Pool = PgPool;

/// DATABASE_URL as Compose sets it ("postgresql+psycopg://..."), without the driver suffix.
pub fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL").ok()?.trim().to_string();
    if url.is_empty() {
        return None;
    }
    Some(url.replacen("postgresql+psycopg://", "postgresql://", 1).replacen("postgres+psycopg://", "postgresql://", 1))
}

/// A lazy pool (like SQLAlchemy's engine: connects on first use, 5 + 5 connections).
pub fn connect_lazy(url: &str) -> anyhow::Result<Pool> {
    Ok(PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .test_before_acquire(true)
        .connect_lazy(url)?)
}

/// Python's error[:n] for messages stored in TEXT columns.
pub fn cut(s: &str, n: usize) -> String {
    noras_common::head(s, n)
}
