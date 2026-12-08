//! HTTP routes of the goals module.

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};

use super::model::{CompleteRequest, ContributeRequest, GoalView, NewGoalRequest, PreparedTx, SubmitRequest};
use crate::app::AppState;
use crate::clock::unix_now;
use crate::error::ApiError;
use crate::rate_limit::ClientIp;

/// Largest body the goal routes read. A signed Soroban transaction is a few KB.
pub const GOAL_BODY_MAX: usize = 64 * 1024;
/// Prepare requests (create, contribute, complete) per client per minute.
/// Each one calls Trustless Work, whose key allows 50 per minute in total.
pub const PREPARE_LIMIT_PER_MINUTE: u32 = 10;
/// Signed transactions sent per client per minute. Each one may be sent
/// through Trustless Work (same shared quota) and holds the goals lock while
/// it waits for the RPC.
pub const SUBMIT_LIMIT_PER_MINUTE: u32 = 20;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/creators/{handle}/goal", get(get_current).post(post_goal))
        .route("/api/goals/{id}", get(get_goal))
        .route("/api/goals/{id}/contribute", post(post_contribute))
        .route("/api/goals/{id}/complete", post(post_complete))
        .route("/api/goal-transactions/{id}", post(post_transaction))
        .layer(DefaultBodyLimit::max(GOAL_BODY_MAX))
}

/// `GET /api/creators/{handle}/goal`: the creator's newest goal, with its
/// contributions. 404 `goal_not_found` if it never had one.
async fn get_current(State(state): State<AppState>, Path(handle): Path<String>) -> Result<Json<GoalView>, ApiError> {
    Ok(Json(state.goals.current(&handle).await?))
}

/// `GET /api/goals/{id}`
async fn get_goal(
    State(state): State<AppState>,
    id: Result<Path<i64>, PathRejection>,
) -> Result<Json<GoalView>, ApiError> {
    Ok(Json(state.goals.by_id(goal_id(id)?).await?))
}

/// `POST /api/creators/{handle}/goal`: escrow deploy for the creator to sign.
async fn post_goal(
    State(state): State<AppState>,
    client: ClientIp,
    Path(handle): Path<String>,
    body: Result<Json<NewGoalRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<PreparedTx>), ApiError> {
    state.prepare_limit.check(client, unix_now())?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidGoal))?;
    let prepared = state.goals.prepare_goal(&handle, &request, unix_now()).await?;
    Ok((StatusCode::CREATED, Json(prepared)))
}

/// `POST /api/goals/{id}/contribute`: fund transaction for the contributor to sign.
async fn post_contribute(
    State(state): State<AppState>,
    client: ClientIp,
    id: Result<Path<i64>, PathRejection>,
    body: Result<Json<ContributeRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<PreparedTx>), ApiError> {
    state.prepare_limit.check(client, unix_now())?;
    let id = goal_id(id)?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidGoal))?;
    let prepared = state.goals.prepare_contribution(id, &request, unix_now()).await?;
    Ok((StatusCode::CREATED, Json(prepared)))
}

/// `POST /api/goals/{id}/complete`: "milestone completed" for the creator to sign.
async fn post_complete(
    State(state): State<AppState>,
    client: ClientIp,
    id: Result<Path<i64>, PathRejection>,
    body: Result<Json<CompleteRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<PreparedTx>), ApiError> {
    state.prepare_limit.check(client, unix_now())?;
    let id = goal_id(id)?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidGoal))?;
    let prepared = state.goals.prepare_completion(id, &request, unix_now()).await?;
    Ok((StatusCode::CREATED, Json(prepared)))
}

/// `POST /api/goal-transactions/{id}`: the prepared transaction, signed.
/// Returns the goal after the transaction landed.
async fn post_transaction(
    State(state): State<AppState>,
    client: ClientIp,
    Path(id): Path<String>,
    body: Result<Json<SubmitRequest>, JsonRejection>,
) -> Result<Json<GoalView>, ApiError> {
    state.submit_limit.check(client, unix_now())?;
    let Json(request) = body.map_err(|e| body_error(&e, ApiError::InvalidTransaction))?;
    Ok(Json(state.goals.submit(&id, &request, unix_now()).await?))
}

fn goal_id(id: Result<Path<i64>, PathRejection>) -> Result<i64, ApiError> {
    id.map(|Path(id)| id).map_err(|_| ApiError::GoalNotFound)
}

fn body_error(rejection: &JsonRejection, invalid: fn(String) -> ApiError) -> ApiError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::PayloadTooLarge(format!("goal requests are limited to {GOAL_BODY_MAX} bytes"))
    } else {
        invalid(rejection.body_text())
    }
}
