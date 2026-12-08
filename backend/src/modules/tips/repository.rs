//! Storage of tips (`tips` table, see `migrations/0001_init.sql`).

use std::future::Future;

use sqlx::sqlite::{SqliteConnection, SqlitePool, SqliteRow};
use sqlx::Row;

use super::model::{NewTip, TipView, Totals};
use crate::error::RepoError;

/// Read access to tips, used by the services.
pub trait TipRepository: Send + Sync {
    /// Tips of `creator`, newest first, strictly older than `before` (an event id).
    fn page(
        &self,
        creator: &str,
        before: Option<&str>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<TipView>, RepoError>> + Send;

    /// Aggregate of the tips to `creator`, optionally only from `supporter`.
    fn totals(
        &self,
        creator: &str,
        supporter: Option<&str>,
    ) -> impl Future<Output = Result<Totals, RepoError>> + Send;

    /// Tips from `supporter` to `creator` of at least `min_amount` token units.
    fn count_at_least(
        &self,
        creator: &str,
        supporter: &str,
        min_amount: i128,
    ) -> impl Future<Output = Result<u32, RepoError>> + Send;
}

#[derive(Debug, Clone)]
pub struct SqliteTipRepository {
    pool: SqlitePool,
}

impl SqliteTipRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl TipRepository for SqliteTipRepository {
    async fn page(&self, creator: &str, before: Option<&str>, limit: u32) -> Result<Vec<TipView>, RepoError> {
        let rows = match before {
            Some(before) => {
                sqlx::query(
                    "SELECT event_id, supporter, amount, coffees, message, closed_at, tx_hash \
                     FROM tips WHERE creator = ? AND event_id < ? \
                     ORDER BY event_id DESC LIMIT ?",
                )
                .bind(creator)
                .bind(before)
                .bind(i64::from(limit))
                .fetch_all(&self.pool)
                .await?
            }
            None => {
                sqlx::query(
                    "SELECT event_id, supporter, amount, coffees, message, closed_at, tx_hash \
                     FROM tips WHERE creator = ? \
                     ORDER BY event_id DESC LIMIT ?",
                )
                .bind(creator)
                .bind(i64::from(limit))
                .fetch_all(&self.pool)
                .await?
            }
        };
        rows.iter().map(tip_from_row).collect()
    }

    async fn totals(&self, creator: &str, supporter: Option<&str>) -> Result<Totals, RepoError> {
        let rows = match supporter {
            Some(supporter) => {
                sqlx::query("SELECT amount, coffees FROM tips WHERE creator = ? AND supporter = ?")
                    .bind(creator)
                    .bind(supporter)
                    .fetch_all(&self.pool)
                    .await?
            }
            None => {
                sqlx::query("SELECT amount, coffees FROM tips WHERE creator = ?")
                    .bind(creator)
                    .fetch_all(&self.pool)
                    .await?
            }
        };
        let mut pairs = Vec::with_capacity(rows.len());
        for row in &rows {
            pairs.push((row.try_get::<String, _>("amount")?, row.try_get::<i64, _>("coffees")?));
        }
        aggregate(pairs)
    }

    async fn count_at_least(&self, creator: &str, supporter: &str, min_amount: i128) -> Result<u32, RepoError> {
        // Amounts are i128 as text: compared here, not in SQL.
        let amounts: Vec<String> = sqlx::query_scalar("SELECT amount FROM tips WHERE creator = ? AND supporter = ?")
            .bind(creator)
            .bind(supporter)
            .fetch_all(&self.pool)
            .await?;
        let mut count = 0u32;
        for amount in amounts {
            let value: i128 = amount
                .parse()
                .map_err(|_| RepoError::Corrupt(format!("amount {amount:?} is not an i128")))?;
            if value >= min_amount {
                count = count
                    .checked_add(1)
                    .ok_or_else(|| RepoError::Corrupt("tip count overflows u32".into()))?;
            }
        }
        Ok(count)
    }
}

/// Stores a tip. Idempotent by event id only: returns `false` if it was already
/// stored. Any other constraint failure is an error, never a silent skip.
/// Takes a connection so the indexer can write a whole page in one transaction.
pub async fn insert(conn: &mut SqliteConnection, tip: &NewTip) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO tips \
         (event_id, creator, supporter, amount, coffees, message, ledger, closed_at, tx_hash) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(tip.event_id.as_str())
    .bind(tip.creator.as_str())
    .bind(tip.supporter.as_str())
    .bind(tip.amount.to_string())
    .bind(i64::from(tip.coffees))
    .bind(tip.message.as_str())
    .bind(i64::from(tip.ledger))
    .bind(tip.closed_at.as_str())
    .bind(tip.tx_hash.as_str())
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected() == 1)
}

fn tip_from_row(row: &SqliteRow) -> Result<TipView, RepoError> {
    let id: String = row.try_get("event_id")?;
    let coffees: i64 = row.try_get("coffees")?;
    let coffees = u32::try_from(coffees).map_err(|_| RepoError::Corrupt(format!("tip {id}: coffees {coffees} out of range")))?;
    Ok(TipView {
        from: row.try_get("supporter")?,
        amount: row.try_get("amount")?,
        coffees,
        message: row.try_get("message")?,
        at: row.try_get("closed_at")?,
        tx_hash: row.try_get("tx_hash")?,
        id,
    })
}

