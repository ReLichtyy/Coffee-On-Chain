//! Creator use cases: profile with aggregated support, signed edits of the
//! off-chain profile, handle resolution, the creator's wall and the creator
//! count.

use super::model::{CreatorRecord, CreatorView, HandleOwner, Stats};
use super::profile::{check_fresh, signed_message, ProfileUpdate};
use super::repository::CreatorRepository;
use crate::error::ApiError;
use crate::modules::tips::model::TipPage;
use crate::modules::tips::repository::TipRepository;
use crate::modules::tips::service::TipService;
use crate::stellar::{canonical_address, decode_signature, verify_signed_message};

#[derive(Debug, Clone)]
pub struct CreatorService<C, T> {
    creators: C,
    tips: TipService<T>,
}

impl<C: CreatorRepository, T: TipRepository> CreatorService<C, T> {
    pub fn new(creators: C, tips: TipService<T>) -> Self {
        Self { creators, tips }
    }

    /// Mirrors `resolveHandle(handle)`.
    pub async fn resolve(&self, handle: &str) -> Result<HandleOwner, ApiError> {
        let record = self.record_by_handle(handle).await?;
        Ok(HandleOwner { owner: record.owner })
    }

    /// Creator by handle, with tips, coffees and total aggregated from the
    /// indexed `tip` events.
    pub async fn by_handle(&self, handle: &str) -> Result<CreatorView, ApiError> {
        let record = self.record_by_handle(handle).await?;
        self.view(record).await
    }

    /// Mirrors `loadCreator(owner)`.
    pub async fn by_owner(&self, owner: &str) -> Result<CreatorView, ApiError> {
        let owner = canonical_address(owner).ok_or_else(|| ApiError::InvalidAddress(owner.to_string()))?;
        let record = self
            .creators
            .by_owner(&owner)
            .await?
            .ok_or(ApiError::CreatorNotFound)?;
        self.view(record).await
    }

    /// Mirrors `loadTips(creator)`, paginated and addressed by handle.
    pub async fn tips(&self, handle: &str, cursor: Option<&str>, limit: Option<u32>) -> Result<TipPage, ApiError> {
        let record = self.record_by_handle(handle).await?;
        self.tips.page(&record.owner, cursor, limit).await
    }

    /// Saves the off-chain profile of `handle` if `update` carries a SEP-53
    /// signature of [`signed_message`] by the handle's owner, signed within
    /// the freshness window around `now` (unix seconds) and later than the
    /// saved profile. Returns the creator with the new profile.
    pub async fn update_profile(&self, handle: &str, update: &ProfileUpdate, now: i64) -> Result<CreatorView, ApiError> {
        let profile = update.profile()?;
        let record = self.record_by_handle(handle).await?;
        check_fresh(update.timestamp, now)?;

        let signature = decode_signature(&update.signature).ok_or(ApiError::InvalidSignature)?;
        let message = signed_message(&record.handle, &profile, update.timestamp);
        if !verify_signed_message(&record.owner, &message, &signature) {
            return Err(ApiError::InvalidSignature);
        }

        if !self.creators.save_profile(&record.handle, &profile, update.timestamp).await? {
            return Err(ApiError::StaleSignature(
                "an update signed at the same time or later is already saved".into(),
            ));
        }
        tracing::info!(handle = %record.handle, "profile updated");
        self.view(record).await
    }

    /// Mirrors `loadCreatorCount()`.
    pub async fn stats(&self) -> Result<Stats, ApiError> {
        Ok(Stats {
            creators: self.creators.count().await?,
        })
    }

    async fn record_by_handle(&self, handle: &str) -> Result<CreatorRecord, ApiError> {
        self.creators
            .by_handle(handle)
            .await?
            .ok_or(ApiError::CreatorNotFound)
    }

    async fn view(&self, record: CreatorRecord) -> Result<CreatorView, ApiError> {
        let totals = self.tips.totals(&record.owner).await?;
        let profile = self.creators.profile(&record.handle).await?;
        Ok(CreatorView::new(record, totals, profile))
    }
}
