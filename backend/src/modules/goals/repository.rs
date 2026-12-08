//! Storage of goals, their contributions and the transactions prepared for
//! wallets (`migrations/0004_goals.sql`). Every state change is a conditional
//! update on the current status, so the database enforces the state machine
//! even if two requests race.

use std::future::Future;

use sqlx::sqlite::{SqlitePool, SqliteRow};
use sqlx::Row;

use super::model::{Contribution, Goal, GoalStatus, NewGoal, PendingTx, Step, StepTx, TxKind};
use crate::error::RepoError;

/// `SELECT` of the columns [`goal_from_row`] reads, as a literal so sqlx
/// accepts it (it refuses SQL built at run time).
macro_rules! select_pending {
    ($rest:literal) => {
        concat!(
            "SELECT id, goal_id, kind, signer, amount, evidence, unsigned_xdr, tx_hash, applied_at, created_at \
             FROM goal_transactions ",
            $rest
        )
    };
}

/// Same for the goal columns.
macro_rules! select_goals {
    ($rest:literal) => {
        concat!(
            "SELECT id, handle, creator, title, description, target, deadline, status, engagement_id, escrow_id, \
             evidence, deploy_tx, complete_tx, approve_tx, release_tx, dispute_tx, resolve_tx, last_error, step_failures, \
             created_at \
             FROM goals ",
            $rest
        )
    };
}

/// Why storing a state change did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Yes,
    /// The goal was no longer in the expected state.
    StaleState,
    /// The creator already has a live goal (unique index).
    LiveGoalExists,
    /// Another goal already uses this escrow (unique index).
    EscrowInUse,
}

pub trait GoalRepository: Send + Sync {
    fn insert_draft(
        &self,
        goal: &NewGoal,
        engagement_id: &str,
        now: i64,
    ) -> impl Future<Output = Result<i64, RepoError>> + Send;

    /// The creator's drafts created at or after `since`, newest first.
    fn recent_drafts(&self, handle: &str, since: i64) -> impl Future<Output = Result<Vec<Goal>, RepoError>> + Send;

    /// Deletes drafts created before `before` that have no transaction left:
    /// the worker forgets a deploy only once the RPC shows it failed or it
    /// can no longer land, and keeps one that landed. Returns how many goals
    /// it deleted.
    fn delete_stale_drafts(&self, before: i64) -> impl Future<Output = Result<u64, RepoError>> + Send;

    fn goal(&self, id: i64) -> impl Future<Output = Result<Option<Goal>, RepoError>> + Send;

    /// The creator's newest goal that is not a draft, whatever its state.
    fn latest_for_handle(&self, handle: &str) -> impl Future<Output = Result<Option<Goal>, RepoError>> + Send;

    /// The creator's live goal (active or completed), if any.
    fn live_for_handle(&self, handle: &str) -> impl Future<Output = Result<Option<Goal>, RepoError>> + Send;

    /// Confirmed contributions, newest first.
    fn contributions(&self, goal_id: i64) -> impl Future<Output = Result<Vec<Contribution>, RepoError>> + Send;

    fn insert_pending(&self, tx: &PendingTx) -> impl Future<Output = Result<(), RepoError>> + Send;

    fn pending(&self, id: &str) -> impl Future<Output = Result<Option<PendingTx>, RepoError>> + Send;

    /// Prepared transactions of a goal, oldest first.
    fn pending_for_goal(&self, goal_id: i64) -> impl Future<Output = Result<Vec<PendingTx>, RepoError>> + Send;

    /// Prepared transactions of `kind` by `signer` on a goal, created at or
    /// after `since` and not applied.
    fn count_open_pending(
        &self,
        goal_id: i64,
        kind: TxKind,
        signer: &str,
        since: i64,
    ) -> impl Future<Output = Result<usize, RepoError>> + Send;

    /// Transactions never applied that a wallet may have sent to the network
    /// on its own: fund and complete on goals that are not drafts, and the
    /// deploy of a draft.
    fn open_wallet_txs(&self) -> impl Future<Output = Result<Vec<PendingTx>, RepoError>> + Send;

