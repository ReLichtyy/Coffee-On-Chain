//! SQLite pool and schema migrations (`backend/migrations/`).

use std::str::FromStr;
use std::time::Duration;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use thiserror::Error;

/// Migrations embedded at compile time from `backend/migrations/`.
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

const MAX_CONNECTIONS: u32 = 5;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum DbError {
    #[error("invalid DATABASE_URL {url:?}: {source}")]
    InvalidUrl { url: String, source: sqlx::Error },
    #[error("could not open the database: {0}")]
    Connect(#[source] sqlx::Error),
    #[error("could not run migrations: {0}")]
    Migrate(#[from] MigrateError),
}

/// Opens (creating if missing) the database and applies pending migrations.
pub async fn connect(database_url: &str) -> Result<SqlitePool, DbError> {
    let options = SqliteConnectOptions::from_str(database_url)
        .map_err(|source| DbError::InvalidUrl {
            url: database_url.to_string(),
            source,
        })?
        .create_if_missing(true)
        // WAL lets the API read while the indexer writes.
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(BUSY_TIMEOUT);

    let pool = SqlitePoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect_with(options)
        .await
        .map_err(DbError::Connect)?;

    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

/// Fresh, migrated in-memory database for tests. One connection that never
/// expires, so the in-memory data lives as long as the pool.
#[cfg(test)]
pub async fn connect_in_memory() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:").expect("valid in-memory url");
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None::<Duration>)
        .max_lifetime(None::<Duration>)
        .connect_with(options)
        .await
        .expect("open in-memory database");
    MIGRATOR.run(&pool).await.expect("run migrations");
    pool
}
