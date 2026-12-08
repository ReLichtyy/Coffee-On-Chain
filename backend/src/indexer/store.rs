//! Indexer persistence: the contract the database belongs to
//! (`indexed_contract` table), the resume cursor (`indexer_state` table) and
//! the atomic write of one page of events.

use sqlx::sqlite::{SqliteConnection, SqlitePool};
use sqlx::Row;
use thiserror::Error;

use super::decode::ContractEvent;
use crate::modules::{creators, tips};

/// What one page added. Events that were already stored count as duplicates.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub tips: u32,
    pub creators: u32,
    pub duplicates: u32,
}

#[derive(Debug, Error)]
pub enum ContractCheckError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(
        "this database holds the events of contract {stored}, but CONTRACT_ID is {configured}: \
         delete the database or use another DATABASE_URL"
    )]
    Mismatch { stored: String, configured: String },
}

/// Ties the database to `contract_id` on first use and refuses a database
/// that already belongs to another contract, so the read model and the cursor
/// never mix events of two contracts.
///
/// A database created before `indexed_contract` existed (migration 0002) has
/// no recorded contract: it is adopted for `contract_id` with a warning,
/// because its events may already be outside the RPC retention window and
/// could not be indexed again.
pub async fn bind_contract(pool: &SqlitePool, contract_id: &str) -> Result<(), ContractCheckError> {
    let mut tx = pool.begin().await?;
    let stored: Option<String> = sqlx::query("SELECT contract_id FROM indexed_contract WHERE id = 1")
        .fetch_optional(&mut *tx)
        .await?
        .map(|row| row.try_get("contract_id"))
        .transpose()?;
    match stored {
        Some(stored) if stored == contract_id => return Ok(()),
        Some(stored) => {
            return Err(ContractCheckError::Mismatch {
                stored,
                configured: contract_id.to_string(),
            })
        }
        None => {}
    }

    let has_data: bool = sqlx::query(
        "SELECT EXISTS (SELECT 1 FROM creators) OR EXISTS (SELECT 1 FROM tips) \
         OR EXISTS (SELECT 1 FROM indexer_state) AS has_data",
    )
    .fetch_one(&mut *tx)
    .await?
    .try_get("has_data")?;
    if has_data {
        tracing::warn!(
            contract = contract_id,
            "database has indexed data but no recorded contract (created before migration 0002): assuming it is CONTRACT_ID"
        );
    }
    sqlx::query("INSERT INTO indexed_contract (id, contract_id) VALUES (1, ?)")
        .bind(contract_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn load_cursor(pool: &SqlitePool) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query("SELECT cursor FROM indexer_state WHERE id = 1")
        .fetch_optional(pool)
        .await?;
    row.map(|r| r.try_get::<String, _>("cursor")).transpose()
}

/// Forgets the cursor so the next sync starts again from the first ledger
/// still available. Safe because inserts are idempotent.
pub async fn clear_cursor(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM indexer_state").execute(pool).await?;
    Ok(())
}

async fn save_cursor(conn: &mut SqliteConnection, cursor: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO indexer_state (id, cursor, updated_at) \
         VALUES (1, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
         ON CONFLICT (id) DO UPDATE SET cursor = excluded.cursor, updated_at = excluded.updated_at",
    )
    .bind(cursor)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Stores a page of events and advances the cursor in one transaction, so the
/// cursor never gets ahead of the stored data.
pub async fn apply_page(
    pool: &SqlitePool,
    events: &[ContractEvent],
    cursor: Option<&str>,
) -> Result<Applied, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut applied = Applied::default();
    for event in events {
        let inserted = match event {
            ContractEvent::Tip(tip) => {
                let inserted = tips::repository::insert(&mut tx, tip).await?;
                if inserted {
                    applied.tips += 1;
                }
                inserted
            }
            ContractEvent::Register(creator) => {
                let inserted = creators::repository::insert(&mut tx, creator).await?;
                if inserted {
                    applied.creators += 1;
                }
                inserted
            }
            ContractEvent::Ignored { .. } => true,
        };
        if !inserted {
            applied.duplicates += 1;
        }
    }
    if let Some(cursor) = cursor {
        save_cursor(&mut tx, cursor).await?;
    }
    tx.commit().await?;
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;
    use crate::modules::tips::model::NewTip;

    #[tokio::test]
    async fn applies_page_idempotently_and_saves_cursor() {
        let pool = connect_in_memory().await;
        assert_eq!(load_cursor(&pool).await.expect("load"), None);

        let tip = ContractEvent::Tip(NewTip {
            event_id: "0026139316408467456-0000000001".into(),
            creator: "GCREATOR".into(),
            supporter: "GFROM".into(),
            amount: 1,
            coffees: 1,
            message: String::new(),
            ledger: 1,
            closed_at: "2026-12-07T12:00:00Z".into(),
            tx_hash: "hash".into(),
        });
        let events = vec![tip, ContractEvent::Ignored { name: "other".into() }];

        let first = apply_page(&pool, &events, Some("0026139316408467456-0000000002")).await.expect("apply");
        assert_eq!(first, Applied { tips: 1, creators: 0, duplicates: 0 });
        let again = apply_page(&pool, &events, Some("0026139316408467456-0000000003")).await.expect("apply");
        assert_eq!(again, Applied { tips: 0, creators: 0, duplicates: 1 });
        assert_eq!(
            load_cursor(&pool).await.expect("load").as_deref(),
            Some("0026139316408467456-0000000003")
        );

        clear_cursor(&pool).await.expect("clear");
        assert_eq!(load_cursor(&pool).await.expect("load"), None);
    }

    fn register(owner: &str, handle: &str, event_id: &str) -> ContractEvent {
        ContractEvent::Register(NewCreator {
            owner: owner.into(),
            handle: handle.into(),
            price: 1,
            event_id: event_id.into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        })
    }

    #[tokio::test]
    async fn conflicting_register_fails_the_page_and_keeps_the_cursor() {
        let pool = connect_in_memory().await;
        let first = [register("GANA", "ana", "0026139316408467456-0000000001")];
        apply_page(&pool, &first, Some("0026139316408467456-0000000001")).await.expect("apply");

        // Same handle from another event: must fail, not count as a duplicate.
        let clash = [register("GBOB", "ana", "0026139316408467456-0000000002")];
        let result = apply_page(&pool, &clash, Some("0026139316408467456-0000000002")).await;
        assert!(result.is_err(), "handle clash was swallowed: {result:?}");
        assert_eq!(
            load_cursor(&pool).await.expect("load").as_deref(),
            Some("0026139316408467456-0000000001"),
            "cursor moved past a page that was not stored"
        );
    }

    #[tokio::test]
    async fn binds_the_database_to_one_contract() {
        const A: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";
        const B: &str = "CBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
        let pool = connect_in_memory().await;
        bind_contract(&pool, A).await.expect("first bind");
        bind_contract(&pool, A).await.expect("same contract again");

        let err = bind_contract(&pool, B).await.expect_err("other contract must be refused");
        assert!(matches!(&err, ContractCheckError::Mismatch { stored, configured } if stored == A && configured == B));
        let message = err.to_string();
        assert!(message.contains("delete the database or use another DATABASE_URL"), "{message}");
    }

    #[tokio::test]
    async fn adopts_a_database_created_before_the_contract_was_recorded() {
        const A: &str = "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG";
        let pool = connect_in_memory().await;
        apply_page(&pool, &[], Some("0026139316408467456-0000000001")).await.expect("apply");
        bind_contract(&pool, A).await.expect("adopt legacy database");
        bind_contract(&pool, A).await.expect("now recorded");
    }
}
