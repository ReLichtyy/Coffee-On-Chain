//! HTTP routes of the creators module.

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use super::model::{CreatorView, HandleOwner, Stats};
use crate::app::AppState;
use crate::error::ApiError;
use crate::modules::tips::model::TipPage;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/creators/{handle}", get(get_creator))
        .route("/api/creators/{handle}/tips", get(get_tips))
        .route("/api/handles/{handle}", get(get_handle))
        .route("/api/owners/{owner}", get(get_owner))
        .route("/api/stats", get(get_stats))
}

/// `GET /api/creators/{handle}`: creator plus aggregated support.
async fn get_creator(State(state): State<AppState>, Path(handle): Path<String>) -> Result<Json<CreatorView>, ApiError> {
    Ok(Json(state.creators.by_handle(&handle).await?))
}

#[derive(Debug, Deserialize)]
struct TipsQuery {
    cursor: Option<String>,
    limit: Option<u32>,
}

/// `GET /api/creators/{handle}/tips?cursor=&limit=`: the wall, newest first.
async fn get_tips(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    query: Result<Query<TipsQuery>, QueryRejection>,
) -> Result<Json<TipPage>, ApiError> {
    let Query(query) = query.map_err(|e| ApiError::InvalidQuery(e.to_string()))?;
    // `?cursor=` (empty) means the first page.
    let cursor = query.cursor.as_deref().filter(|c| !c.is_empty());
    Ok(Json(state.creators.tips(&handle, cursor, query.limit).await?))
}

/// `GET /api/handles/{handle}`: mirrors `resolveHandle(handle)`.
async fn get_handle(State(state): State<AppState>, Path(handle): Path<String>) -> Result<Json<HandleOwner>, ApiError> {
    Ok(Json(state.creators.resolve(&handle).await?))
}

/// `GET /api/owners/{owner}`: mirrors `loadCreator(owner)`.
async fn get_owner(State(state): State<AppState>, Path(owner): Path<String>) -> Result<Json<CreatorView>, ApiError> {
    Ok(Json(state.creators.by_owner(&owner).await?))
}

/// `GET /api/stats`: mirrors `loadCreatorCount()`.
async fn get_stats(State(state): State<AppState>) -> Result<Json<Stats>, ApiError> {
    Ok(Json(state.creators.stats().await?))
}
