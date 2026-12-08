//! Storage of supporter credentials (`supporter_credentials`, see
//! `migrations/0006_rewards.sql`). One row per (creator, supporter): every
//! attempt to issue rewrites it, so there is never a second credential.

use std::future::Future;

use sqlx::sqlite::{SqlitePool, SqliteRow};
use sqlx::Row;

use super::model::{Credential, CredentialStatus, StoredTx};
use crate::error::RepoError;

pub trait CredentialRepository: Send + Sync {
    /// The credential of `supporter` for `creator` (both `G...`), if any.
    fn get(&self, creator: &str, supporter: &str)
        -> impl Future<Output = Result<Option<Credential>, RepoError>> + Send;

    /// Starts an attempt to issue: the row, `pending` and without a
    /// transaction, created or reset from `pending` or `failed`. Never
    /// touches an `issued` or `revoked` one (returns `false` then).
    fn start_attempt(
        &self,
        creator: &str,
        supporter: &str,
        vc_id: &str,
        vault: &str,
        now: i64,
    ) -> impl Future<Output = Result<bool, RepoError>> + Send;

    /// Stores the signed issue transaction of the current attempt, before
    /// it is sent.
    fn store_tx(
        &self,
        creator: &str,
        supporter: &str,
        tx: &StoredTx,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// The issue landed (or the vault already held the credential).
    fn mark_issued(&self, creator: &str, supporter: &str, now: i64) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// The attempt failed; `error` is for operators, never for the browser.
    /// Drops the stored transaction: it is not sent again.
    fn mark_failed(
        &self,
        creator: &str,
        supporter: &str,
        error: &str,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// The holder revoked it in their vault.
    fn mark_revoked(&self, creator: &str, supporter: &str, now: i64) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// The vault was asked about a revocation at `now`.
    fn mark_checked(&self, creator: &str, supporter: &str, now: i64) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Credentials an attempt touched at or after `since`: started, retried,
    /// failed, issued or revoked then (each row once), for `creator` or for
    /// every creator. What the daily issuing caps count: every attempt
    /// rewrites `updated_at`, and a revocation only makes the count larger,
    /// never smaller.
    fn attempts_since(&self, creator: Option<&str>, since: i64) -> impl Future<Output = Result<u32, RepoError>> + Send;
}

#[derive(Debug, Clone)]
pub struct SqliteCredentialRepository {
    pool: SqlitePool,
}

impl SqliteCredentialRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    async fn set_status(
        &self,
        creator: &str,
        supporter: &str,
        status: CredentialStatus,
        now: i64,
    ) -> Result<(), RepoError> {
        let issued_at = (status == CredentialStatus::Issued).then_some(now);
        let result = sqlx::query(
            "UPDATE supporter_credentials \
             SET status = ?, updated_at = ?, issued_at = COALESCE(?, issued_at), \
                 checked_at = CASE WHEN ? IS NULL THEN checked_at ELSE ? END, error = NULL \
             WHERE creator = ? AND supporter = ?",
        )
        .bind(status.as_str())
        .bind(now)
        .bind(issued_at)
        .bind(issued_at)
        .bind(issued_at)
        .bind(creator)
        .bind(supporter)
        .execute(&self.pool)
        .await?;
        expect_one_row(result.rows_affected(), creator, supporter)
    }
}

impl CredentialRepository for SqliteCredentialRepository {
    async fn get(&self, creator: &str, supporter: &str) -> Result<Option<Credential>, RepoError> {
        let row = sqlx::query(
            "SELECT creator, supporter, vc_id, vault, status, tx_hash, signed_xdr, expires_at, issued_at, checked_at, updated_at \
             FROM supporter_credentials WHERE creator = ? AND supporter = ?",
        )
        .bind(creator)
        .bind(supporter)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(credential_from_row).transpose()
    }

