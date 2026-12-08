//! HTTP routes of the creators module.

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;

use super::card::{self, Accent, CardOptions, Lang};
use super::model::{CreatorView, HandleOwner, Stats};
use super::profile::{ProfileUpdate, PROFILE_BODY_MAX};
use super::rewards::{RewardsSummary, RewardsUpdate, REWARDS_BODY_MAX};
use crate::app::AppState;
use crate::clock::unix_now;
use crate::error::ApiError;
use crate::modules::tips::model::TipPage;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/creators/{handle}", get(get_creator))
        .route("/api/creators/{handle}/card.svg", get(get_creator_card))
        .route("/api/creators/{handle}/button.svg", get(get_creator_button))
        .route("/api/creators/{handle}/tips", get(get_tips))
        .route(
            "/api/creators/{handle}/profile",
            put(put_profile).layer(DefaultBodyLimit::max(PROFILE_BODY_MAX)),
        )
        .route(
            "/api/creators/{handle}/rewards",
            put(put_rewards).layer(DefaultBodyLimit::max(REWARDS_BODY_MAX)),
        )
        .route("/api/handles/{handle}", get(get_handle))
        .route("/api/owners/{owner}", get(get_owner))
        .route("/api/stats", get(get_stats))
}

/// `GET /api/creators/{handle}`: creator plus aggregated support.
async fn get_creator(State(state): State<AppState>, Path(handle): Path<String>) -> Result<Json<CreatorView>, ApiError> {
    Ok(Json(state.creators.by_handle(&handle).await?))
}

#[derive(Debug, Deserialize)]
struct CardQuery {
    accent: Option<String>,
    banner: Option<String>,
    wall: Option<String>,
    lang: Option<String>,
}

/// `GET /api/creators/{handle}/card.svg`: live creator card SVG for Markdown /
/// GitHub README embeds. Visual options come from query parameters; profile,
/// stats, active goal and optional wall tips come live from the database.
async fn get_creator_card(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    query: Result<Query<CardQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let options = match query {
        Ok(Query(q)) => CardOptions::from_params(
            q.accent.as_deref(),
            q.banner.as_deref(),
            q.wall.as_deref(),
            q.lang.as_deref(),
        ),
        Err(_) => CardOptions::default(),
    };
    let creator = state.creators.by_handle(&handle).await?;
    let tips = if options.show_wall {
        state.creators.tips(&handle, None, Some(2)).await?.tips
    } else {
        Vec::new()
    };
    let goal = match state.goals.current(&handle).await {
        Ok(goal) => Some(goal),
        Err(ApiError::GoalNotFound) => None,
        Err(err) => {
            tracing::warn!(%handle, error = %err, "could not read goal for creator SVG card; omitting goal bar");
            None
        }
    };
    let svg = card::render(&creator, goal.as_ref(), &tips, options);
    Ok(svg_response(svg))
}

#[derive(Debug, Deserialize)]
struct ButtonQuery {
    coffees: Option<u32>,
    accent: Option<String>,
    lang: Option<String>,
}

/// `GET /api/creators/{handle}/button.svg?coffees=3&accent=leaf&lang=es`:
/// quick-amount pill button SVG for Markdown / GitHub READMEs.
async fn get_creator_button(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    query: Result<Query<ButtonQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    let (coffees, accent, lang) = match query {
        Ok(Query(q)) => (
            q.coffees.unwrap_or(1),
            Accent::parse(q.accent.as_deref()),
            Lang::parse(q.lang.as_deref()),
        ),
        Err(_) => (1, Accent::default(), Lang::default()),
    };
    let creator = state.creators.by_handle(&handle).await?;
    Ok(svg_response(card::render_button(&creator, coffees, accent, lang)))
}

fn svg_response(svg: String) -> Response {
    let mut response = (StatusCode::OK, svg).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/svg+xml; charset=utf-8"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=60"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'"),
    );
    response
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

/// `PUT /api/creators/{handle}/rewards`: saves the supporter threshold and
/// the exclusive text and link, signed by the handle's owner (see
/// `rewards::signed_message`). Returns `{ supporterThreshold, hasExclusive }`.
async fn put_rewards(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    body: Result<Json<RewardsUpdate>, JsonRejection>,
) -> Result<Json<RewardsSummary>, ApiError> {
    let Json(update) = body.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::PayloadTooLarge(format!("the rewards body is limited to {REWARDS_BODY_MAX} bytes"))
        } else {
            ApiError::InvalidRewards(e.body_text())
        }
    })?;
    Ok(Json(state.creators.update_rewards(&handle, &update, unix_now()).await?))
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
