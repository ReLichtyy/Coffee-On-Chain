//! Creator data: what the indexer stores and what the API returns.
//!
//! JSON shapes mirror `frontend/src/lib/contract.ts` (`Creator` from the
//! contract bindings), with i128 amounts as decimal strings.

use serde::Serialize;

use super::profile::Profile;
use super::rewards::Rewards;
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
/// profile (`displayName`, `bio`, `avatarUrl`), each `null` when empty, and
/// what the supporter credential asks for (`supporterThreshold`) and whether
/// it unlocks anything (`hasExclusive`). Never the exclusive content itself.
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
    pub supporter_threshold: u32,
    pub has_exclusive: bool,
}

impl CreatorView {
    /// `profile` and `rewards` are `None` when the creator never saved them.
    pub fn new(record: CreatorRecord, totals: Totals, profile: Option<Profile>, rewards: Option<Rewards>) -> Self {
        let profile = profile.unwrap_or_default();
        let rewards = rewards.unwrap_or_default().summary();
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
            supporter_threshold: rewards.supporter_threshold,
            has_exclusive: rewards.has_exclusive,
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
