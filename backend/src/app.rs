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
use crate::modules::goals::chain::RpcChain;
use crate::modules::goals::repository::SqliteGoalRepository;
use crate::modules::goals::service::{GoalService, Runtime};
use crate::modules::goals::trustless::HttpTwApi;
use crate::modules::rewards::acta::HttpActaApi;
use crate::modules::rewards::chain::RpcRewardsChain;
use crate::modules::rewards::repository::SqliteCredentialRepository;
use crate::modules::rewards::service::{self as rewards_service, RewardsService};
use crate::modules::tips::repository::SqliteTipRepository;
use crate::modules::tips::service::TipService;
use crate::modules::{creators, goals, rewards, tips};
use crate::rate_limit::RateLimiter;
use crate::stellar::ledger_of_cursor;

pub type Creators = CreatorService<SqliteCreatorRepository, SqliteTipRepository>;
pub type Tips = TipService<SqliteTipRepository>;
pub type Goals = GoalService<SqliteGoalRepository, SqliteCreatorRepository, HttpTwApi, RpcChain>;
pub type GoalsRuntime = Runtime<HttpTwApi, RpcChain>;
pub type Rewards =
    RewardsService<SqliteCredentialRepository, SqliteCreatorRepository, SqliteTipRepository, HttpActaApi, RpcRewardsChain>;
pub type RewardsRuntime = rewards_service::Runtime<HttpActaApi, RpcRewardsChain>;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub creators: Arc<Creators>,
    pub tips: Arc<Tips>,
    pub goals: Arc<Goals>,
    pub rewards: Arc<Rewards>,
    /// Shared by the goal endpoints that prepare a transaction.
    pub prepare_limit: Arc<RateLimiter>,
    /// For the endpoint that takes a signed transaction back and sends it.
    pub submit_limit: Arc<RateLimiter>,
    /// For claiming a supporter credential (ACTA writes and transactions).
    pub claim_limit: Arc<RateLimiter>,
    /// For reading exclusive content (a signature check, maybe an ACTA read).
    pub exclusive_limit: Arc<RateLimiter>,
    /// For reading where a wallet stands (maybe an RPC read).
    pub supporter_read_limit: Arc<RateLimiter>,
}

impl AppState {
    /// State with goals and rewards off (reads only).
    #[cfg(test)]
    pub fn new(pool: SqlitePool) -> Self {
        Self::with_runtimes(pool, None, None)
    }

    /// `goals` and `rewards`: `None` when off (see `config::GoalsSetting`
    /// and `config::RewardsSetting`).
    pub fn with_runtimes(pool: SqlitePool, goals: Option<GoalsRuntime>, rewards: Option<RewardsRuntime>) -> Self {
        let tips = TipService::new(SqliteTipRepository::new(pool.clone()));
        let creators = CreatorService::new(SqliteCreatorRepository::new(pool.clone()), tips.clone());
        let goals = GoalService::new(
            SqliteGoalRepository::new(pool.clone()),
            SqliteCreatorRepository::new(pool.clone()),
            goals,
        );
        let rewards = RewardsService::new(
            SqliteCredentialRepository::new(pool.clone()),
            SqliteCreatorRepository::new(pool.clone()),
            SqliteTipRepository::new(pool.clone()),
            rewards,
        );
        Self {
            pool,
            creators: Arc::new(creators),
            tips: Arc::new(tips),
            goals: Arc::new(goals),
            rewards: Arc::new(rewards),
            prepare_limit: Arc::new(RateLimiter::new(goals::routes::PREPARE_LIMIT_PER_MINUTE, 60)),
            submit_limit: Arc::new(RateLimiter::new(goals::routes::SUBMIT_LIMIT_PER_MINUTE, 60)),
            claim_limit: Arc::new(RateLimiter::new(rewards::routes::CLAIM_LIMIT_PER_MINUTE, 60)),
            exclusive_limit: Arc::new(RateLimiter::new(rewards::routes::EXCLUSIVE_LIMIT_PER_MINUTE, 60)),
            supporter_read_limit: Arc::new(RateLimiter::new(rewards::routes::SUPPORTER_READ_LIMIT_PER_MINUTE, 60)),
        }
    }
}

