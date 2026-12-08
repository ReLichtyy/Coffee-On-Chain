//! HTTP application: shared state, router, CORS and the health check.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderValue, Method};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use sqlx::sqlite::SqlitePool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::error::{ApiError, RepoError};
use crate::indexer::store;
use crate::modules::creators::repository::SqliteCreatorRepository;
use crate::modules::creators::service::CreatorService;
use crate::modules::tips::repository::SqliteTipRepository;
use crate::modules::tips::service::TipService;
use crate::modules::{creators, goals, rewards, tips};
use crate::stellar::ledger_of_cursor;

pub type Creators = CreatorService<SqliteCreatorRepository, SqliteTipRepository>;
pub type Tips = TipService<SqliteTipRepository>;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub creators: Arc<Creators>,
    pub tips: Arc<Tips>,
}

impl AppState {
    pub fn new(pool: SqlitePool) -> Self {
        let tips = TipService::new(SqliteTipRepository::new(pool.clone()));
        let creators = CreatorService::new(SqliteCreatorRepository::new(pool.clone()), tips.clone());
        Self {
            pool,
            creators: Arc::new(creators),
            tips: Arc::new(tips),
        }
    }
}

pub fn router(state: AppState, allowed_origins: Vec<HeaderValue>) -> Router {
    // Read-only API: GET only. Writes are signed in the browser.
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins))
        .allow_methods([Method::GET])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .route("/health", get(health))
        .merge(creators::routes::router())
        .merge(tips::routes::router())
        .merge(goals::router())
        .merge(rewards::router())
        .with_state(state)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Health {
    status: &'static str,
    /// Last ledger the indexer has reached, `null` before the first sync.
    indexed_ledger: Option<u32>,
}

/// `GET /health`
async fn health(State(state): State<AppState>) -> Result<Json<Health>, ApiError> {
    let cursor = store::load_cursor(&state.pool).await.map_err(RepoError::from)?;
    Ok(Json(Health {
        status: "ok",
        indexed_ledger: cursor.as_deref().and_then(ledger_of_cursor),
    }))
}

#[cfg(test)]
mod tests {
    use axum::body::{to_bytes, Body};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    use super::*;
    use crate::db::connect_in_memory;
    use crate::modules::creators::model::NewCreator;

    async fn app() -> Router {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        let creator = NewCreator {
            owner: "GANA".into(),
            handle: "ana".into(),
            price: 10_000_000,
            event_id: "0026139316408467456-0000000001".into(),
            ledger: 1,
            registered_at: "2026-12-07T12:00:00Z".into(),
        };
        creators::repository::insert(&mut conn, &creator).await.expect("insert");
        drop(conn);
        router(AppState::new(pool), vec![HeaderValue::from_static("http://localhost:5173")])
    }

    async fn get_json(app: Router, uri: &str) -> (StatusCode, serde_json::Value) {
        let response = app
            .oneshot(Request::get(uri).body(Body::empty()).expect("request"))
            .await
            .expect("response");
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    #[tokio::test]
    async fn health_reports_no_ledger_before_first_sync() {
        let (status, body) = get_json(app().await, "/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, serde_json::json!({ "status": "ok", "indexedLedger": null }));
    }

    #[tokio::test]
    async fn creator_json_mirrors_the_frontend_type() {
        let (status, body) = get_json(app().await, "/api/creators/ana").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            serde_json::json!({
                "owner": "GANA",
                "handle": "ana",
                "price": "10000000",
                "tips": 0,
                "coffees": 0,
                "total": "0"
            })
        );
    }

    #[tokio::test]
    async fn unknown_creator_is_a_typed_404() {
        let (status, body) = get_json(app().await, "/api/creators/nobody").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "creator_not_found");
    }

    #[tokio::test]
    async fn tips_page_shape() {
        let (status, body) = get_json(app().await, "/api/creators/ana/tips?limit=5").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, serde_json::json!({ "tips": [], "nextCursor": null }));

        let (status, body) = get_json(app().await, "/api/creators/ana/tips?limit=abc").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_query");
    }
}
