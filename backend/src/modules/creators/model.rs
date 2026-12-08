//! Creator data: what the indexer stores and what the API returns.
//!
//! JSON shapes mirror `frontend/src/lib/contract.ts` (`Creator` from the
//! contract bindings), with i128 amounts as decimal strings.

use serde::Serialize;

use super::profile::Profile;
use crate::modules::tips::model::Totals;

/// A decoded `register` event, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCreator {
    pub owner: String,
    pub handle: String,
    pub price: i128,
    pub event_id: String,
    pub ledger: u32,
    /// `ledgerClosedAt` from the RPC (ISO 8601).
    pub registered_at: String,
}

/// A stored creator profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatorRecord {
    pub owner: String,
    pub handle: String,
    /// i128 token units as a decimal string.
    pub price: String,
}

/// Mirrors `Creator` in the contract bindings:
/// `{ owner, handle, price, tips, coffees, total }`, plus the off-chain
/// profile (`displayName`, `bio`, `avatarUrl`), each `null` when empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorView {
    pub owner: String,
    pub handle: String,
    /// Price of one coffee in token units (decimal string). Taken from the
    /// `register` event: `set_price` emits no event, so it can be stale.
    pub price: String,
    pub tips: u32,
    pub coffees: u32,
    /// Total received in token units (decimal string).
    pub total: String,
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
}

impl CreatorView {
    /// `profile` is `None` when the creator never saved one.
    pub fn new(record: CreatorRecord, totals: Totals, profile: Option<Profile>) -> Self {
        let profile = profile.unwrap_or_default();
        Self {
            owner: record.owner,
            handle: record.handle,
            price: record.price,
            tips: totals.tips,
            coffees: totals.coffees,
            total: totals.total.to_string(),
            display_name: profile.display_name,
            bio: profile.bio,
            avatar_url: profile.avatar_url,
        }
    }
}

/// Mirrors `resolveHandle(handle)`: the owner address of a handle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandleOwner {
    pub owner: String,
}

/// Mirrors `loadCreatorCount()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stats {
    pub creators: u32,
}
