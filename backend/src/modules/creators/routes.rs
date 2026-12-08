//! HTTP routes of the creators module.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;

use super::model::{CreatorView, HandleOwner, Stats};
use super::profile::{ProfileUpdate, PROFILE_BODY_MAX};
use crate::app::AppState;
use crate::error::ApiError;
use crate::modules::tips::model::TipPage;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/creators/{handle}", get(get_creator))
        .route("/api/creators/{handle}/tips", get(get_tips))
        .route(
            "/api/creators/{handle}/profile",
            put(put_profile).layer(DefaultBodyLimit::max(PROFILE_BODY_MAX)),
        )
        .route("/api/handles/{handle}", get(get_handle))
        .route("/api/owners/{owner}", get(get_owner))
        .route("/api/stats", get(get_stats))
}

/// `GET /api/creators/{handle}`: creator plus aggregated support.
async fn get_creator(State(state): State<AppState>, Path(handle): Path<String>) -> Result<Json<CreatorView>, ApiError> {
    Ok(Json(state.creators.by_handle(&handle).await?))
}

/// `PUT /api/creators/{handle}/profile`: saves the off-chain profile, signed
/// by the handle's owner (see `profile::signed_message`). Returns the creator
/// as `GET /api/creators/{handle}` does. A body over `PROFILE_BODY_MAX` bytes
/// is rejected with 413 `payload_too_large` before it is parsed.
async fn put_profile(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    body: Result<Json<ProfileUpdate>, JsonRejection>,
) -> Result<Json<CreatorView>, ApiError> {
    let Json(update) = body.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::PayloadTooLarge(format!("the profile body is limited to {PROFILE_BODY_MAX} bytes"))
        } else {
            ApiError::InvalidProfile(e.body_text())
        }
    })?;
    Ok(Json(state.creators.update_profile(&handle, &update, unix_now()).await?))
}

/// Seconds since the Unix epoch. A clock before 1970 reads as 0, which makes
/// every signature stale instead of crashing the request.
fn unix_now() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX),
        Err(err) => {
            tracing::error!(error = %err, "system clock is before 1970");
            0
        }
    }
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
