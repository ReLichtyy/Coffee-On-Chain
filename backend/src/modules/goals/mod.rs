//! Goals: funding goals held in Trustless Work escrows.
//!
//! Not built yet. This module will index goal escrows (target, raised amount,
//! state) and expose them read-only. Contributions are signed in the browser
//! and go straight to the escrow, never through this backend or the contract.
//! See docs/alcance-mvp.md before adding anything here.

use axum::Router;

use crate::app::AppState;

/// No routes yet.
pub fn router() -> Router<AppState> {
    Router::new()
}
