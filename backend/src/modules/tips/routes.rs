//! HTTP routes of the tips module.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};

use super::model::Support;
use crate::app::AppState;
use crate::error::ApiError;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/support/{creator}/{supporter}", get(get_support))
}

/// `GET /api/support/{creator}/{supporter}`: mirrors `loadSupport(creator, supporter)`.
async fn get_support(
    State(state): State<AppState>,
    Path((creator, supporter)): Path<(String, String)>,
) -> Result<Json<Support>, ApiError> {
    Ok(Json(state.tips.support(&creator, &supporter).await?))
}
