//! HTTP routes of the rewards module.

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use super::model::{ClaimRequest, ExclusiveRequest, SupporterView};
use crate::app::AppState;
use crate::clock::unix_now;
use crate::error::ApiError;
use crate::rate_limit::ClientIp;

/// Largest body the rewards routes read: a wallet, a timestamp and a
/// signature fit in well under 1 KB.
pub const REWARDS_REQUEST_MAX: usize = 4 * 1024;
/// Claims per client per minute. Each one may make two ACTA writes (the
/// key allows 20 per minute in total) and holds the issuing lock while it
/// waits for the RPC.
pub const CLAIM_LIMIT_PER_MINUTE: u32 = 5;
/// Exclusive content requests per client per minute (each verifies a
/// signature and may ask ACTA about a revocation).
pub const EXCLUSIVE_LIMIT_PER_MINUTE: u32 = 20;
/// Supporter reads per client per minute. Each one reads the database and
/// may ask the RPC about a pending issue; the page polls a pending credential
/// a few times a minute at most.
pub const SUPPORTER_READ_LIMIT_PER_MINUTE: u32 = 60;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/creators/{handle}/supporter", get(get_supporter).post(post_supporter))
        .route("/api/creators/{handle}/exclusive", post(post_exclusive))
        .layer(DefaultBodyLimit::max(REWARDS_REQUEST_MAX))
}

#[derive(Debug, Deserialize)]
struct SupporterQuery {
    wallet: Option<String>,
}

/// `GET /api/creators/{handle}/supporter?wallet=G...`: tips, threshold and
/// credential of the wallet. 400 `invalid_wallet` without a `G...` wallet.
async fn get_supporter(
    State(state): State<AppState>,
    client: ClientIp,
    Path(handle): Path<String>,
    query: Result<Query<SupporterQuery>, QueryRejection>,
) -> Result<Json<SupporterView>, ApiError> {
    state.supporter_read_limit.check(client, unix_now())?;
    let Query(query) = query.map_err(|e| ApiError::InvalidWallet(e.body_text()))?;
    Ok(Json(state.rewards.standing(&handle, query.wallet.as_deref(), unix_now()).await?))
}

/// `POST /api/creators/{handle}/supporter` with `{ wallet }`: issues the
/// supporter credential (vault first if needed). Same shape as the GET.
async fn post_supporter(
    State(state): State<AppState>,
    client: ClientIp,
    Path(handle): Path<String>,
    body: Result<Json<ClaimRequest>, JsonRejection>,
) -> Result<Json<SupporterView>, ApiError> {
    state.claim_limit.check(client, unix_now())?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidWallet))?;
    Ok(Json(state.rewards.claim(&handle, &request.wallet, unix_now()).await?))
}

/// `POST /api/creators/{handle}/exclusive` with `{ wallet, ts, scheme,
/// signature }`: `{ text, url }`, never cached.
async fn post_exclusive(
    State(state): State<AppState>,
    client: ClientIp,
    Path(handle): Path<String>,
    body: Result<Json<ExclusiveRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    state.exclusive_limit.check(client, unix_now())?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidQuery))?;
    let content = state.rewards.exclusive(&handle, &request, unix_now()).await?;
    let mut response = Json(content).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

fn body_error(rejection: &JsonRejection, invalid: fn(String) -> ApiError) -> ApiError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::PayloadTooLarge(format!("rewards requests are limited to {REWARDS_REQUEST_MAX} bytes"))
    } else {
        invalid(rejection.body_text())
    }
}
