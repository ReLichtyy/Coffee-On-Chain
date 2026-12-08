//! Rewards: supporter credentials issued with ACTA.
//!
//! Not built yet. This module will track which supporters crossed a creator's
//! threshold (from `tips` totals) and the ACTA credentials that unlock their
//! rewards. Issuing may later need the platform key (`PLATFORM_SECRET`), which
//! nothing reads today. See docs/alcance-mvp.md before adding anything here.

use axum::Router;

use crate::app::AppState;

/// No routes yet.
pub fn router() -> Router<AppState> {
    Router::new()
}
