//! Indexer: polls Stellar RPC `getEvents` for the contract and stores the
//! `tip` and `register` events in SQLite.
//!
//! - Resumes from the saved cursor, or from `START_LEDGER` on first run.
//! - Each page (events + new cursor) is written in one transaction and every
//!   insert is idempotent by event id, so retries and restarts are safe.
//! - A page is all or nothing: if one of its `tip` / `register` events does not
//!   decode or does not fit the stored data, nothing is written, the cursor
//!   stays and the page is retried on the next tick. Events with other names
//!   are skipped.
//! - Errors are logged and retried on the next tick; the loop never exits on
//!   its own. It stops when the shutdown signal fires.
//!
//! Known limit: the RPC keeps only a recent window of ledgers (about 7 days on
//! testnet). Events older than that window cannot be read from the RPC and are
//! reported as a gap in the logs.

pub mod decode;
pub mod store;

use std::time::Duration;

use sqlx::sqlite::SqlitePool;
use stellar_rpc_client::{Client, EventStart, EventType};
use thiserror::Error;
use tokio::sync::watch;

use self::decode::{decode, ContractEvent, DecodeError, RawEvent};
use crate::stellar::{ledger_of_cursor, ledger_start_cursor};

/// Events per `getEvents` request.
const PAGE_LIMIT: usize = 500;
/// Pause between pages while catching up, to stay gentle with the public RPC.
const CATCH_UP_DELAY: Duration = Duration::from_millis(250);

#[derive(Debug, Error)]
pub enum IndexerError {
    // Boxed: `stellar_rpc_client::Error` is large (>= 256 bytes) and would
    // bloat every `Result` the indexer returns.
    #[error("rpc error: {0}")]
    Rpc(Box<stellar_rpc_client::Error>),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("could not decode event {event_id}: {source}")]
    Decode {
        event_id: String,
        #[source]
        source: DecodeError,
    },
}

impl From<stellar_rpc_client::Error> for IndexerError {
    fn from(err: stellar_rpc_client::Error) -> Self {
        Self::Rpc(Box::new(err))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    CaughtUp,
    Behind,
}

/// One `getEvents` response, reduced to what the indexer uses (independent of
/// the RPC client types so tests can build it).
struct Page<'a> {
    events: Vec<RawEvent<'a>>,
    /// Cursor returned by the RPC. Can be empty.
    cursor: &'a str,
    latest_ledger: u32,
}

pub struct Indexer {
    client: Client,
    pool: SqlitePool,
    contract_ids: Vec<String>,
    start_ledger: u32,
    poll_interval: Duration,
}

impl Indexer {
    pub fn new(client: Client, pool: SqlitePool, contract_id: String, start_ledger: u32, poll_interval: Duration) -> Self {
        Self {
            client,
            pool,
            contract_ids: vec![contract_id],
            start_ledger,
            poll_interval,
        }
    }

    /// Runs until `shutdown` turns true (or its sender is dropped).
    pub async fn run(self, mut shutdown: watch::Receiver<bool>) {
        tracing::info!(contract = %self.contract_ids[0], "indexer started");
        loop {
            // Copy the flag out so the watch guard is not held across an await.
            let stop = *shutdown.borrow();
            if stop {
                break;
            }
            let wait = match self.sync_page().await {
                Ok(Progress::CaughtUp) => self.poll_interval,
                Ok(Progress::Behind) => CATCH_UP_DELAY,
                Err(err) => {
                    tracing::error!(error = %err, retry_in_secs = self.poll_interval.as_secs(), "indexer sync failed");
                    self.poll_interval
                }
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                changed = shutdown.changed() => {
                    if changed.is_err() {
                        tracing::warn!("shutdown sender dropped, stopping indexer");
                    }
                    break;
                }
            }
        }
        tracing::info!("indexer stopped");
    }

