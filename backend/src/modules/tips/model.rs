//! Tip data: what the indexer stores and what the API returns.
//!
//! JSON shapes mirror `frontend/src/lib/contract.ts` (`Tip`, `Support`), with
//! i128 amounts as decimal strings.

use serde::Serialize;

/// A decoded `tip` event, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTip {
    pub event_id: String,
    pub creator: String,
    pub supporter: String,
    pub amount: i128,
    pub coffees: u32,
    pub message: String,
    pub ledger: u32,
    /// `ledgerClosedAt` from the RPC (ISO 8601).
    pub closed_at: String,
    pub tx_hash: String,
}

/// One tip on the wall. Mirrors `Tip` in `frontend/src/lib/contract.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TipView {
    /// RPC event id.
    pub id: String,
    /// Supporter address.
    pub from: String,
    /// i128 token units as a decimal string.
    pub amount: String,
    pub coffees: u32,
    pub message: String,
    /// Ledger close time (ISO 8601).
    pub at: String,
    pub tx_hash: String,
}

/// A page of tips, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TipPage {
    pub tips: Vec<TipView>,
    /// Pass as `cursor` to get the next (older) page. `null` on the last page.
    pub next_cursor: Option<String>,
}

/// Aggregate of a set of tips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub tips: u32,
    pub coffees: u32,
    pub total: i128,
}

/// What a supporter has given a creator. Mirrors `Support` in the contract
/// bindings: `{ tips, coffees, total }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Support {
    pub tips: u32,
    pub coffees: u32,
    /// i128 token units as a decimal string.
    pub total: String,
}

impl From<Totals> for Support {
    fn from(t: Totals) -> Self {
        Self {
            tips: t.tips,
            coffees: t.coffees,
            total: t.total.to_string(),
        }
    }
}