/// Sums `(amount, coffees)` pairs. Amounts are i128 stored as text, so the sum
/// happens here and not in SQL. Overflow is reported, never wrapped.
pub fn aggregate(pairs: impl IntoIterator<Item = (String, i64)>) -> Result<Totals, RepoError> {
    let mut totals = Totals::default();
    for (amount, coffees) in pairs {
        let amount: i128 = amount
            .parse()
            .map_err(|_| RepoError::Corrupt(format!("amount {amount:?} is not an i128")))?;
        let coffees = u32::try_from(coffees).map_err(|_| RepoError::Corrupt(format!("coffees {coffees} out of range")))?;
        totals.tips = totals
            .tips
            .checked_add(1)
            .ok_or_else(|| RepoError::Corrupt("tip count overflows u32".into()))?;
        totals.coffees = totals
            .coffees
            .checked_add(coffees)
            .ok_or_else(|| RepoError::Corrupt("coffee count overflows u32".into()))?;
        totals.total = totals
            .total
            .checked_add(amount)
            .ok_or_else(|| RepoError::Corrupt("total overflows i128".into()))?;
    }
    Ok(totals)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;

    const CREATOR: &str = "GCREATOR";
    const ALICE: &str = "GALICE";
    const BOB: &str = "GBOB";

    fn tip(n: u64, supporter: &str, amount: i128, coffees: u32) -> NewTip {
        NewTip {
            event_id: format!("{:019}-{:010}", n << 32, 0),
            creator: CREATOR.into(),
            supporter: supporter.into(),
            amount,
            coffees,
            message: format!("tip {n}"),
            ledger: n as u32,
            closed_at: "2026-12-07T12:00:00Z".into(),
            tx_hash: format!("hash{n}"),
        }
    }

    async fn seeded() -> SqliteTipRepository {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        // Amounts above i64::MAX prove the sum does not go through SQLite integers.
        let big = i128::from(i64::MAX) + 10;
        for t in [tip(1, ALICE, 10_000_000, 1), tip(2, BOB, big, 3), tip(3, ALICE, 25_000_000, 2)] {
            assert!(insert(&mut conn, &t).await.expect("insert"));
        }
        drop(conn);
        SqliteTipRepository::new(pool)
    }

    #[tokio::test]
    async fn insert_is_idempotent() {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        let t = tip(7, ALICE, 1, 1);
        assert!(insert(&mut conn, &t).await.expect("first insert"));
        assert!(!insert(&mut conn, &t).await.expect("second insert"));
    }

    #[tokio::test]
    async fn pages_newest_first() {
        let repo = seeded().await;
        let first = repo.page(CREATOR, None, 2).await.expect("page");
        assert_eq!(first.iter().map(|t| t.message.as_str()).collect::<Vec<_>>(), ["tip 3", "tip 2"]);
        let rest = repo.page(CREATOR, Some(first[1].id.as_str()), 2).await.expect("page");
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].message, "tip 1");
        assert_eq!(rest[0].amount, "10000000");
    }

    #[tokio::test]
    async fn totals_sum_i128_amounts() {
        let repo = seeded().await;
        let all = repo.totals(CREATOR, None).await.expect("totals");
        assert_eq!(all.tips, 3);
        assert_eq!(all.coffees, 6);
        assert_eq!(all.total, i128::from(i64::MAX) + 10 + 35_000_000);

        let alice = repo.totals(CREATOR, Some(ALICE)).await.expect("totals");
        assert_eq!(alice, Totals { tips: 2, coffees: 3, total: 35_000_000 });

        let nobody = repo.totals("GOTHER", None).await.expect("totals");
        assert_eq!(nobody, Totals::default());
    }

    #[tokio::test]
    async fn counts_tips_of_at_least_an_amount() {
        let repo = seeded().await;
        assert_eq!(repo.count_at_least(CREATOR, ALICE, 10_000_000).await.expect("count"), 2);
        assert_eq!(repo.count_at_least(CREATOR, ALICE, 10_000_001).await.expect("count"), 1);
        assert_eq!(repo.count_at_least(CREATOR, ALICE, 25_000_001).await.expect("count"), 0);
        // Above i64::MAX: compared as i128, not as SQLite integers or text.
        assert_eq!(repo.count_at_least(CREATOR, BOB, i128::from(i64::MAX)).await.expect("count"), 1);
        assert_eq!(repo.count_at_least("GOTHER", ALICE, 1).await.expect("count"), 0);
    }

    #[test]
    fn aggregate_rejects_corrupt_amounts() {
        assert!(aggregate([("abc".to_string(), 1)]).is_err());
        assert!(aggregate([("1".to_string(), -1)]).is_err());
        assert!(aggregate([(i128::MAX.to_string(), 1), ("1".to_string(), 1)]).is_err());
    }
}
