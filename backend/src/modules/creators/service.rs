//! Creator use cases: profile with aggregated support, handle resolution,
//! the creator's wall and the creator count.

use super::model::{CreatorRecord, CreatorView, HandleOwner, Stats};
use super::repository::CreatorRepository;
use crate::error::ApiError;
use crate::modules::tips::model::TipPage;
use crate::modules::tips::repository::TipRepository;
use crate::modules::tips::service::TipService;
use crate::stellar::canonical_address;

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
        Ok(CreatorView::new(record, totals))
    }
}