    async fn start_attempt(
        &self,
        creator: &str,
        supporter: &str,
        vc_id: &str,
        vault: &str,
        now: i64,
    ) -> Result<bool, RepoError> {
        let result = sqlx::query(
            "INSERT INTO supporter_credentials \
             (creator, supporter, vc_id, vault, status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, 'pending', ?, ?) \
             ON CONFLICT (creator, supporter) DO UPDATE SET \
               vc_id = excluded.vc_id, vault = excluded.vault, status = 'pending', \
               tx_hash = NULL, signed_xdr = NULL, expires_at = NULL, error = NULL, \
               updated_at = excluded.updated_at \
             WHERE supporter_credentials.status IN ('pending', 'failed')",
        )
        .bind(creator)
        .bind(supporter)
        .bind(vc_id)
        .bind(vault)
        .bind(now)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    async fn store_tx(&self, creator: &str, supporter: &str, tx: &StoredTx, now: i64) -> Result<(), RepoError> {
        let result = sqlx::query(
            "UPDATE supporter_credentials \
             SET tx_hash = ?, signed_xdr = ?, expires_at = ?, updated_at = ? \
             WHERE creator = ? AND supporter = ? AND status = 'pending'",
        )
        .bind(tx.hash.as_str())
        .bind(tx.signed_xdr.as_str())
        .bind(tx.expires_at)
        .bind(now)
        .bind(creator)
        .bind(supporter)
        .execute(&self.pool)
        .await?;
        expect_one_row(result.rows_affected(), creator, supporter)
    }

    async fn mark_issued(&self, creator: &str, supporter: &str, now: i64) -> Result<(), RepoError> {
        self.set_status(creator, supporter, CredentialStatus::Issued, now).await
    }

    async fn mark_failed(&self, creator: &str, supporter: &str, error: &str, now: i64) -> Result<(), RepoError> {
        let result = sqlx::query(
            "UPDATE supporter_credentials \
             SET status = 'failed', error = ?, tx_hash = NULL, signed_xdr = NULL, expires_at = NULL, updated_at = ? \
             WHERE creator = ? AND supporter = ? AND status = 'pending'",
        )
        .bind(error)
        .bind(now)
        .bind(creator)
        .bind(supporter)
        .execute(&self.pool)
        .await?;
        expect_one_row(result.rows_affected(), creator, supporter)
    }

    async fn mark_revoked(&self, creator: &str, supporter: &str, now: i64) -> Result<(), RepoError> {
        self.set_status(creator, supporter, CredentialStatus::Revoked, now).await?;
        self.mark_checked(creator, supporter, now).await
    }

    async fn mark_checked(&self, creator: &str, supporter: &str, now: i64) -> Result<(), RepoError> {
        let result = sqlx::query("UPDATE supporter_credentials SET checked_at = ? WHERE creator = ? AND supporter = ?")
            .bind(now)
            .bind(creator)
            .bind(supporter)
            .execute(&self.pool)
            .await?;
        expect_one_row(result.rows_affected(), creator, supporter)
    }

    async fn attempts_since(&self, creator: Option<&str>, since: i64) -> Result<u32, RepoError> {
        let count: i64 = match creator {
            Some(creator) => {
                sqlx::query_scalar("SELECT COUNT(*) FROM supporter_credentials WHERE creator = ? AND updated_at >= ?")
                    .bind(creator)
                    .bind(since)
                    .fetch_one(&self.pool)
                    .await?
            }
            None => {
                sqlx::query_scalar("SELECT COUNT(*) FROM supporter_credentials WHERE updated_at >= ?")
                    .bind(since)
                    .fetch_one(&self.pool)
                    .await?
            }
        };
        u32::try_from(count).map_err(|_| RepoError::Corrupt(format!("credential count {count} out of range")))
    }
}

/// Every update targets a row the service just read under its lock: no row
/// means the data changed under it, which is a bug, never a silent no-op.
fn expect_one_row(rows: u64, creator: &str, supporter: &str) -> Result<(), RepoError> {
    if rows == 1 {
        Ok(())
    } else {
        Err(RepoError::Corrupt(format!(
            "credential of {supporter} for {creator}: expected to update 1 row, updated {rows}"
        )))
    }
}

fn credential_from_row(row: &SqliteRow) -> Result<Credential, RepoError> {
    let creator: String = row.try_get("creator")?;
    let supporter: String = row.try_get("supporter")?;
    let status: String = row.try_get("status")?;
    let status = CredentialStatus::parse(&status)
        .ok_or_else(|| RepoError::Corrupt(format!("credential of {supporter} for {creator}: status {status:?}")))?;
    let hash: Option<String> = row.try_get("tx_hash")?;
    let signed_xdr: Option<String> = row.try_get("signed_xdr")?;
    let expires_at: Option<i64> = row.try_get("expires_at")?;
    let tx = match (hash, signed_xdr, expires_at) {
        (Some(hash), Some(signed_xdr), Some(expires_at)) => Some(StoredTx {
            hash,
            signed_xdr,
            expires_at,
        }),
        (None, None, None) => None,
        _ => {
            return Err(RepoError::Corrupt(format!(
                "credential of {supporter} for {creator}: partial stored transaction"
            )))
        }
    };
    Ok(Credential {
        vc_id: row.try_get("vc_id")?,
        vault: row.try_get("vault")?,
        status,
        tx,
        issued_at: row.try_get("issued_at")?,
        checked_at: row.try_get("checked_at")?,
        updated_at: row.try_get("updated_at")?,
        creator,
        supporter,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;
    use crate::modules::creators::repository::insert;

    async fn repo() -> SqliteCredentialRepository {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        let creator = NewCreator {
            owner: "GCREATOR".into(),
            handle: "ana".into(),
            price: 1,
            event_id: "0000000000000000001-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        insert(&mut conn, &creator).await.expect("insert");
        drop(conn);
        SqliteCredentialRepository::new(pool)
    }

    fn tx(hash: &str) -> StoredTx {
        StoredTx {
            hash: hash.into(),
            signed_xdr: "AAAA".into(),
            expires_at: 500,
        }
    }

    #[tokio::test]
    async fn attempts_rewrite_the_one_row_until_it_is_issued() {
        let repo = repo().await;
        assert_eq!(repo.get("GCREATOR", "GFAN").await.expect("get"), None);

        assert!(repo.start_attempt("GCREATOR", "GFAN", "sup-GCREATOR", "CVAULT", 100).await.expect("start"));
        repo.store_tx("GCREATOR", "GFAN", &tx("aa"), 101).await.expect("store");
        let stored = repo.get("GCREATOR", "GFAN").await.expect("get").expect("row");
        assert_eq!(stored.status, CredentialStatus::Pending);
        assert_eq!(stored.tx, Some(tx("aa")));

        repo.mark_failed("GCREATOR", "GFAN", "boom", 102).await.expect("fail");
        let failed = repo.get("GCREATOR", "GFAN").await.expect("get").expect("row");
        assert_eq!((failed.status, failed.tx), (CredentialStatus::Failed, None));

        // A new attempt resets the failed row.
        assert!(repo.start_attempt("GCREATOR", "GFAN", "sup-GCREATOR", "CVAULT", 103).await.expect("restart"));
        repo.store_tx("GCREATOR", "GFAN", &tx("bb"), 104).await.expect("store");
        repo.mark_issued("GCREATOR", "GFAN", 105).await.expect("issued");
        let issued = repo.get("GCREATOR", "GFAN").await.expect("get").expect("row");
        assert_eq!(issued.status, CredentialStatus::Issued);
        assert_eq!((issued.issued_at, issued.checked_at), (Some(105), Some(105)));
        assert_eq!(issued.tx.map(|t| t.hash), Some("bb".into()), "the issue's hash stays for the explorer link");

        // Issued is final for attempts: nothing resets it.
        assert!(!repo.start_attempt("GCREATOR", "GFAN", "sup-GCREATOR", "CVAULT", 106).await.expect("no-op"));
        assert!(repo.mark_failed("GCREATOR", "GFAN", "late", 107).await.is_err(), "only a pending row fails");

        repo.mark_revoked("GCREATOR", "GFAN", 108).await.expect("revoke");
        let revoked = repo.get("GCREATOR", "GFAN").await.expect("get").expect("row");
        assert_eq!((revoked.status, revoked.issued_at, revoked.checked_at), (CredentialStatus::Revoked, Some(105), Some(108)));
        assert!(!repo.start_attempt("GCREATOR", "GFAN", "sup-GCREATOR", "CVAULT", 109).await.expect("no-op"));
    }

    #[tokio::test]
    async fn counts_the_attempts_touched_since_a_time() {
        let repo = repo().await;
        let mut conn = repo.pool.acquire().await.expect("connection");
        let other = NewCreator {
            owner: "GOTHER".into(),
            handle: "bo".into(),
            price: 1,
            event_id: "0000000000000000002-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        insert(&mut conn, &other).await.expect("insert");
        drop(conn);

        assert!(repo.start_attempt("GCREATOR", "GFAN1", "sup-GCREATOR", "CVAULT", 100).await.expect("start"));
        assert!(repo.start_attempt("GCREATOR", "GFAN2", "sup-GCREATOR", "CVAULT", 200).await.expect("start"));
        assert!(repo.start_attempt("GOTHER", "GFAN1", "sup-GOTHER", "CVAULT", 200).await.expect("start"));
        assert_eq!(repo.attempts_since(Some("GCREATOR"), 150).await.expect("count"), 1);
        assert_eq!(repo.attempts_since(Some("GCREATOR"), 100).await.expect("count"), 2);
        assert_eq!(repo.attempts_since(None, 150).await.expect("count"), 2);

        // A later failure or retry of the old attempt brings it back in the window.
        repo.mark_failed("GCREATOR", "GFAN1", "boom", 300).await.expect("fail");
        assert_eq!(repo.attempts_since(Some("GCREATOR"), 250).await.expect("count"), 1);
        assert_eq!(repo.attempts_since(None, 250).await.expect("count"), 1);
        assert_eq!(repo.attempts_since(Some("GNOBODY"), 0).await.expect("count"), 0);
    }

    #[tokio::test]
    async fn rows_need_a_registered_creator_and_updates_a_row() {
        let repo = repo().await;
        assert!(repo.start_attempt("GNOBODY", "GFAN", "sup-GNOBODY", "CVAULT", 1).await.is_err());
        assert!(repo.mark_issued("GCREATOR", "GFAN", 1).await.is_err(), "no row to update");
    }
}
