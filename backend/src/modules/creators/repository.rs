//! Storage of creators (`creators` table, see `migrations/0001_init.sql`),
//! their off-chain profiles (`profiles`, see `migrations/0003_profiles.sql`)
//! and their supporter rewards (`creator_rewards`, see
//! `migrations/0006_rewards.sql`).

use std::future::Future;

use sqlx::sqlite::{SqliteConnection, SqlitePool, SqliteRow};
use sqlx::Row;

use super::model::{CreatorRecord, NewCreator};
use super::profile::Profile;
use super::rewards::Rewards;
use crate::error::RepoError;

/// Access to creators and their profiles, used by the services.
pub trait CreatorRepository: Send + Sync {
    fn by_handle(&self, handle: &str) -> impl Future<Output = Result<Option<CreatorRecord>, RepoError>> + Send;

    fn by_owner(&self, owner: &str) -> impl Future<Output = Result<Option<CreatorRecord>, RepoError>> + Send;

    fn count(&self) -> impl Future<Output = Result<u32, RepoError>> + Send;

    /// The saved profile of `handle`, `None` if it never saved one.
    fn profile(&self, handle: &str) -> impl Future<Output = Result<Option<Profile>, RepoError>> + Send;

    /// Saves the profile of `handle` signed at `signed_at` (unix seconds).
    /// Returns `false`, saving nothing, when the stored profile was signed at
    /// the same time or later: that is a replay or an out-of-order request.
    fn save_profile(
        &self,
        handle: &str,
        profile: &Profile,
        signed_at: i64,
    ) -> impl Future<Output = Result<bool, RepoError>> + Send;

    /// The saved rewards of `handle`, `None` if it never saved them.
    fn rewards(&self, handle: &str) -> impl Future<Output = Result<Option<Rewards>, RepoError>> + Send;

    /// Saves the rewards of `handle` signed at `signed_at`, with the same
    /// replay rule as [`CreatorRepository::save_profile`].
    fn save_rewards(
        &self,
        handle: &str,
        rewards: &Rewards,
        signed_at: i64,
    ) -> impl Future<Output = Result<bool, RepoError>> + Send;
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

    async fn profile(&self, handle: &str) -> Result<Option<Profile>, RepoError> {
        let row = sqlx::query("SELECT display_name, bio, avatar_url FROM profiles WHERE handle = ?")
            .bind(handle)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|row| -> Result<Profile, RepoError> {
            Ok(Profile {
                display_name: row.try_get("display_name")?,
                bio: row.try_get("bio")?,
                avatar_url: row.try_get("avatar_url")?,
            })
        })
        .transpose()
    }

    async fn save_profile(&self, handle: &str, profile: &Profile, signed_at: i64) -> Result<bool, RepoError> {
        // One statement, so two concurrent updates cannot both pass the
        // "newer than the saved one" check.
        let result = sqlx::query(
            "INSERT INTO profiles (handle, display_name, bio, avatar_url, updated_at) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (handle) DO UPDATE SET \
               display_name = excluded.display_name, \
               bio = excluded.bio, \
               avatar_url = excluded.avatar_url, \
               updated_at = excluded.updated_at \
             WHERE excluded.updated_at > profiles.updated_at",
        )
        .bind(handle)
        .bind(profile.display_name.as_deref())
        .bind(profile.bio.as_deref())
        .bind(profile.avatar_url.as_deref())
        .bind(signed_at)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    async fn rewards(&self, handle: &str) -> Result<Option<Rewards>, RepoError> {
        let row = sqlx::query("SELECT threshold, exclusive_text, exclusive_url FROM creator_rewards WHERE handle = ?")
            .bind(handle)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|row| -> Result<Rewards, RepoError> {
            let threshold: i64 = row.try_get("threshold")?;
            Ok(Rewards {
                threshold: u32::try_from(threshold)
                    .map_err(|_| RepoError::Corrupt(format!("{handle}: threshold {threshold} out of range")))?,
                exclusive_text: row.try_get("exclusive_text")?,
                exclusive_url: row.try_get("exclusive_url")?,
            })
        })
        .transpose()
    }

    async fn save_rewards(&self, handle: &str, rewards: &Rewards, signed_at: i64) -> Result<bool, RepoError> {
        // One statement, like `save_profile`: two concurrent updates cannot
        // both pass the "newer than the saved one" check.
        let result = sqlx::query(
            "INSERT INTO creator_rewards (handle, threshold, exclusive_text, exclusive_url, updated_at) \
             VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (handle) DO UPDATE SET \
               threshold = excluded.threshold, \
               exclusive_text = excluded.exclusive_text, \
               exclusive_url = excluded.exclusive_url, \
               updated_at = excluded.updated_at \
             WHERE excluded.updated_at > creator_rewards.updated_at",
        )
        .bind(handle)
        .bind(i64::from(rewards.threshold))
        .bind(rewards.exclusive_text.as_deref())
        .bind(rewards.exclusive_url.as_deref())
        .bind(signed_at)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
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

    #[tokio::test]
    async fn saves_profiles_only_when_newer() {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        insert(&mut conn, &creator("GANA", "ana")).await.expect("insert");
        drop(conn);
        let repo = SqliteCreatorRepository::new(pool);
        assert_eq!(repo.profile("ana").await.expect("query"), None);

        let first = Profile {
            display_name: Some("Ana".into()),
            bio: None,
            avatar_url: Some("https://cdn.example/ana.png".into()),
        };
        assert!(repo.save_profile("ana", &first, 100).await.expect("save"));
        assert_eq!(repo.profile("ana").await.expect("query"), Some(first.clone()));

        let second = Profile {
            bio: Some("Hola".into()),
            ..Profile::default()
        };
        // Same or older timestamp: a replay, nothing changes.
        assert!(!repo.save_profile("ana", &second, 100).await.expect("replay"));
        assert!(!repo.save_profile("ana", &second, 99).await.expect("older"));
        assert_eq!(repo.profile("ana").await.expect("query"), Some(first));

        assert!(repo.save_profile("ana", &second, 101).await.expect("newer"));
        assert_eq!(repo.profile("ana").await.expect("query"), Some(second));
    }

    #[tokio::test]
    async fn saves_rewards_only_when_newer() {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        insert(&mut conn, &creator("GANA", "ana")).await.expect("insert");
        drop(conn);
        let repo = SqliteCreatorRepository::new(pool);
        assert_eq!(repo.rewards("ana").await.expect("query"), None);

        let first = Rewards {
            threshold: 5,
            exclusive_text: Some("Gracias".into()),
            exclusive_url: None,
        };
        assert!(repo.save_rewards("ana", &first, 100).await.expect("save"));
        assert_eq!(repo.rewards("ana").await.expect("query"), Some(first.clone()));
        assert!(!repo.save_rewards("ana", &Rewards::default(), 100).await.expect("replay"));
        assert!(!repo.save_rewards("ana", &Rewards::default(), 99).await.expect("older"));
        assert_eq!(repo.rewards("ana").await.expect("query"), Some(first));
        assert!(repo.save_rewards("ana", &Rewards::default(), 101).await.expect("newer"));
        assert_eq!(repo.rewards("ana").await.expect("query"), Some(Rewards::default()));
        assert!(repo.save_rewards("nobody", &Rewards::default(), 1).await.is_err(), "unknown handle");
    }

    #[tokio::test]
    async fn profile_needs_a_registered_handle() {
        let repo = SqliteCreatorRepository::new(connect_in_memory().await);
        let err = repo.save_profile("nobody", &Profile::default(), 1).await;
        assert!(err.is_err(), "foreign key must reject unknown handles: {err:?}");
    }
}