    /// Reads and stores one page of events.
    async fn sync_page(&self) -> Result<Progress, IndexerError> {
        let saved_cursor = store::load_cursor(&self.pool).await?;
        let start = match &saved_cursor {
            Some(cursor) => EventStart::Cursor(cursor.clone()),
            None => EventStart::Ledger(self.first_ledger().await?),
        };

        let response = match self
            .client
            .get_events(start, Some(EventType::Contract), &self.contract_ids, &[], Some(PAGE_LIMIT))
            .await
        {
            Ok(response) => response,
            Err(err) => {
                if let Some(cursor) = &saved_cursor {
                    self.reset_if_out_of_retention(cursor).await;
                }
                return Err(err.into());
            }
        };

        let page = Page {
            events: response.events.iter().map(raw_event).collect(),
            cursor: &response.cursor,
            latest_ledger: response.latest_ledger,
        };
        ingest_page(&self.pool, &page, saved_cursor.as_deref()).await
    }

    /// `START_LEDGER`, moved forward to the oldest ledger the RPC still keeps.
    async fn first_ledger(&self) -> Result<u32, IndexerError> {
        let health = self.client.get_health().await?;
        if self.start_ledger < health.oldest_ledger {
            tracing::warn!(
                start_ledger = self.start_ledger,
                oldest_ledger = health.oldest_ledger,
                "START_LEDGER is older than the RPC retention window: events before oldest_ledger are missing"
            );
            return Ok(health.oldest_ledger);
        }
        Ok(self.start_ledger)
    }

    /// After a failed request: if the saved cursor fell out of the RPC window
    /// (e.g. the backend was down for days), forget it so the next sync starts
    /// at the oldest available ledger, and log the gap.
    async fn reset_if_out_of_retention(&self, cursor: &str) {
        let Some(cursor_ledger) = ledger_of_cursor(cursor) else {
            tracing::error!(cursor, "saved cursor is malformed, clearing it");
            if let Err(err) = store::clear_cursor(&self.pool).await {
                tracing::error!(error = %err, "could not clear the malformed cursor");
            }
            return;
        };
        let health = match self.client.get_health().await {
            Ok(health) => health,
            Err(err) => {
                tracing::warn!(error = %err, "could not check RPC retention after a failed sync");
                return;
            }
        };
        if cursor_ledger < health.oldest_ledger {
            tracing::error!(
                cursor_ledger,
                oldest_ledger = health.oldest_ledger,
                "saved cursor is older than the RPC retention window: events in between are lost, restarting from oldest_ledger"
            );
            if let Err(err) = store::clear_cursor(&self.pool).await {
                tracing::error!(error = %err, "could not clear the stale cursor");
            }
        }
    }
}

fn raw_event(event: &stellar_rpc_client::Event) -> RawEvent<'_> {
    RawEvent {
        id: &event.id,
        ledger: event.ledger,
        ledger_closed_at: &event.ledger_closed_at,
        tx_hash: event.tx_hash.as_deref(),
        topics: &event.topic,
        value: &event.value,
    }
}

/// Decodes and stores one page, then tells whether more events are waiting.
/// If any event fails, nothing is stored and the cursor does not move.
async fn ingest_page(pool: &SqlitePool, page: &Page<'_>, saved_cursor: Option<&str>) -> Result<Progress, IndexerError> {
    let events = decode_events(&page.events)?;
    let next_cursor = next_cursor(page, saved_cursor);
    let applied = store::apply_page(pool, &events, next_cursor.as_deref()).await?;
    if applied.tips > 0 || applied.creators > 0 {
        tracing::info!(
            tips = applied.tips,
            creators = applied.creators,
            duplicates = applied.duplicates,
            "indexed events"
        );
    }
    Ok(progress(page, next_cursor.as_deref().or(saved_cursor)))
}

