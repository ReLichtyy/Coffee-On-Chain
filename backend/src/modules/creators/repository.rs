//! Storage of creators (`creators` table, see `migrations/0001_init.sql`).

use std::future::Future;

use sqlx::sqlite::{SqliteConnection, SqlitePool, SqliteRow};
use sqlx::Row;

use super::model::{CreatorRecord, NewCreator};
use crate::error::RepoError;

/// Read access to creators, used by the services.
pub trait CreatorRepository: Send + Sync {
    fn by_handle(&self, handle: &str) -> impl Future<Output = Result<Option<CreatorRecord>, RepoError>> + Send;

    fn by_owner(&self, owner: &str) -> impl Future<Output = Result<Option<CreatorRecord>, RepoError>> + Send;

    fn count(&self) -> impl Future<Output = Result<u32, RepoError>> + Send;
}

#[derive(Debug, Clone)]
pub struct SqliteCreatorRepository {
    pool: SqlitePool,
}

impl SqliteCreatorRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl CreatorRepository for SqliteCreatorRepository {
    async fn by_handle(&self, handle: &str) -> Result<Option<CreatorRecord>, RepoError> {
        let row = sqlx::query("SELECT owner, handle, price FROM creators WHERE handle = ?")
            .bind(handle)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(record_from_row).transpose()
    }

    async fn by_owner(&self, owner: &str) -> Result<Option<CreatorRecord>, RepoError> {
        let row = sqlx::query("SELECT owner, handle, price FROM creators WHERE owner = ?")
            .bind(owner)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(record_from_row).transpose()
    }

    async fn count(&self) -> Result<u32, RepoError> {
        let row = sqlx::query("SELECT COUNT(*) AS n FROM creators")
            .fetch_one(&self.pool)
            .await?;
        let n: i64 = row.try_get("n")?;
        u32::try_from(n).map_err(|_| RepoError::Corrupt(format!("creator count {n} out of range")))
    }
}

/// Stores a creator. Idempotent by event id only: returns `false` if this
/// event was already stored. Any other conflict (same owner or handle from a
/// different event) is an error: the contract rejects both, so it means the
/// data is inconsistent and the indexer must not move past it.
/// Takes a connection so the indexer can write a whole page in one transaction.
pub async fn insert(conn: &mut SqliteConnection, creator: &NewCreator) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO creators \
         (owner, handle, price, event_id, registered_ledger, registered_at) \
         VALUES (?, ?, ?, ?, ?, ?) \
         ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(creator.owner.as_str())
    .bind(creator.handle.as_str())
    .bind(creator.price.to_string())
    .bind(creator.event_id.as_str())
    .bind(i64::from(creator.ledger))
    .bind(creator.registered_at.as_str())
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

fn record_from_row(row: &SqliteRow) -> Result<CreatorRecord, RepoError> {
    Ok(CreatorRecord {
        owner: row.try_get("owner")?,
        handle: row.try_get("handle")?,
        price: row.try_get("price")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;

    fn creator(owner: &str, handle: &str) -> NewCreator {
        creator_with_event(owner, handle, 0)
    }

    fn creator_with_event(owner: &str, handle: &str, index: u32) -> NewCreator {
        NewCreator {
            owner: owner.into(),
            handle: handle.into(),
            price: 10_000_000,
            event_id: format!("{:019}-{:010}", owner.len(), index),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        }
    }

    #[tokio::test]
    async fn stores_and_reads_creators() {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        assert!(insert(&mut conn, &creator("GANA", "ana")).await.expect("insert"));
        assert!(!insert(&mut conn, &creator("GANA", "ana")).await.expect("re-insert"));
        drop(conn);

        let repo = SqliteCreatorRepository::new(pool);
        let by_handle = repo.by_handle("ana").await.expect("query").expect("found");
        assert_eq!(
            by_handle,
            CreatorRecord {
                owner: "GANA".into(),
                handle: "ana".into(),
                price: "10000000".into()
            }
        );
        assert_eq!(repo.by_owner("GANA").await.expect("query"), Some(by_handle));
        assert_eq!(repo.by_handle("nobody").await.expect("query"), None);
        assert_eq!(repo.count().await.expect("count"), 1);
    }

    #[tokio::test]
    async fn conflict_from_another_event_is_an_error() {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        assert!(insert(&mut conn, &creator_with_event("GANA", "ana", 1)).await.expect("insert"));

        // Same handle, other owner, other event: the contract forbids it.
        let err = insert(&mut conn, &creator_with_event("GBOB", "ana", 2)).await;
        assert!(err.is_err(), "handle conflict must not be swallowed: {err:?}");
        // Same owner, other handle, other event: also forbidden by the contract.
        let err = insert(&mut conn, &creator_with_event("GANA", "other", 3)).await;
        assert!(err.is_err(), "owner conflict must not be swallowed: {err:?}");
        // Replaying the stored event is still a harmless duplicate.
        assert!(!insert(&mut conn, &creator_with_event("GANA", "ana", 1)).await.expect("re-insert"));
    }
}
