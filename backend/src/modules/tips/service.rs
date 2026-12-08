//! Tip use cases: paging the wall and a supporter's totals.

use super::model::{Support, TipPage, Totals};
use super::repository::TipRepository;
use crate::error::ApiError;
use crate::stellar::{canonical_address, is_event_id};

pub const DEFAULT_PAGE_SIZE: u32 = 20;
pub const MAX_PAGE_SIZE: u32 = 100;

#[derive(Debug, Clone)]
pub struct TipService<R> {
    repo: R,
}

impl<R: TipRepository> TipService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Tips of `creator` (an address), newest first. `cursor` is the
    /// `nextCursor` of the previous page.
    pub async fn page(&self, creator: &str, cursor: Option<&str>, limit: Option<u32>) -> Result<TipPage, ApiError> {
        let limit = limit.unwrap_or(DEFAULT_PAGE_SIZE);
        if limit == 0 || limit > MAX_PAGE_SIZE {
            return Err(ApiError::InvalidQuery(format!("limit must be between 1 and {MAX_PAGE_SIZE}")));
        }
        if let Some(cursor) = cursor {
            if !is_event_id(cursor) {
                return Err(ApiError::InvalidCursor(cursor.to_string()));
            }
        }

        // One extra row tells whether there is another page.
        let mut tips = self.repo.page(creator, cursor, limit + 1).await?;
        let next_cursor = if tips.len() > limit as usize {
            tips.truncate(limit as usize);
            tips.last().map(|t| t.id.clone())
        } else {
            None
        };
        Ok(TipPage { tips, next_cursor })
    }

    /// Aggregate of every tip to `creator` (an address).
    pub async fn totals(&self, creator: &str) -> Result<Totals, ApiError> {
        Ok(self.repo.totals(creator, None).await?)
    }

    /// What `supporter` has given `creator`. Zeros if nothing, like the
    /// contract's `support` read.
    pub async fn support(&self, creator: &str, supporter: &str) -> Result<Support, ApiError> {
        let creator = canonical_address(creator).ok_or_else(|| ApiError::InvalidAddress(creator.to_string()))?;
        let supporter = canonical_address(supporter).ok_or_else(|| ApiError::InvalidAddress(supporter.to_string()))?;
        let totals = self.repo.totals(&creator, Some(&supporter)).await?;
        Ok(totals.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::RepoError;
    use crate::modules::tips::model::TipView;

    /// In-memory fake: `count` tips with descending ids.
    struct FakeRepo {
        count: u32,
    }

    impl TipRepository for FakeRepo {
        async fn page(&self, _creator: &str, _before: Option<&str>, limit: u32) -> Result<Vec<TipView>, RepoError> {
            Ok((0..self.count.min(limit))
                .map(|i| TipView {
                    id: format!("{:019}-{:010}", 100 - i, 0),
                    from: "GSUPPORTER".into(),
                    amount: "1".into(),
                    coffees: 1,
                    message: String::new(),
                    at: "2026-12-07T12:00:00Z".into(),
                    tx_hash: "hash".into(),
                })
                .collect())
        }

        async fn totals(&self, _creator: &str, _supporter: Option<&str>) -> Result<Totals, RepoError> {
            Ok(Totals::default())
        }

        async fn count_at_least(&self, _creator: &str, _supporter: &str, _min_amount: i128) -> Result<u32, RepoError> {
            Ok(0)
        }
    }

    #[tokio::test]
    async fn next_cursor_only_when_more_pages() {
        let service = TipService::new(FakeRepo { count: 3 });
        let page = service.page("GCREATOR", None, Some(2)).await.expect("page");
        assert_eq!(page.tips.len(), 2);
        assert_eq!(page.next_cursor.as_deref(), Some(page.tips[1].id.as_str()));

        let last = service.page("GCREATOR", None, Some(3)).await.expect("page");
        assert_eq!(last.tips.len(), 3);
        assert_eq!(last.next_cursor, None);
    }

    #[tokio::test]
    async fn rejects_bad_limit_and_cursor() {
        let service = TipService::new(FakeRepo { count: 0 });
        assert!(matches!(service.page("G", None, Some(0)).await, Err(ApiError::InvalidQuery(_))));
        assert!(matches!(
            service.page("G", None, Some(MAX_PAGE_SIZE + 1)).await,
            Err(ApiError::InvalidQuery(_))
        ));
        assert!(matches!(service.page("G", Some("123"), None).await, Err(ApiError::InvalidCursor(_))));
    }

    #[tokio::test]
    async fn support_rejects_invalid_addresses() {
        let service = TipService::new(FakeRepo { count: 0 });
        assert!(matches!(service.support("nope", "nope").await, Err(ApiError::InvalidAddress(_))));
    }
}