pub fn router(state: AppState, allowed_origins: Vec<HeaderValue>) -> Router {
    // GET for reads; PUT for the off-chain profile and rewards, which carry
    // the owner's signature; POST for goals (prepare transactions and take
    // them back signed), supporter claims and signed exclusive reads.
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins))
        .allow_methods([Method::GET, Method::PUT, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .route("/health", get(health))
        .merge(creators::routes::router())
        .merge(tips::routes::router())
        .merge(goals::routes::router())
        .merge(rewards::routes::router())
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
        app_with_owner("GANA").await
    }

    /// App with one creator, `ana`, registered by `owner`.
    async fn app_with_owner(owner: &str) -> Router {
        let pool = connect_in_memory().await;
        let mut conn = pool.acquire().await.expect("connection");
        let creator = NewCreator {
            owner: owner.into(),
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
                "total": "0",
                "displayName": null,
                "bio": null,
                "avatarUrl": null,
                "supporterThreshold": 3,
                "hasExclusive": false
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

    // ------------------------------------------------------------ profile

    use std::time::{SystemTime, UNIX_EPOCH};

    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use stellar_xdr::{AccountId, PublicKey, ScAddress, Uint256};

    use crate::modules::creators::profile::{
        signed_message, Profile, AVATAR_URL_MAX, BIO_MAX, DISPLAY_NAME_MAX, PROFILE_BODY_MAX,
    };
    use crate::stellar::sep53_hash;

    /// A test wallet: deterministic ed25519 key and its `G...` address.
    struct TestWallet {
        key: Ed25519KeyPair,
        address: String,
    }

    impl TestWallet {
        fn new(seed: u8) -> Self {
            let key = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).expect("ed25519 seed");
            let public: [u8; 32] = key.public_key().as_ref().try_into().expect("32-byte key");
            let address = ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(public)))).to_string();
            Self { key, address }
        }

        /// Signs like a SEP-53 wallet (`signMessage` in Freighter): ed25519
        /// over SHA256("Stellar Signed Message:\n" || message), base64.
        fn sign(&self, message: &str) -> String {
            BASE64.encode(self.key.sign(&sep53_hash(message)).as_ref())
        }
    }

    fn now() -> i64 {
        i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH).expect("clock").as_secs()).expect("i64")
    }

    fn ana_profile() -> Profile {
        Profile {
            display_name: Some("Ana".into()),
            bio: Some("Café y código.\nDesde San José.".into()),
            avatar_url: Some("https://cdn.example/ana.png".into()),
        }
    }

    /// Body for `profile` signed by `signer` at `timestamp`.
    fn signed_body(signer: &TestWallet, profile: &Profile, timestamp: i64) -> serde_json::Value {
        let signature = signer.sign(&signed_message("ana", profile, timestamp));
        serde_json::json!({
            "displayName": profile.display_name,
            "bio": profile.bio,
            "avatarUrl": profile.avatar_url,
            "timestamp": timestamp,
            "signature": signature,
        })
    }

    async fn put_profile(app: Router, handle: &str, body: &serde_json::Value) -> (StatusCode, serde_json::Value) {
        let request = Request::put(format!("/api/creators/{handle}/profile"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    #[tokio::test]
    async fn owner_signature_saves_the_profile() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &signed_body(&owner, &ana_profile(), now())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["displayName"], "Ana");
        assert_eq!(body["avatarUrl"], "https://cdn.example/ana.png");

        let (status, body) = get_json(app, "/api/creators/ana").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["owner"], owner.address.as_str());
        assert_eq!(body["displayName"], "Ana");
        assert_eq!(body["bio"], "Café y código.\nDesde San José.");
    }

    #[tokio::test]
    async fn signature_is_over_the_trimmed_fields() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;
        let ts = now();
        let profile = Profile {
            display_name: Some("Ana".into()),
            ..Profile::default()
        };
        let signature = owner.sign(&signed_message("ana", &profile, ts));
        let body = serde_json::json!({
            "displayName": "  Ana  ",
            "bio": "   ",
            "timestamp": ts,
            "signature": signature,
        });
        let (status, body) = put_profile(app, "ana", &body).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["displayName"], "Ana");
        assert_eq!(body["bio"], serde_json::Value::Null);
        assert_eq!(body["avatarUrl"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn another_wallet_cannot_edit_the_profile() {
        let owner = TestWallet::new(1);
        let intruder = TestWallet::new(2);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &signed_body(&intruder, &ana_profile(), now())).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_signature");

        // The owner's signature with a field changed after signing.
        let mut tampered = signed_body(&owner, &ana_profile(), now());
        tampered["displayName"] = "Mallory".into();
        let (status, body) = put_profile(app.clone(), "ana", &tampered).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_signature");

        let mut garbage = signed_body(&owner, &ana_profile(), now());
        garbage["signature"] = "not-a-signature".into();
        let (status, body) = put_profile(app.clone(), "ana", &garbage).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_signature");

        let (_, body) = get_json(app, "/api/creators/ana").await;
        assert_eq!(body["displayName"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn expired_and_replayed_signatures_are_rejected() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &signed_body(&owner, &ana_profile(), now() - 600)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");
        let (status, body) = put_profile(app.clone(), "ana", &signed_body(&owner, &ana_profile(), now() + 600)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");

        let ts = now();
        let request = signed_body(&owner, &ana_profile(), ts);
        let (status, _) = put_profile(app.clone(), "ana", &request).await;
        assert_eq!(status, StatusCode::OK);
        // The same signed request again, inside the window: a replay.
        let (status, body) = put_profile(app.clone(), "ana", &request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");
        // An older (but still fresh) update signed earlier cannot overwrite it.
        let older = Profile::default();
        let (status, body) = put_profile(app, "ana", &signed_body(&owner, &older, ts - 10)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");
    }

    #[tokio::test]
    async fn invalid_profiles_and_unknown_creators() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let mut long_name = signed_body(&owner, &ana_profile(), now());
        long_name["displayName"] = "a".repeat(51).into();
        let (status, body) = put_profile(app.clone(), "ana", &long_name).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_profile");

        let mut http_avatar = signed_body(&owner, &ana_profile(), now());
        http_avatar["avatarUrl"] = "http://cdn.example/ana.png".into();
        let (status, body) = put_profile(app.clone(), "ana", &http_avatar).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_profile");

        // Malformed JSON and unknown fields get the same JSON error shape.
        let (status, body) = put_profile(app.clone(), "ana", &serde_json::json!({ "displayName": "Ana" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_profile");
        let mut extra = signed_body(&owner, &ana_profile(), now());
        extra["owner"] = "GSOMEONE".into();
        let (status, body) = put_profile(app.clone(), "ana", &extra).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_profile");

        let (status, body) = put_profile(app, "nobody", &signed_body(&owner, &ana_profile(), now())).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "creator_not_found");
    }

    #[tokio::test]
    async fn signatures_dated_too_far_ahead_are_rejected() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &signed_body(&owner, &ana_profile(), now() + 120)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");

        let (status, body) = put_profile(app, "ana", &signed_body(&owner, &ana_profile(), now() + 30)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    #[tokio::test]
    async fn names_that_pass_for_a_handle_are_rejected() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        for name in ["@ana", "ana\u{202E}"] {
            // Correctly signed: the field check rejects it, not the signature.
            let profile = Profile {
                display_name: Some(name.into()),
                ..Profile::default()
            };
            let (status, body) = put_profile(app.clone(), "ana", &signed_body(&owner, &profile, now())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}");
            assert_eq!(body["error"], "invalid_profile", "{name:?}");
        }
    }

    #[tokio::test]
    async fn oversized_profile_body_is_a_typed_413() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let mut body = signed_body(&owner, &ana_profile(), now());
        body["bio"] = "x".repeat(PROFILE_BODY_MAX).into();
        let (status, body) = put_profile(app.clone(), "ana", &body).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(body["error"], "payload_too_large");

        // The largest valid profile, every character `\u`-escaped, still fits.
        let ts = now();
        let profile = Profile {
            display_name: Some("\u{1F600}".repeat(DISPLAY_NAME_MAX)),
            bio: Some("\u{1F600}".repeat(BIO_MAX)),
            avatar_url: Some(format!("https://cdn.example/{}", "a".repeat(AVATAR_URL_MAX - 20))),
        };
        let escaped = |s: &str| s.encode_utf16().map(|u| format!("\\u{u:04x}")).collect::<String>();
        let json = format!(
            r#"{{"displayName":"{}","bio":"{}","avatarUrl":"{}","timestamp":{ts},"signature":"{}"}}"#,
            escaped(profile.display_name.as_deref().unwrap_or_default()),
            escaped(profile.bio.as_deref().unwrap_or_default()),
            profile.avatar_url.as_deref().unwrap_or_default(),
            owner.sign(&signed_message("ana", &profile, ts)),
        );
        assert!(json.len() < PROFILE_BODY_MAX, "{} bytes", json.len());
        let request = Request::put("/api/creators/ana/profile")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    // -------------------------------------------------------------- goals

    async fn post_json(app: Router, uri: &str, body: &serde_json::Value) -> (StatusCode, serde_json::Value) {
        let request = Request::post(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    #[tokio::test]
    async fn goal_reads_work_with_goals_off() {
        let (status, body) = get_json(app().await, "/api/creators/ana/goal").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "goal_not_found");

        let (status, body) = get_json(app().await, "/api/creators/nobody/goal").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "creator_not_found");

        let (status, body) = get_json(app().await, "/api/goals/abc").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "goal_not_found");
    }

    #[tokio::test]
    async fn goal_writes_answer_503_when_goals_are_off() {
        let goal = serde_json::json!({
            "title": "Cámara", "description": "Review", "target": "500000000", "deadline": now() + 3600
        });
        let (status, body) = post_json(app().await, "/api/creators/ana/goal", &goal).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "goals_unavailable");

        let contribute = serde_json::json!({ "contributor": "GANA", "amount": "100000" });
        let (status, body) = post_json(app().await, "/api/goals/1/contribute", &contribute).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "goals_unavailable");

        let (status, body) = post_json(app().await, "/api/goal-transactions/abc", &serde_json::json!({ "signedXdr": "x" })).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "goals_unavailable");
    }

    /// A POST from the client at `ip` (its socket's address).
    fn post_from(uri: &str, ip: [u8; 4], body: &serde_json::Value) -> Request<Body> {
        Request::post(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((ip, 4000))))
            .body(Body::from(body.to_string()))
            .expect("request")
    }

    /// M6: prepare requests are limited per client; the 429 carries the
    /// usual error body and Retry-After.
    #[tokio::test]
    async fn prepare_requests_are_rate_limited_per_client() {
        let app = app().await;
        let contribute = serde_json::json!({ "contributor": "GANA", "amount": "100000" });
        let post = |ip: [u8; 4]| post_from("/api/goals/1/contribute", ip, &contribute);
        for _ in 0..goals::routes::PREPARE_LIMIT_PER_MINUTE {
            let response = app.clone().oneshot(post([203, 0, 113, 7])).await.expect("response");
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "under the limit: goals are off");
        }
        let response = app.clone().oneshot(post([203, 0, 113, 7])).await.expect("response");
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let retry_after: u64 = response.headers()[header::RETRY_AFTER]
            .to_str()
            .expect("ascii")
            .parse()
            .expect("seconds");
        assert!((1..=60).contains(&retry_after), "{retry_after}");
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(body["error"], "rate_limited");
        assert!(body["message"].as_str().is_some_and(|m| m.contains("try again")), "{body}");

        // Another client is not affected; reads are never limited.
        let response = app.clone().oneshot(post([198, 51, 100, 1])).await.expect("response");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let (status, _) = get_json(app, "/api/creators/ana/goal").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    /// Sending signed transactions has its own limit per client: each one
    /// may call Trustless Work and holds the goals lock while it confirms.
    #[tokio::test]
    async fn signed_transactions_are_rate_limited_per_client() {
        let app = app().await;
        let signed = serde_json::json!({ "signedXdr": "x" });
        let post = |ip: [u8; 4]| post_from("/api/goal-transactions/abc", ip, &signed);
        for _ in 0..goals::routes::SUBMIT_LIMIT_PER_MINUTE {
            let response = app.clone().oneshot(post([203, 0, 113, 7])).await.expect("response");
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "under the limit: goals are off");
        }
        let response = app.clone().oneshot(post([203, 0, 113, 7])).await.expect("response");
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(body["error"], "rate_limited");
        // The prepare limit is a separate budget, and other clients are not affected.
        let contribute = serde_json::json!({ "contributor": "GANA", "amount": "100000" });
        let response = app
            .clone()
            .oneshot(post_from("/api/goals/1/contribute", [203, 0, 113, 7], &contribute))
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let response = app.oneshot(post([198, 51, 100, 1])).await.expect("response");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn malformed_goal_bodies_are_typed_400s() {
        let (status, body) = post_json(app().await, "/api/creators/ana/goal", &serde_json::json!({ "title": 1 })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_goal");

        let (status, body) = post_json(app().await, "/api/goal-transactions/abc", &serde_json::json!({ "xdr": "x" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_transaction");
    }

    // ------------------------------------------------------------ rewards

    use crate::modules::creators::rewards::{signed_message as rewards_message, Rewards};
    use crate::modules::rewards::model::access_message;

    impl TestWallet {
        /// Signs like a Cavos account: ed25519 over the prefixed bytes.
        fn sign_cavos(&self, message: &str) -> String {
            BASE64.encode(self.key.sign(&crate::stellar::cavos_message_bytes(message)).as_ref())
        }
    }

    async fn put_rewards(app: Router, owner: &TestWallet, rewards: &Rewards) -> (StatusCode, serde_json::Value) {
        let ts = now();
        let body = serde_json::json!({
            "threshold": rewards.threshold,
            "exclusiveText": rewards.exclusive_text,
            "exclusiveUrl": rewards.exclusive_url,
            "ts": ts,
            "signature": owner.sign(&rewards_message("ana", rewards, ts)),
        });
        let request = Request::put("/api/creators/ana/rewards")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    fn vip() -> Rewards {
        Rewards {
            threshold: 5,
            exclusive_text: Some("Gracias".into()),
            exclusive_url: Some("https://x.example/vip".into()),
        }
    }

    // ----------------------------------------------- Cavos-signed owner edits

    /// Profile body signed by `signer` the Cavos way and tagged `scheme: "cavos"`.
    fn cavos_profile_body(signer: &TestWallet, handle: &str, profile: &Profile, timestamp: i64) -> serde_json::Value {
        let mut body = signed_body(signer, profile, timestamp);
        body["scheme"] = "cavos".into();
        body["signature"] = signer.sign_cavos(&signed_message(handle, profile, timestamp)).into();
        body
    }

    #[tokio::test]
    async fn cavos_owner_signature_saves_the_profile() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &cavos_profile_body(&owner, "ana", &ana_profile(), now())).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["displayName"], "Ana");

        let (_, body) = get_json(app, "/api/creators/ana").await;
        assert_eq!(body["bio"], "Café y código.\nDesde San José.");
    }

    #[tokio::test]
    async fn cavos_profile_signatures_that_do_not_prove_ownership_are_rejected() {
        let owner = TestWallet::new(1);
        let intruder = TestWallet::new(2);
        let app = app_with_owner(&owner.address).await;
        let ts = now();

        let rejected = |label: &'static str, status: StatusCode, body: serde_json::Value| {
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{label}: {body}");
            assert_eq!(body["error"], "invalid_signature", "{label}");
        };

        // Another wallet signing for the owner's page.
        let (status, body) = put_profile(app.clone(), "ana", &cavos_profile_body(&intruder, "ana", &ana_profile(), ts)).await;
        rejected("other wallet", status, body);

        // The owner's signature of another handle's message.
        let (status, body) = put_profile(app.clone(), "ana", &cavos_profile_body(&owner, "bob", &ana_profile(), ts)).await;
        rejected("other handle", status, body);

        // A field changed after signing.
        let mut tampered = cavos_profile_body(&owner, "ana", &ana_profile(), ts);
        tampered["displayName"] = "Mallory".into();
        let (status, body) = put_profile(app.clone(), "ana", &tampered).await;
        rejected("tampered", status, body);

        // A Cavos signature tagged as SEP-53 (or left untagged, which means SEP-53), and the reverse.
        let mut tagged_sep53 = cavos_profile_body(&owner, "ana", &ana_profile(), ts);
        tagged_sep53["scheme"] = "sep53".into();
        let (status, body) = put_profile(app.clone(), "ana", &tagged_sep53).await;
        rejected("cavos signature as sep53", status, body);
        let mut untagged = cavos_profile_body(&owner, "ana", &ana_profile(), ts);
        untagged.as_object_mut().expect("object").remove("scheme");
        let (status, body) = put_profile(app.clone(), "ana", &untagged).await;
        rejected("cavos signature without scheme", status, body);
        let mut sep53_as_cavos = signed_body(&owner, &ana_profile(), ts);
        sep53_as_cavos["scheme"] = "cavos".into();
        let (status, body) = put_profile(app.clone(), "ana", &sep53_as_cavos).await;
        rejected("sep53 signature as cavos", status, body);

        // Nothing was saved.
        let (_, body) = get_json(app, "/api/creators/ana").await;
        assert_eq!(body["displayName"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn cavos_profile_signatures_expire_and_cannot_be_replayed() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_profile(app.clone(), "ana", &cavos_profile_body(&owner, "ana", &ana_profile(), now() - 600)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");

        let request = cavos_profile_body(&owner, "ana", &ana_profile(), now());
        let (status, _) = put_profile(app.clone(), "ana", &request).await;
        assert_eq!(status, StatusCode::OK);
        let (status, body) = put_profile(app, "ana", &request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "stale_signature");
    }

    #[tokio::test]
    async fn an_unknown_signature_scheme_is_a_typed_400() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;
        let mut body = cavos_profile_body(&owner, "ana", &ana_profile(), now());
        body["scheme"] = "passkey".into();
        let (status, body) = put_profile(app, "ana", &body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_profile");
    }

    /// `PUT` rewards signed with `sign` at the current time and tagged `scheme` (none: left out of the body).
    async fn put_rewards_signed(
        app: Router,
        owner: &TestWallet,
        rewards: &Rewards,
        scheme: Option<&str>,
        sign: fn(&TestWallet, &str) -> String,
    ) -> (StatusCode, serde_json::Value) {
        put_rewards_signed_at(app, owner, rewards, scheme, sign, now()).await
    }

    /// Like [`put_rewards_signed`], with the signed timestamp `ts` chosen by the caller.
    async fn put_rewards_signed_at(
        app: Router,
        owner: &TestWallet,
        rewards: &Rewards,
        scheme: Option<&str>,
        sign: fn(&TestWallet, &str) -> String,
        ts: i64,
    ) -> (StatusCode, serde_json::Value) {
        let mut body = serde_json::json!({
            "threshold": rewards.threshold,
            "exclusiveText": rewards.exclusive_text,
            "exclusiveUrl": rewards.exclusive_url,
            "ts": ts,
            "signature": sign(owner, &rewards_message("ana", rewards, ts)),
        });
        if let Some(scheme) = scheme {
            body["scheme"] = scheme.into();
        }
        let request = Request::put("/api/creators/ana/rewards")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("request");
        let response = app.oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    #[tokio::test]
    async fn cavos_owner_saves_rewards_and_other_schemes_do_not_cross() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = put_rewards_signed(app.clone(), &owner, &vip(), Some("cavos"), TestWallet::sign_cavos).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, serde_json::json!({ "supporterThreshold": 5, "hasExclusive": true }));

        // Another wallet's Cavos signature, and a Cavos signature tagged SEP-53 or untagged.
        for (signer, scheme) in [(&TestWallet::new(2), Some("cavos")), (&owner, Some("sep53")), (&owner, None)] {
            let (status, body) = put_rewards_signed(app.clone(), signer, &vip(), scheme, TestWallet::sign_cavos).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{scheme:?}: {body}");
            assert_eq!(body["error"], "invalid_signature");
        }
    }

    #[tokio::test]
    async fn an_unknown_signature_scheme_on_rewards_is_a_typed_400() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;
        let (status, body) = put_rewards_signed(app, &owner, &vip(), Some("passkey"), TestWallet::sign_cavos).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(body["error"], "invalid_rewards");
    }

    #[tokio::test]
    async fn cavos_rewards_signatures_expire_and_cannot_be_replayed() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;
        let owner_ref = &owner;
        let put = |app: Router, ts: i64| async move {
            put_rewards_signed_at(app, owner_ref, &vip(), Some("cavos"), TestWallet::sign_cavos, ts).await
        };

        // Signed outside the freshness window: rejected before it is saved.
        let (status, body) = put(app.clone(), now() - 600).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
        assert_eq!(body["error"], "stale_signature");

        // The same signed request twice: the second one is a replay.
        let ts = now();
        let (status, body) = put(app.clone(), ts).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = put(app, ts).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
        assert_eq!(body["error"], "stale_signature");
    }

    #[tokio::test]
    async fn owner_saves_rewards_and_the_creator_json_never_shows_the_content() {
        let owner = TestWallet::new(1);
        let app = app_with_owner(&owner.address).await;
        let (status, body) = put_rewards(app.clone(), &owner, &vip()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, serde_json::json!({ "supporterThreshold": 5, "hasExclusive": true }));

        let (_, creator) = get_json(app.clone(), "/api/creators/ana").await;
        assert_eq!((creator["supporterThreshold"].clone(), creator["hasExclusive"].clone()), (5.into(), true.into()));
        let text = creator.to_string();
        assert!(!text.contains("Gracias") && !text.contains("x.example"), "{text}");

        let (status, body) = put_rewards(app, &TestWallet::new(2), &vip()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_signature");
    }

    #[tokio::test]
    async fn supporter_routes_with_rewards_off() {
        let owner = TestWallet::new(1);
        let fan = TestWallet::new(5);
        let app = app_with_owner(&owner.address).await;

        let (status, body) = get_json(app.clone(), &format!("/api/creators/ana/supporter?wallet={}", fan.address)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, serde_json::json!({ "threshold": 3, "tips": 0, "eligible": false, "credential": null }));
        for uri in ["/api/creators/ana/supporter", "/api/creators/ana/supporter?wallet=nope"] {
            let (status, body) = get_json(app.clone(), uri).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
            assert_eq!(body["error"], "invalid_wallet", "{uri}");
        }

        // Config missing: claiming is a typed 503.
        let (status, body) = post_json(app.clone(), "/api/creators/ana/supporter", &serde_json::json!({ "wallet": fan.address })).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["error"], "rewards_unavailable");
        let (status, body) = post_json(app.clone(), "/api/creators/ana/supporter", &serde_json::json!({ "wallet": "nope" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], "invalid_wallet");
        let (status, body) = post_json(app, "/api/creators/nobody/supporter", &serde_json::json!({ "wallet": fan.address })).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"], "creator_not_found");
    }

    #[tokio::test]
    async fn claims_are_rate_limited_per_client() {
        let app = app().await;
        let fan = TestWallet::new(5);
        let body = serde_json::json!({ "wallet": fan.address });
        for _ in 0..rewards::routes::CLAIM_LIMIT_PER_MINUTE {
            let response = app.clone().oneshot(post_from("/api/creators/ana/supporter", [203, 0, 113, 7], &body)).await.expect("response");
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        }
        let response = app.clone().oneshot(post_from("/api/creators/ana/supporter", [203, 0, 113, 7], &body)).await.expect("response");
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        let response = app.oneshot(post_from("/api/creators/ana/supporter", [198, 51, 100, 1], &body)).await.expect("response");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn supporter_reads_are_rate_limited_per_client() {
        let app = app().await;
        let fan = TestWallet::new(5);
        let uri = format!("/api/creators/ana/supporter?wallet={}", fan.address);
        let get_from = |ip: [u8; 4]| {
            Request::get(uri.as_str())
                .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((ip, 4000))))
                .body(Body::empty())
                .expect("request")
        };
        for _ in 0..rewards::routes::SUPPORTER_READ_LIMIT_PER_MINUTE {
            let response = app.clone().oneshot(get_from([203, 0, 113, 7])).await.expect("response");
            assert_eq!(response.status(), StatusCode::OK);
        }
        let response = app.clone().oneshot(get_from([203, 0, 113, 7])).await.expect("response");
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(response.headers().contains_key(header::RETRY_AFTER));
        let response = app.oneshot(get_from([198, 51, 100, 1])).await.expect("response");
        assert_eq!(response.status(), StatusCode::OK, "other clients are not affected");
    }

    #[tokio::test]
    async fn exclusive_content_is_the_owners_and_never_cached() {
        let owner = TestWallet::new(1);
        let fan = TestWallet::new(5);
        let app = app_with_owner(&owner.address).await;
        let (status, _) = put_rewards(app.clone(), &owner, &vip()).await;
        assert_eq!(status, StatusCode::OK);

        let ts = now();
        let request = |wallet: &TestWallet, scheme: &str, signature: String| {
            Request::post("/api/creators/ana/exclusive")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "wallet": wallet.address, "ts": ts, "scheme": scheme, "signature": signature }).to_string(),
                ))
                .expect("request")
        };
        let message = |wallet: &TestWallet| access_message("ana", &wallet.address, ts);

        for (scheme, signature) in [("sep53", owner.sign(&message(&owner))), ("cavos", owner.sign_cavos(&message(&owner)))] {
            let response = app.clone().oneshot(request(&owner, scheme, signature)).await.expect("response");
            assert_eq!(response.status(), StatusCode::OK, "{scheme}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
            let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            assert_eq!(body, serde_json::json!({ "text": "Gracias", "url": "https://x.example/vip" }));
        }

        let response = app.clone().oneshot(request(&fan, "sep53", fan.sign(&message(&fan)))).await.expect("response");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.expect("body");
        let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(body["error"], "no_credential");

        // The owner's address with a signature from someone else.
        let response = app.oneshot(request(&owner, "sep53", fan.sign(&message(&owner)))).await.expect("response");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn cors_preflight_allows_post() {
        let request = Request::options("/api/goals/1/contribute")
            .header(header::ORIGIN, "http://localhost:5173")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
            .body(Body::empty())
            .expect("request");
        let response = app().await.oneshot(request).await.expect("response");
        assert!(response.status().is_success(), "{}", response.status());
        let methods = response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS].to_str().expect("ascii");
        assert!(methods.contains("POST"), "{methods}");
    }

    #[tokio::test]
    async fn cors_preflight_allows_put() {
        let request = Request::options("/api/creators/ana/profile")
            .header(header::ORIGIN, "http://localhost:5173")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PUT")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
            .body(Body::empty())
            .expect("request");
        let response = app().await.oneshot(request).await.expect("response");
        assert!(response.status().is_success(), "{}", response.status());
        let methods = response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS].to_str().expect("ascii");
        assert!(methods.contains("PUT"), "{methods}");
    }

    #[tokio::test]
    async fn creator_svg_card_returns_svg_headers_and_404_when_missing() {
        let app = app().await;
        let response = app
            .clone()
            .oneshot(
                Request::get("/api/creators/ana/card.svg?accent=roast&banner=mist&wall=1&lang=en")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml; charset=utf-8");
        assert_eq!(response.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(response.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("csp")
            .contains("default-src 'none'"));
        let bytes = to_bytes(response.into_body(), 128 * 1024).await.expect("body");
        let svg = String::from_utf8(bytes.to_vec()).expect("utf8");
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        assert!(svg.contains("@ana"));
        assert!(svg.contains("#8a5636"), "roast accent");
        assert!(svg.contains("#efede8"), "mist banner");

        let missing = app
            .clone()
            .oneshot(Request::get("/api/creators/nobody/card.svg").body(Body::empty()).expect("request"))
            .await
            .expect("response");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let button = app
            .clone()
            .oneshot(
                Request::get("/api/creators/ana/button.svg?coffees=3&accent=roast&lang=es")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(button.status(), StatusCode::OK);
        assert_eq!(button.headers()[header::CONTENT_TYPE], "image/svg+xml; charset=utf-8");
        assert_eq!(button.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        let b_bytes = to_bytes(button.into_body(), 64 * 1024).await.expect("body");
        let b_svg = String::from_utf8(b_bytes.to_vec()).expect("utf8");
        assert!(b_svg.contains("3 cafecitos · 3 USDC"), "{b_svg}");

        let missing_btn = app
            .oneshot(Request::get("/api/creators/nobody/button.svg?coffees=3").body(Body::empty()).expect("request"))
            .await
            .expect("response");
        assert_eq!(missing_btn.status(), StatusCode::NOT_FOUND);
    }
}
