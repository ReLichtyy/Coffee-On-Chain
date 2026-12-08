//! Error types shared by the modules and their mapping to HTTP responses.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

/// Failure reading or writing the read model.
#[derive(Debug, Error)]
pub enum RepoError {
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// A stored value breaks an invariant (e.g. an amount that is not an i128).
    #[error("corrupt data: {0}")]
    Corrupt(String),
}

/// Error returned by the HTTP API. Serialized as
/// `{ "error": "<code>", "message": "<text>" }`.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("creator not found")]
    CreatorNotFound,
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    #[error("invalid cursor: {0}")]
    InvalidCursor(String),
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error("invalid profile: {0}")]
    InvalidProfile(String),
    /// The signature is malformed or not from the creator's wallet.
    #[error("the signature does not match the creator's wallet")]
    InvalidSignature,
    /// Signed too long ago (or in the future), or not newer than the saved update.
    #[error("stale signature: {0}")]
    StaleSignature(String),
    /// The request body is larger than the route accepts.
    #[error("request body too large: {0}")]
    PayloadTooLarge(String),
    /// Too many requests from this client in the current window.
    #[error("too many requests; try again in {retry_after_secs} seconds")]
    RateLimited { retry_after_secs: u64 },
    /// Goals are off on this server (no Trustless Work key or platform keys).
    #[error("goals are not available on this server")]
    GoalsUnavailable,
    #[error("goal not found")]
    GoalNotFound,
    #[error("transaction not found")]
    TransactionNotFound,
    #[error("invalid goal: {0}")]
    InvalidGoal(String),
    /// The signed XDR does not decode or is not the prepared transaction.
    #[error("invalid transaction: {0}")]
    InvalidTransaction(String),
    /// The goal's state does not allow the action (already one live goal,
    /// deadline passed, over the target, not funded yet...).
    #[error("{0}")]
    GoalConflict(String),
    /// Trustless Work refused the request or could not be reached.
    #[error("Trustless Work: {0}")]
    TrustlessWork(String),
    /// The transaction reached the network and failed there.
    #[error("the transaction failed on-chain: {0}")]
    TransactionFailed(String),
    /// The RPC could not be read or did not confirm the transaction in time.
    #[error("Stellar RPC: {0}")]
    Chain(String),
    #[error("invalid rewards: {0}")]
    InvalidRewards(String),
    /// The `wallet` of a supporter request is not a `G...` account.
    #[error("invalid wallet: {0}")]
    InvalidWallet(String),
    /// The wallet has not given the creator enough tips for the credential.
    #[error("not eligible: {0}")]
    NotEligible(String),
    /// The wallet has no supporter credential (issued and not revoked) for
    /// this creator.
    #[error("this wallet has no supporter credential for this creator")]
    NoCredential,
    /// Supporter credentials are off on this server (no ACTA key, issuer
    /// secret or issuer DID).
    #[error("supporter credentials are not available on this server")]
    RewardsUnavailable,
    /// Supporter credentials are on, but no new one starts for now: a daily
    /// cap of attempts was reached or the issuer account is under its XLM
    /// floor. Unlike `rewards_unavailable`, it passes on its own.
    #[error("supporter credentials are paused for now; try again later")]
    RewardsPaused,
    /// ACTA refused the request or could not be reached. Our own message:
    /// their raw text stays in the log.
    #[error("ACTA: {0}")]
    Acta(String),
    #[error(transparent)]
    Repo(#[from] RepoError),
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            Self::CreatorNotFound => StatusCode::NOT_FOUND,
            Self::InvalidAddress(_) | Self::InvalidCursor(_) | Self::InvalidQuery(_) | Self::InvalidProfile(_) => {
                StatusCode::BAD_REQUEST
            }
            Self::InvalidSignature | Self::StaleSignature(_) => StatusCode::UNAUTHORIZED,
            Self::PayloadTooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::GoalsUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::GoalNotFound | Self::TransactionNotFound => StatusCode::NOT_FOUND,
            Self::InvalidGoal(_) | Self::InvalidTransaction(_) => StatusCode::BAD_REQUEST,
            Self::GoalConflict(_) => StatusCode::CONFLICT,
            Self::TransactionFailed(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::TrustlessWork(_) | Self::Chain(_) | Self::Acta(_) => StatusCode::BAD_GATEWAY,
            Self::InvalidRewards(_) | Self::InvalidWallet(_) => StatusCode::BAD_REQUEST,
            Self::NotEligible(_) | Self::NoCredential => StatusCode::FORBIDDEN,
            Self::RewardsUnavailable | Self::RewardsPaused => StatusCode::SERVICE_UNAVAILABLE,
            Self::Repo(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Stable machine-readable code for the frontend.
    fn code(&self) -> &'static str {
        match self {
            Self::CreatorNotFound => "creator_not_found",
            Self::InvalidAddress(_) => "invalid_address",
            Self::InvalidCursor(_) => "invalid_cursor",
            Self::InvalidQuery(_) => "invalid_query",
            Self::InvalidProfile(_) => "invalid_profile",
            Self::InvalidSignature => "invalid_signature",
            Self::StaleSignature(_) => "stale_signature",
            Self::PayloadTooLarge(_) => "payload_too_large",
            Self::RateLimited { .. } => "rate_limited",
            Self::GoalsUnavailable => "goals_unavailable",
            Self::GoalNotFound => "goal_not_found",
            Self::TransactionNotFound => "transaction_not_found",
            Self::InvalidGoal(_) => "invalid_goal",
            Self::InvalidTransaction(_) => "invalid_transaction",
            Self::GoalConflict(_) => "goal_conflict",
            Self::TrustlessWork(_) => "trustless_work_error",
            Self::TransactionFailed(_) => "transaction_failed",
            Self::Chain(_) => "chain_error",
            Self::InvalidRewards(_) => "invalid_rewards",
            Self::InvalidWallet(_) => "invalid_wallet",
            Self::NotEligible(_) => "not_eligible",
            Self::NoCredential => "no_credential",
            Self::RewardsUnavailable => "rewards_unavailable",
            Self::RewardsPaused => "rewards_paused",
            Self::Acta(_) => "acta_error",
            Self::Repo(_) => "internal",
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let message = match &self {
            Self::Repo(err) => {
                // Details stay in the logs, not in the response.
                tracing::error!(error = %err, "request failed");
                "internal error".to_string()
            }
            other => other.to_string(),
        };
        let retry_after = match &self {
            Self::RateLimited { retry_after_secs } => Some(*retry_after_secs),
            _ => None,
        };
        let body = ErrorBody {
            error: self.code(),
            message,
        };
        let mut response = (self.status(), Json(body)).into_response();
        if let Some(secs) = retry_after {
            response.headers_mut().insert(axum::http::header::RETRY_AFTER, secs.into());
        }
        response
    }
}