    /// Forgets a prepared transaction that can no longer land.
    fn delete_pending(&self, id: &str) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Marks a prepared transaction applied without changing the goal.
    fn mark_applied(&self, id: &str, now: i64) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// A deploy landed but its escrow is not the goal's: marks the deploy
    /// applied (it is on-chain) and keeps the goal a draft with `error`.
    fn reject_deploy(
        &self,
        goal_id: i64,
        tx_id: &str,
        error: &str,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// The newest platform transaction of `step` that was stored but not
    /// recorded on the goal yet.
    fn open_step_tx(&self, goal_id: i64, step: Step) -> impl Future<Output = Result<Option<StepTx>, RepoError>> + Send;

    /// Stores a signed platform transaction right before it is sent.
    fn insert_step_tx(
        &self,
        goal_id: i64,
        step: Step,
        tx: &StepTx,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Forgets a stored platform transaction that failed or expired.
    fn delete_step_tx(&self, tx_hash: &str) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Draft -> active with its escrow, and marks the deploy transaction
    /// applied, in one database transaction.
    fn activate(
        &self,
        goal_id: i64,
        escrow_id: &str,
        tx: &PendingTx,
        now: i64,
    ) -> impl Future<Output = Result<Applied, RepoError>> + Send;

    /// Stores a confirmed contribution (idempotent by transaction hash) and
    /// marks the fund transaction applied.
    fn record_contribution(
        &self,
        tx: &PendingTx,
        amount: i128,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Active -> completed with the evidence, and marks the complete
    /// transaction applied.
    fn complete(&self, tx: &PendingTx, now: i64) -> impl Future<Output = Result<Applied, RepoError>> + Send;

    /// Records a confirmed platform step, marks its stored transaction
    /// confirmed and clears the last error and the backoff.
    fn record_step(
        &self,
        goal_id: i64,
        step: Step,
        tx_hash: &str,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Moves the goal from `from` to `to` if it is still in `from`, clearing
    /// the last error and the backoff.
    fn transition(
        &self,
        goal_id: i64,
        from: GoalStatus,
        to: GoalStatus,
        now: i64,
    ) -> impl Future<Output = Result<Applied, RepoError>> + Send;

    /// A platform step failed: stores `error`, counts the failure and keeps
    /// the worker away from the goal until `retry_at`.
    fn set_error(
        &self,
        goal_id: i64,
        error: &str,
        retry_at: i64,
        now: i64,
    ) -> impl Future<Output = Result<(), RepoError>> + Send;

    /// Active goals whose deadline is at or before `now`.
    fn due(&self, now: i64) -> impl Future<Output = Result<Vec<Goal>, RepoError>> + Send;

    /// Goals waiting for platform steps (completed or refunding) whose
    /// backoff is over at `now`.
    fn in_progress(&self, now: i64) -> impl Future<Output = Result<Vec<Goal>, RepoError>> + Send;
}

#[derive(Debug, Clone)]
pub struct SqliteGoalRepository {
    pool: SqlitePool,
}

impl SqliteGoalRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

impl GoalRepository for SqliteGoalRepository {
    async fn insert_draft(&self, goal: &NewGoal, engagement_id: &str, now: i64) -> Result<i64, RepoError> {
        let result = sqlx::query(
            "INSERT INTO goals \
             (handle, creator, title, description, target, deadline, status, engagement_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, 'draft', ?, ?, ?)",
        )
        .bind(&goal.handle)
        .bind(&goal.creator)
        .bind(&goal.title)
        .bind(&goal.description)
        .bind(goal.target.to_string())
        .bind(goal.deadline)
        .bind(engagement_id)
        .bind(now)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_rowid())
    }

    async fn recent_drafts(&self, handle: &str, since: i64) -> Result<Vec<Goal>, RepoError> {
        let rows = sqlx::query(select_goals!(
            "WHERE handle = ? AND status = 'draft' AND created_at >= ? ORDER BY id DESC"
        ))
        .bind(handle)
        .bind(since)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(goal_from_row).collect()
    }

    async fn delete_stale_drafts(&self, before: i64) -> Result<u64, RepoError> {
        // A draft with a deploy still open (it may land) or applied (even one
        // rejected for a wrong escrow: the escrow exists on-chain) stays.
        let deleted = sqlx::query(
            "DELETE FROM goals WHERE status = 'draft' AND created_at < ? \
             AND NOT EXISTS (SELECT 1 FROM goal_transactions t WHERE t.goal_id = goals.id)",
        )
        .bind(before)
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected())
    }

    async fn goal(&self, id: i64) -> Result<Option<Goal>, RepoError> {
        let row = sqlx::query(select_goals!("WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(goal_from_row).transpose()
    }

    async fn latest_for_handle(&self, handle: &str) -> Result<Option<Goal>, RepoError> {
        let row = sqlx::query(select_goals!("WHERE handle = ? AND status <> 'draft' ORDER BY id DESC LIMIT 1"))
            .bind(handle)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(goal_from_row).transpose()
    }

    async fn live_for_handle(&self, handle: &str) -> Result<Option<Goal>, RepoError> {
        let row = sqlx::query(select_goals!("WHERE handle = ? AND status IN ('active', 'completed') LIMIT 1"))
        .bind(handle)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(goal_from_row).transpose()
    }

    async fn contributions(&self, goal_id: i64) -> Result<Vec<Contribution>, RepoError> {
        let rows = sqlx::query(
            "SELECT tx_hash, contributor, amount, created_at FROM goal_contributions \
             WHERE goal_id = ? ORDER BY created_at DESC, tx_hash",
        )
        .bind(goal_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(Contribution {
                    tx_hash: row.try_get("tx_hash")?,
                    contributor: row.try_get("contributor")?,
                    amount: amount(row.try_get("amount")?)?,
                    created_at: row.try_get("created_at")?,
                })
            })
            .collect()
    }

    async fn insert_pending(&self, tx: &PendingTx) -> Result<(), RepoError> {
        sqlx::query(
            "INSERT INTO goal_transactions \
             (id, goal_id, kind, signer, amount, evidence, unsigned_xdr, tx_hash, applied_at, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&tx.id)
        .bind(tx.goal_id)
        .bind(tx.kind.as_str())
        .bind(&tx.signer)
        .bind(tx.amount.map(|a| a.to_string()))
        .bind(tx.evidence.as_deref())
        .bind(&tx.unsigned_xdr)
        .bind(&tx.tx_hash)
        .bind(tx.applied_at)
        .bind(tx.created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn pending(&self, id: &str) -> Result<Option<PendingTx>, RepoError> {
        let row = sqlx::query(select_pending!("WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(pending_from_row).transpose()
    }

    async fn pending_for_goal(&self, goal_id: i64) -> Result<Vec<PendingTx>, RepoError> {
        let rows = sqlx::query(select_pending!("WHERE goal_id = ? ORDER BY created_at, id"))
            .bind(goal_id)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(pending_from_row).collect()
    }

    async fn count_open_pending(&self, goal_id: i64, kind: TxKind, signer: &str, since: i64) -> Result<usize, RepoError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM goal_transactions \
             WHERE goal_id = ? AND kind = ? AND signer = ? AND created_at >= ? AND applied_at IS NULL",
        )
        .bind(goal_id)
        .bind(kind.as_str())
        .bind(signer)
        .bind(since)
        .fetch_one(&self.pool)
        .await?;
        usize::try_from(count).map_err(|_| RepoError::Corrupt(format!("count {count}")))
    }

    async fn open_wallet_txs(&self) -> Result<Vec<PendingTx>, RepoError> {
        let rows = sqlx::query(select_pending!(
            "WHERE applied_at IS NULL AND ( \
                (kind IN ('fund', 'complete') AND goal_id IN (SELECT id FROM goals WHERE status <> 'draft')) \
                OR (kind = 'deploy' AND goal_id IN (SELECT id FROM goals WHERE status = 'draft'))) \
             ORDER BY created_at, id"
        ))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(pending_from_row).collect()
    }

    async fn delete_pending(&self, id: &str) -> Result<(), RepoError> {
        sqlx::query("DELETE FROM goal_transactions WHERE id = ? AND applied_at IS NULL")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn mark_applied(&self, id: &str, now: i64) -> Result<(), RepoError> {
        let mut conn = self.pool.acquire().await?;
        mark_applied(&mut conn, id, now).await
    }

    async fn reject_deploy(&self, goal_id: i64, tx_id: &str, error: &str, now: i64) -> Result<(), RepoError> {
        let mut db = self.pool.begin().await?;
        sqlx::query("UPDATE goals SET last_error = ?, updated_at = ? WHERE id = ? AND status = 'draft'")
            .bind(error)
            .bind(now)
            .bind(goal_id)
            .execute(&mut *db)
            .await?;
        mark_applied(&mut db, tx_id, now).await?;
        db.commit().await?;
        Ok(())
    }

    async fn open_step_tx(&self, goal_id: i64, step: Step) -> Result<Option<StepTx>, RepoError> {
        let row = sqlx::query(
            "SELECT tx_hash, signed_xdr FROM goal_platform_txs \
             WHERE goal_id = ? AND step = ? AND confirmed_at IS NULL ORDER BY created_at DESC, rowid DESC LIMIT 1",
        )
        .bind(goal_id)
        .bind(step.as_str())
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(StepTx {
                tx_hash: row.try_get("tx_hash")?,
                signed_xdr: row.try_get("signed_xdr")?,
            })
        })
        .transpose()
    }

    async fn insert_step_tx(&self, goal_id: i64, step: Step, tx: &StepTx, now: i64) -> Result<(), RepoError> {
        sqlx::query(
            "INSERT INTO goal_platform_txs (tx_hash, goal_id, step, signed_xdr, created_at) VALUES (?, ?, ?, ?, ?) \
             ON CONFLICT (tx_hash) DO NOTHING",
        )
        .bind(&tx.tx_hash)
        .bind(goal_id)
        .bind(step.as_str())
        .bind(&tx.signed_xdr)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delete_step_tx(&self, tx_hash: &str) -> Result<(), RepoError> {
        sqlx::query("DELETE FROM goal_platform_txs WHERE tx_hash = ? AND confirmed_at IS NULL")
            .bind(tx_hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn activate(&self, goal_id: i64, escrow_id: &str, tx: &PendingTx, now: i64) -> Result<Applied, RepoError> {
        let mut db = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE goals SET status = 'active', escrow_id = ?, deploy_tx = ?, updated_at = ? \
             WHERE id = ? AND status = 'draft'",
        )
        .bind(escrow_id)
        .bind(&tx.tx_hash)
        .bind(now)
        .bind(goal_id)
        .execute(&mut *db)
        .await;
        let updated = match updated {
            Ok(result) => result,
            // Two unique indexes can refuse it; SQLite names the column.
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Ok(if e.message().contains("goals.escrow_id") {
                    Applied::EscrowInUse
                } else {
                    Applied::LiveGoalExists
                })
            }
            Err(e) => return Err(e.into()),
        };
        if updated.rows_affected() != 1 {
            return Ok(Applied::StaleState);
        }
        mark_applied(&mut db, &tx.id, now).await?;
        db.commit().await?;
        Ok(Applied::Yes)
    }

    async fn record_contribution(&self, tx: &PendingTx, amount: i128, now: i64) -> Result<(), RepoError> {
        let mut db = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO goal_contributions (tx_hash, goal_id, contributor, amount, created_at) \
             VALUES (?, ?, ?, ?, ?) ON CONFLICT (tx_hash) DO NOTHING",
        )
        .bind(&tx.tx_hash)
        .bind(tx.goal_id)
        .bind(&tx.signer)
        .bind(amount.to_string())
        .bind(now)
        .execute(&mut *db)
        .await?;
        mark_applied(&mut db, &tx.id, now).await?;
        db.commit().await?;
        Ok(())
    }

    async fn complete(&self, tx: &PendingTx, now: i64) -> Result<Applied, RepoError> {
        let mut db = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE goals SET status = 'completed', evidence = ?, complete_tx = ?, updated_at = ? \
             WHERE id = ? AND status = 'active'",
        )
        .bind(tx.evidence.as_deref())
        .bind(&tx.tx_hash)
        .bind(now)
        .bind(tx.goal_id)
        .execute(&mut *db)
        .await?;
        if updated.rows_affected() != 1 {
            return Ok(Applied::StaleState);
        }
        mark_applied(&mut db, &tx.id, now).await?;
        db.commit().await?;
        Ok(Applied::Yes)
    }

    async fn record_step(&self, goal_id: i64, step: Step, tx_hash: &str, now: i64) -> Result<(), RepoError> {
        let sql = match step {
            Step::Approve => "UPDATE goals SET approve_tx = ?, last_error = NULL, step_failures = 0, retry_at = NULL, updated_at = ? WHERE id = ?",
            Step::Release => "UPDATE goals SET release_tx = ?, last_error = NULL, step_failures = 0, retry_at = NULL, updated_at = ? WHERE id = ?",
            Step::Dispute => "UPDATE goals SET dispute_tx = ?, last_error = NULL, step_failures = 0, retry_at = NULL, updated_at = ? WHERE id = ?",
            Step::Resolve => "UPDATE goals SET resolve_tx = ?, last_error = NULL, step_failures = 0, retry_at = NULL, updated_at = ? WHERE id = ?",
        };
        let mut db = self.pool.begin().await?;
        sqlx::query(sql)
            .bind(tx_hash)
            .bind(now)
            .bind(goal_id)
            .execute(&mut *db)
            .await?;
        sqlx::query("UPDATE goal_platform_txs SET confirmed_at = ? WHERE tx_hash = ? AND confirmed_at IS NULL")
            .bind(now)
            .bind(tx_hash)
            .execute(&mut *db)
            .await?;
        db.commit().await?;
        Ok(())
    }

    async fn transition(&self, goal_id: i64, from: GoalStatus, to: GoalStatus, now: i64) -> Result<Applied, RepoError> {
        if !from.can_become(to) {
            return Err(RepoError::Corrupt(format!(
                "goal {goal_id}: {} -> {} is not a valid transition",
                from.as_str(),
                to.as_str()
            )));
        }
        let result = sqlx::query("UPDATE goals SET status = ?, last_error = NULL, step_failures = 0, retry_at = NULL, updated_at = ? \
             WHERE id = ? AND status = ?")
            .bind(to.as_str())
            .bind(now)
            .bind(goal_id)
            .bind(from.as_str())
            .execute(&self.pool)
            .await?;
        Ok(if result.rows_affected() == 1 {
            Applied::Yes
        } else {
            Applied::StaleState
        })
    }

    async fn set_error(&self, goal_id: i64, error: &str, retry_at: i64, now: i64) -> Result<(), RepoError> {
        sqlx::query(
            "UPDATE goals SET last_error = ?, step_failures = step_failures + 1, retry_at = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(error)
        .bind(retry_at)
        .bind(now)
        .bind(goal_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn due(&self, now: i64) -> Result<Vec<Goal>, RepoError> {
        let rows = sqlx::query(select_goals!("WHERE status = 'active' AND deadline <= ? ORDER BY id"))
            .bind(now)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(goal_from_row).collect()
    }

    async fn in_progress(&self, now: i64) -> Result<Vec<Goal>, RepoError> {
        let rows = sqlx::query(select_goals!(
            "WHERE status IN ('completed', 'refunding') AND (retry_at IS NULL OR retry_at <= ?) ORDER BY id"
        ))
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(goal_from_row).collect()
    }
}

async fn mark_applied(db: &mut sqlx::SqliteConnection, tx_id: &str, now: i64) -> Result<(), RepoError> {
    sqlx::query("UPDATE goal_transactions SET applied_at = ? WHERE id = ? AND applied_at IS NULL")
        .bind(now)
        .bind(tx_id)
        .execute(&mut *db)
        .await?;
    Ok(())
}

fn amount(text: String) -> Result<i128, RepoError> {
    text.parse()
        .map_err(|_| RepoError::Corrupt(format!("amount {text:?} is not an i128")))
}

fn pending_from_row(row: &SqliteRow) -> Result<PendingTx, RepoError> {
    let kind: String = row.try_get("kind")?;
    let amount_text: Option<String> = row.try_get("amount")?;
    Ok(PendingTx {
        id: row.try_get("id")?,
        goal_id: row.try_get("goal_id")?,
        kind: TxKind::parse(&kind).ok_or_else(|| RepoError::Corrupt(format!("transaction kind {kind:?}")))?,
        signer: row.try_get("signer")?,
        amount: amount_text.map(amount).transpose()?,
        evidence: row.try_get("evidence")?,
        unsigned_xdr: row.try_get("unsigned_xdr")?,
        tx_hash: row.try_get("tx_hash")?,
        applied_at: row.try_get("applied_at")?,
        created_at: row.try_get("created_at")?,
    })
}

fn goal_from_row(row: &SqliteRow) -> Result<Goal, RepoError> {
    let status: String = row.try_get("status")?;
    Ok(Goal {
        id: row.try_get("id")?,
        handle: row.try_get("handle")?,
        creator: row.try_get("creator")?,
        title: row.try_get("title")?,
        description: row.try_get("description")?,
        target: amount(row.try_get("target")?)?,
        deadline: row.try_get("deadline")?,
        status: GoalStatus::parse(&status).ok_or_else(|| RepoError::Corrupt(format!("goal status {status:?}")))?,
        engagement_id: row.try_get("engagement_id")?,
        escrow_id: row.try_get("escrow_id")?,
        evidence: row.try_get("evidence")?,
        deploy_tx: row.try_get("deploy_tx")?,
        complete_tx: row.try_get("complete_tx")?,
        approve_tx: row.try_get("approve_tx")?,
        release_tx: row.try_get("release_tx")?,
        dispute_tx: row.try_get("dispute_tx")?,
        resolve_tx: row.try_get("resolve_tx")?,
        last_error: row.try_get("last_error")?,
        step_failures: row.try_get("step_failures")?,
        created_at: row.try_get("created_at")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;
    use crate::modules::creators::repository::insert as insert_creator;

    const NOW: i64 = 1_765_000_000;

    async fn repo_with_creator() -> SqliteGoalRepository {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        let creator = NewCreator {
            owner: "GANA".into(),
            handle: "ana".into(),
            price: 10_000_000,
            event_id: "0026139316408467456-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        insert_creator(&mut conn, &creator).await.expect("creator");
        drop(conn);
        SqliteGoalRepository::new(pool)
    }

    fn new_goal() -> NewGoal {
        NewGoal {
            handle: "ana".into(),
            creator: "GANA".into(),
            title: "Cámara".into(),
            description: "Review en video".into(),
            target: 500_000_000,
            deadline: NOW + 3600,
        }
    }

    fn pending(id: &str, goal_id: i64, kind: TxKind, signer: &str, amount: Option<i128>) -> PendingTx {
        PendingTx {
            id: id.into(),
            goal_id,
            kind,
            signer: signer.into(),
            amount,
            evidence: (kind == TxKind::Complete).then(|| "https://youtu.be/x".to_string()),
            unsigned_xdr: "AAAA".into(),
            tx_hash: format!("hash-{id}"),
            applied_at: None,
            created_at: NOW,
        }
    }

    #[tokio::test]
    async fn draft_becomes_active_once() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        assert_eq!(repo.latest_for_handle("ana").await.expect("query"), None, "drafts are not shown");

        let deploy = pending("d1", id, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&deploy).await.expect("pending");
        assert_eq!(repo.pending("d1").await.expect("query"), Some(deploy.clone()));

        assert_eq!(repo.activate(id, "CESCROW", &deploy, NOW + 1).await.expect("activate"), Applied::Yes);
        assert_eq!(repo.activate(id, "CESCROW", &deploy, NOW + 2).await.expect("again"), Applied::StaleState);

        let goal = repo.latest_for_handle("ana").await.expect("query").expect("goal");
        assert_eq!(goal.status, GoalStatus::Active);
        assert_eq!(goal.escrow_id.as_deref(), Some("CESCROW"));
        assert_eq!(goal.deploy_tx.as_deref(), Some("hash-d1"));
        assert_eq!(goal.target, 500_000_000);
        assert_eq!(repo.live_for_handle("ana").await.expect("live").map(|g| g.id), Some(id));
        assert_eq!(repo.pending("d1").await.expect("query").and_then(|t| t.applied_at), Some(NOW + 1));
    }

    #[tokio::test]
    async fn only_one_live_goal_per_creator() {
        let repo = repo_with_creator().await;
        let first = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let second = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("second draft");
        let d1 = pending("d1", first, TxKind::Deploy, "GANA", None);
        let d2 = pending("d2", second, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&d1).await.expect("pending");
        repo.insert_pending(&d2).await.expect("pending");

        assert_eq!(repo.activate(first, "CONE", &d1, NOW).await.expect("first"), Applied::Yes);
        assert_eq!(repo.activate(second, "CTWO", &d2, NOW).await.expect("second"), Applied::LiveGoalExists);
        // The failed activation left nothing behind.
        assert_eq!(repo.goal(second).await.expect("query").map(|g| g.status), Some(GoalStatus::Draft));
        assert_eq!(repo.pending("d2").await.expect("query").and_then(|t| t.applied_at), None);

        // Once the first goal is over, a new one can go live.
        repo.transition(first, GoalStatus::Active, GoalStatus::Expired, NOW).await.expect("expire");
        assert_eq!(repo.activate(second, "CTWO", &d2, NOW).await.expect("second"), Applied::Yes);
    }

    #[tokio::test]
    async fn contributions_are_idempotent_by_hash() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let fund = pending("f1", id, TxKind::Fund, "GBOB", Some(30_000_000));
        repo.insert_pending(&fund).await.expect("pending");
        repo.record_contribution(&fund, 30_000_000, NOW + 5).await.expect("record");
        repo.record_contribution(&fund, 30_000_000, NOW + 6).await.expect("replay");
        let fund2 = pending("f2", id, TxKind::Fund, "GCAROL", Some(10_000_000));
        repo.insert_pending(&fund2).await.expect("pending");
        repo.record_contribution(&fund2, 10_000_000, NOW + 7).await.expect("record");

        let list = repo.contributions(id).await.expect("list");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].contributor, "GCAROL", "newest first");
        assert_eq!(list[1].amount, 30_000_000);
        assert_eq!(list[1].created_at, NOW + 5);
    }

    #[tokio::test]
    async fn completion_steps_and_errors() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let deploy = pending("d1", id, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&deploy).await.expect("pending");
        repo.activate(id, "CESCROW", &deploy, NOW).await.expect("activate");

        let complete = pending("c1", id, TxKind::Complete, "GANA", None);
        repo.insert_pending(&complete).await.expect("pending");
        assert_eq!(repo.complete(&complete, NOW + 10).await.expect("complete"), Applied::Yes);
        assert_eq!(repo.complete(&complete, NOW + 11).await.expect("again"), Applied::StaleState);
        assert_eq!(repo.in_progress(NOW + 10).await.expect("query").len(), 1);

        repo.set_error(id, "boom", NOW + 40, NOW + 12).await.expect("error");
        repo.set_error(id, "boom", NOW + 40, NOW + 12).await.expect("error");
        let goal = repo.goal(id).await.expect("query").expect("goal");
        assert_eq!(goal.last_error.as_deref(), Some("boom"));
        assert_eq!(goal.step_failures, 2);
        // Backing off: the worker does not see it until `retry_at`.
        assert!(repo.in_progress(NOW + 39).await.expect("query").is_empty());
        assert_eq!(repo.in_progress(NOW + 40).await.expect("query").len(), 1);
        repo.record_step(id, Step::Approve, "approve-hash", NOW + 13).await.expect("step");
        let goal = repo.goal(id).await.expect("query").expect("goal");
        assert_eq!(goal.approve_tx.as_deref(), Some("approve-hash"));
        assert_eq!(goal.last_error, None);
        assert_eq!(goal.step_failures, 0, "a recorded step clears the backoff");
        assert_eq!(repo.in_progress(NOW + 13).await.expect("query").len(), 1);
        assert_eq!(goal.evidence.as_deref(), Some("https://youtu.be/x"));
        assert_eq!(goal.complete_tx.as_deref(), Some("hash-c1"));

        let invalid = repo.transition(id, GoalStatus::Completed, GoalStatus::Refunded, NOW).await;
        assert!(invalid.is_err(), "invalid transitions are refused: {invalid:?}");
        assert_eq!(
            repo.transition(id, GoalStatus::Completed, GoalStatus::Released, NOW).await.expect("release"),
            Applied::Yes
        );
        assert!(repo.in_progress(NOW).await.expect("query").is_empty());
    }

    #[tokio::test]
    async fn a_shared_escrow_is_not_reported_as_a_live_goal() {
        let repo = repo_with_creator().await;
        let first = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let d1 = pending("d1", first, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&d1).await.expect("pending");
        repo.activate(first, "CSAME", &d1, NOW).await.expect("first");
        repo.transition(first, GoalStatus::Active, GoalStatus::Expired, NOW).await.expect("expire");

        let second = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let d2 = pending("d2", second, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&d2).await.expect("pending");
        assert_eq!(repo.activate(second, "CSAME", &d2, NOW).await.expect("second"), Applied::EscrowInUse);
    }

    #[tokio::test]
    async fn refunding_goals_do_not_block_the_next_one_and_expired_ones_can_refund() {
        let repo = repo_with_creator().await;
        let first = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let d1 = pending("d1", first, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&d1).await.expect("pending");
        repo.activate(first, "CONE", &d1, NOW).await.expect("first");
        repo.transition(first, GoalStatus::Active, GoalStatus::Expired, NOW).await.expect("expire");

        let second = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let d2 = pending("d2", second, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&d2).await.expect("pending");
        assert_eq!(repo.activate(second, "CTWO", &d2, NOW).await.expect("second"), Applied::Yes);
        // A late contribution sends the expired goal to refunding, next to the live one.
        assert_eq!(
            repo.transition(first, GoalStatus::Expired, GoalStatus::Refunding, NOW).await.expect("refund"),
            Applied::Yes
        );
        assert_eq!(repo.live_for_handle("ana").await.expect("live").map(|g| g.id), Some(second));
    }

    #[tokio::test]
    async fn stale_drafts_are_deleted_only_once_their_deploy_is_gone() {
        let repo = repo_with_creator().await;
        // Its deploy was forgotten (failed or could no longer land).
        let forgotten = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("forgotten");
        // Its deploy is still open: the RPC may still show it landed.
        let open = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("open");
        repo.insert_pending(&pending("d-open", open, TxKind::Deploy, "GANA", None)).await.expect("pending");
        let landed = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("landed");
        repo.insert_pending(&pending("d-landed", landed, TxKind::Deploy, "GANA", None)).await.expect("pending");
        repo.reject_deploy(landed, "d-landed", "wrong escrow", NOW + 1).await.expect("reject");
        let fresh = repo.insert_draft(&new_goal(), "eng", NOW + 3600).await.expect("fresh");

        assert_eq!(repo.recent_drafts("ana", NOW + 3000).await.expect("recent").len(), 1);
        assert_eq!(repo.delete_stale_drafts(NOW + 3600).await.expect("cleanup"), 1);
        assert_eq!(repo.goal(forgotten).await.expect("query"), None);
        assert!(repo.goal(open).await.expect("query").is_some(), "open deploy: kept");
        assert!(repo.pending("d-open").await.expect("query").is_some());
        let kept = repo.goal(landed).await.expect("query").expect("landed draft kept");
        assert_eq!(kept.last_error.as_deref(), Some("wrong escrow"));
        assert!(repo.goal(fresh).await.expect("query").is_some());
    }

    #[tokio::test]
    async fn platform_txs_are_stored_until_recorded() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let tx = StepTx {
            tx_hash: "h1".into(),
            signed_xdr: "AAAA".into(),
        };
        repo.insert_step_tx(id, Step::Approve, &tx, NOW).await.expect("store");
        assert_eq!(repo.open_step_tx(id, Step::Approve).await.expect("open"), Some(tx.clone()));
        assert_eq!(repo.open_step_tx(id, Step::Release).await.expect("open"), None);
        repo.record_step(id, Step::Approve, "h1", NOW + 1).await.expect("record");
        assert_eq!(repo.open_step_tx(id, Step::Approve).await.expect("open"), None);

        let tx2 = StepTx {
            tx_hash: "h2".into(),
            signed_xdr: "BBBB".into(),
        };
        repo.insert_step_tx(id, Step::Release, &tx2, NOW).await.expect("store");
        repo.delete_step_tx("h2").await.expect("delete");
        assert_eq!(repo.open_step_tx(id, Step::Release).await.expect("open"), None);
    }

    #[tokio::test]
    async fn open_wallet_txs_are_draft_deploys_and_live_goal_funds() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        let fund = pending("f1", id, TxKind::Fund, "GBOB", Some(10_000_000));
        repo.insert_pending(&fund).await.expect("pending");
        assert!(repo.open_wallet_txs().await.expect("open").is_empty(), "funds of drafts are skipped");
        let deploy = pending("d1", id, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&deploy).await.expect("pending");
        assert_eq!(repo.open_wallet_txs().await.expect("open"), vec![deploy.clone()], "the draft's deploy");
        repo.activate(id, "CESCROW", &deploy, NOW).await.expect("activate");
        assert_eq!(repo.open_wallet_txs().await.expect("open"), vec![fund.clone()]);
        assert_eq!(repo.count_open_pending(id, TxKind::Fund, "GBOB", NOW).await.expect("count"), 1);
        assert_eq!(repo.count_open_pending(id, TxKind::Fund, "GBOB", NOW + 1).await.expect("count"), 0);
        repo.mark_applied("f1", NOW + 2).await.expect("applied");
        assert!(repo.open_wallet_txs().await.expect("open").is_empty());
        let fund2 = pending("f2", id, TxKind::Fund, "GBOB", Some(10_000_000));
        repo.insert_pending(&fund2).await.expect("pending");
        repo.delete_pending("f2").await.expect("delete");
        assert_eq!(repo.pending("f2").await.expect("query"), None);
        assert_eq!(repo.pending_for_goal(id).await.expect("list").len(), 2);
    }

    #[tokio::test]
    async fn due_goals_are_active_and_past_deadline() {
        let repo = repo_with_creator().await;
        let id = repo.insert_draft(&new_goal(), "eng", NOW).await.expect("draft");
        assert!(repo.due(NOW + 7200).await.expect("query").is_empty(), "drafts never expire");
        let deploy = pending("d1", id, TxKind::Deploy, "GANA", None);
        repo.insert_pending(&deploy).await.expect("pending");
        repo.activate(id, "CESCROW", &deploy, NOW).await.expect("activate");

        assert!(repo.due(NOW + 3599).await.expect("query").is_empty());
        assert_eq!(repo.due(NOW + 3600).await.expect("query").len(), 1);
    }
}