/// Decodes a page. An event with a name this indexer does not store is
/// skipped; any other decode failure fails the whole page, so the cursor never
/// moves past an event that was lost.
fn decode_events(raws: &[RawEvent<'_>]) -> Result<Vec<ContractEvent>, IndexerError> {
    let mut events = Vec::with_capacity(raws.len());
    for raw in raws {
        match decode(raw) {
            Ok(ContractEvent::Ignored { name }) => {
                tracing::info!(event_id = raw.id, name = %name, "skipping contract event this indexer does not store");
            }
            Ok(decoded) => events.push(decoded),
            Err(source) => {
                tracing::error!(
                    event_id = raw.id,
                    error = %source,
                    topics = ?raw.topics,
                    value = raw.value,
                    "could not decode contract event: page not stored, it will be retried"
                );
                return Err(IndexerError::Decode {
                    event_id: raw.id.to_string(),
                    source,
                });
            }
        }
    }
    Ok(events)
}

/// Cursor to save after `page`, or `None` to keep the saved one.
///
/// The RPC normally returns one. If it returns an empty cursor, resume after
/// the last event of the page (cursors are exclusive, so nothing is skipped);
/// with no events, resume at the start of `latest_ledger`: a page below the
/// limit means the RPC scanned every ledger up to there, and `latest_ledger`
/// itself is read again. Never moves back behind the saved cursor.
fn next_cursor(page: &Page<'_>, saved_cursor: Option<&str>) -> Option<String> {
    if !page.cursor.is_empty() {
        return Some(page.cursor.to_string());
    }
    // Event ids were validated by `decode_events`, so they are valid cursors.
    let fallback = match page.events.last() {
        Some(last) => last.id.to_string(),
        None => ledger_start_cursor(page.latest_ledger),
    };
    if saved_cursor.is_some_and(|saved| fallback.as_str() <= saved) {
        tracing::warn!(saved_cursor, "getEvents returned an empty cursor, keeping the saved one");
        return None;
    }
    tracing::warn!(cursor = %fallback, "getEvents returned an empty cursor, resuming from the last event or the latest ledger");
    Some(fallback)
}

/// Whether to fetch the next page right away. A full page means the RPC
/// stopped at the limit, so more events can follow even when the cursor
/// already reached `latest_ledger`.
fn progress(page: &Page<'_>, cursor: Option<&str>) -> Progress {
    if page.events.len() >= PAGE_LIMIT {
        return Progress::Behind;
    }
    match cursor.and_then(ledger_of_cursor) {
        Some(ledger) if ledger < page.latest_ledger => Progress::Behind,
        _ => Progress::CaughtUp,
    }
}

#[cfg(test)]
mod tests {
    use stellar_xdr::{AccountId, Limits, PublicKey, ScAddress, ScMap, ScMapEntry, ScString, ScSymbol, ScVal, Uint256, WriteXdr};

    use super::*;
    use crate::db::connect_in_memory;

    const LATEST: u32 = 6_090_000;
    const SAVED: &str = "0026139316408467456-0000000001";
    const ID_1: &str = "0026139316408467456-0000000002";
    const ID_2: &str = "0026139316408467456-0000000003";
    const RPC_CURSOR: &str = "0026139316408467456-0000000009";
    const CLOSED_AT: &str = "2026-12-07T12:00:00Z";

    fn b64(value: &ScVal) -> String {
        value.to_xdr_base64(Limits::none()).expect("encode XDR")
    }

    fn symbol(s: &str) -> ScVal {
        ScVal::Symbol(ScSymbol(s.try_into().expect("symbol")))
    }

    fn address(byte: u8) -> ScVal {
        ScVal::Address(ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256([byte; 32])))))
    }

    /// Topics and value of a well formed `tip` event.
    fn tip_parts() -> (Vec<String>, String) {
        let topics = vec![b64(&symbol("tip")), b64(&address(1)), b64(&address(2))];
        let entries: Vec<ScMapEntry> = [
            ("amount", ScVal::from(10_000_000i128)),
            ("coffees", ScVal::U32(1)),
            ("message", ScVal::String(ScString("hola".try_into().expect("string")))),
        ]
        .into_iter()
        .map(|(key, val)| ScMapEntry { key: symbol(key), val })
        .collect();
        let value = b64(&ScVal::Map(Some(ScMap(entries.try_into().expect("map")))));
        (topics, value)
    }

    fn raw<'a>(id: &'a str, topics: &'a [String], value: &'a str) -> RawEvent<'a> {
        RawEvent {
            id,
            ledger: 1,
            ledger_closed_at: CLOSED_AT,
            tx_hash: Some("hash"),
            topics,
            value,
        }
    }

    async fn tip_count(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM tips")
            .fetch_one(pool)
            .await
            .expect("count tips")
    }

    async fn pool_with_saved_cursor() -> SqlitePool {
        let pool = connect_in_memory().await;
        store::apply_page(&pool, &[], Some(SAVED)).await.expect("save cursor");
        pool
    }

    #[tokio::test]
    async fn malformed_tip_fails_the_page_and_keeps_the_cursor() {
        let pool = pool_with_saved_cursor().await;
        let (topics, value) = tip_parts();
        let void = b64(&ScVal::Void);
        let page = Page {
            events: vec![raw(ID_1, &topics, &value), raw(ID_2, &topics, &void)],
            cursor: RPC_CURSOR,
            latest_ledger: LATEST,
        };

        let result = ingest_page(&pool, &page, Some(SAVED)).await;
        assert!(
            matches!(&result, Err(IndexerError::Decode { event_id, .. }) if event_id == ID_2),
            "{result:?}"
        );
        assert_eq!(store::load_cursor(&pool).await.expect("load").as_deref(), Some(SAVED));
        assert_eq!(tip_count(&pool).await, 0, "a failed page must store nothing");
    }

    #[tokio::test]
    async fn bad_event_id_fails_the_page() {
        let pool = pool_with_saved_cursor().await;
        let (topics, value) = tip_parts();
        let page = Page {
            events: vec![raw("1-1", &topics, &value)],
            cursor: RPC_CURSOR,
            latest_ledger: LATEST,
        };
        assert!(ingest_page(&pool, &page, Some(SAVED)).await.is_err());
        assert_eq!(store::load_cursor(&pool).await.expect("load").as_deref(), Some(SAVED));
    }

    #[tokio::test]
    async fn unknown_event_is_skipped_and_the_cursor_moves() {
        let pool = pool_with_saved_cursor().await;
        let (topics, value) = tip_parts();
        let other = vec![b64(&symbol("goal_funded"))];
        let void = b64(&ScVal::Void);
        let page = Page {
            events: vec![raw(ID_1, &other, &void), raw(ID_2, &topics, &value)],
            cursor: RPC_CURSOR,
            latest_ledger: LATEST,
        };
        ingest_page(&pool, &page, Some(SAVED)).await.expect("ingest");
        assert_eq!(store::load_cursor(&pool).await.expect("load").as_deref(), Some(RPC_CURSOR));
        assert_eq!(tip_count(&pool).await, 1);
    }

    #[test]
    fn full_page_is_behind_even_at_the_latest_ledger() {
        let topics: Vec<String> = Vec::new();
        let at_latest = ledger_start_cursor(LATEST);
        let full = Page {
            events: vec![raw(ID_1, &topics, ""); PAGE_LIMIT],
            cursor: &at_latest,
            latest_ledger: LATEST,
        };
        assert_eq!(progress(&full, Some(&at_latest)), Progress::Behind);

        let partial = Page {
            events: vec![raw(ID_1, &topics, ""); PAGE_LIMIT - 1],
            cursor: &at_latest,
            latest_ledger: LATEST,
        };
        assert_eq!(progress(&partial, Some(&at_latest)), Progress::CaughtUp);
    }

    #[tokio::test]
    async fn empty_rpc_cursor_without_events_moves_to_the_latest_ledger() {
        let pool = connect_in_memory().await;
        let page = Page {
            events: Vec::new(),
            cursor: "",
            latest_ledger: LATEST,
        };
        let progress = ingest_page(&pool, &page, None).await.expect("ingest");
        assert_eq!(progress, Progress::CaughtUp);
        assert_eq!(
            store::load_cursor(&pool).await.expect("load"),
            Some(ledger_start_cursor(LATEST)),
            "without a cursor the next poll would read START_LEDGER again"
        );
    }

    #[tokio::test]
    async fn empty_rpc_cursor_resumes_after_the_last_event() {
        let pool = connect_in_memory().await;
        let (topics, value) = tip_parts();
        let page = Page {
            events: vec![raw(ID_1, &topics, &value)],
            cursor: "",
            latest_ledger: LATEST,
        };
        let progress = ingest_page(&pool, &page, None).await.expect("ingest");
        assert_eq!(store::load_cursor(&pool).await.expect("load").as_deref(), Some(ID_1));
        assert_eq!(progress, Progress::Behind);
    }

    #[test]
    fn empty_rpc_cursor_never_moves_back() {
        let ahead = ledger_start_cursor(LATEST + 1);
        let page = Page {
            events: Vec::new(),
            cursor: "",
            latest_ledger: LATEST,
        };
        assert_eq!(next_cursor(&page, Some(&ahead)), None);
    }
}
