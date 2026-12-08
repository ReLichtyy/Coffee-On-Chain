//! Client of the Trustless Work REST API v1, single-release escrows.
//!
//! Endpoints and bodies follow the live OpenAPI spec
//! (https://dev.api.trustlesswork.com/docs-json) and the docs at
//! https://docs.trustlesswork.com/trustless-work/api-rest/introduction. Every
//! write endpoint returns `{ "unsignedTransaction": "<xdr>" }`; the right role
//! signs it and `/helper/send-transaction` submits it.
//!
//! The API key goes only in the `x-api-key` header of these requests: it never
//! reaches the browser and is never logged.

use std::future::Future;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{HeaderValue, ACCEPT, CONTENT_TYPE};
use hyper::{Method, Request};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use rustls_platform_verifier::ConfigVerifierExt;
use serde_json::{json, Value};
use thiserror::Error;

use super::model::usdc_number;
use crate::config::Secret;

/// `/helper/send-transaction` waits for the network, so allow for a few ledgers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
/// Largest response body read (escrow JSON plus an XDR is a few KB).
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// Longest error message kept from a Trustless Work response.
const MAX_MESSAGE_CHARS: usize = 300;
/// Single-release escrows of goals have one milestone, index 0.
const MILESTONE: &str = "0";

#[derive(Debug, Error)]
pub enum TwError {
    /// Trustless Work answered with an error (bad request, contract error...).
    #[error("rejected the request ({status}): {message}")]
    Rejected { status: u16, message: String },
    /// Network failure, timeout or TLS error.
    #[error("could not be reached: {0}")]
    Transport(String),
    /// A success response without the expected fields.
    #[error("unexpected response: {0}")]
    Unexpected(String),
}

/// The one call the goals module needs from Trustless Work: POST a JSON body,
/// get JSON back. Behind a trait so tests can replace it.
pub trait TwApi: Send + Sync {
    fn post(&self, path: &str, body: Value) -> impl Future<Output = Result<Value, TwError>> + Send;
}

/// HTTPS client of the real API.
pub struct HttpTwApi {
    base_url: String,
    api_key: HeaderValue,
    client: Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl HttpTwApi {
    /// `base_url` without a trailing slash, e.g. `https://dev.api.trustlesswork.com`.
    pub fn new(base_url: &str, api_key: &Secret) -> Result<Self, TwError> {
        let mut api_key = HeaderValue::from_str(api_key.expose())
            .map_err(|_| TwError::Transport("TW_API_KEY is not a valid header value".into()))?;
        api_key.set_sensitive(true);
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(rustls::ClientConfig::with_platform_verifier())
            .https_only()
            .enable_http1()
            .build();
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            client: Client::builder(TokioExecutor::new()).build(https),
        })
    }

    async fn send(&self, path: &str, body: &Value) -> Result<(u16, Bytes), TwError> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("{}{path}", self.base_url))
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .header("x-api-key", self.api_key.clone())
            .body(Full::new(Bytes::from(body.to_string())))
            .map_err(|e| TwError::Transport(format!("could not build the request: {e}")))?;
        let response = self
            .client
            .request(request)
            .await
            .map_err(|e| TwError::Transport(e.to_string()))?;
        let status = response.status().as_u16();
        let bytes = Limited::new(response.into_body(), MAX_RESPONSE_BYTES)
            .collect()
            .await
            .map_err(|e| TwError::Transport(format!("could not read the response: {e}")))?
            .to_bytes();
        Ok((status, bytes))
    }
}

impl TwApi for HttpTwApi {
    async fn post(&self, path: &str, body: Value) -> Result<Value, TwError> {
        let (status, bytes) = tokio::time::timeout(REQUEST_TIMEOUT, self.send(path, &body))
            .await
            .map_err(|_| TwError::Transport(format!("{path} timed out after {}s", REQUEST_TIMEOUT.as_secs())))??;
        let json: Option<Value> = serde_json::from_slice(&bytes).ok();
        if !(200..300).contains(&status) {
            let message = json
                .as_ref()
                .and_then(error_message)
                .unwrap_or_else(|| truncate(&String::from_utf8_lossy(&bytes)));
            return Err(TwError::Rejected { status, message });
        }
        json.ok_or_else(|| TwError::Unexpected(format!("{path} did not return JSON")))
    }
}

/// Error text of a Trustless Work error body: `{ "message": "..." }` (their
/// documented shape) or `{ "message": ["...", "..."] }` (validation errors).
fn error_message(body: &Value) -> Option<String> {
    match body.get("message")? {
        Value::String(s) => Some(truncate(s)),
        Value::Array(items) => {
            let parts: Vec<&str> = items.iter().filter_map(Value::as_str).collect();
            (!parts.is_empty()).then(|| truncate(&parts.join("; ")))
        }
        _ => None,
    }
}

fn truncate(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= MAX_MESSAGE_CHARS {
        return s.to_string();
    }
    let mut out: String = s.chars().take(MAX_MESSAGE_CHARS).collect();
    out.push('…');
    out
}

/// A `status: "FAILED"` body is an error even with a 2xx status.
fn check_status(body: &Value) -> Result<(), TwError> {
    if body.get("status").and_then(Value::as_str) == Some("FAILED") {
        return Err(TwError::Rejected {
            status: 200,
            message: error_message(body).unwrap_or_else(|| "status FAILED".into()),
        });
    }
    Ok(())
}

fn unsigned_transaction(path: &str, body: &Value) -> Result<String, TwError> {
    check_status(body)?;
    body.get("unsignedTransaction")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| TwError::Unexpected(format!("{path} returned no unsignedTransaction")))
}

fn amount(units: i128) -> Result<Value, TwError> {
    usdc_number(units)
        .map(Value::Number)
        .ok_or_else(|| TwError::Unexpected(format!("amount {units} cannot be sent as an exact USDC number")))
}

async fn unsigned<A: TwApi>(api: &A, path: &str, body: Value) -> Result<String, TwError> {
    let response = api.post(path, body).await?;
    unsigned_transaction(path, &response)
}

/// Escrow of one goal, as `POST /deployer/single-release` takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscrowSpec<'a> {
    /// Account that signs the deploy (the creator).
    pub signer: &'a str,
    pub engagement_id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Service provider and receiver.
    pub creator: &'a str,
    /// Approver, release signer and platform address.
    pub platform: &'a str,
    pub dispute_resolver: &'a str,
    pub amount: i128,
    pub usdc_issuer: &'a str,
}

/// `POST /deployer/single-release`.
pub async fn deploy<A: TwApi>(api: &A, spec: &EscrowSpec<'_>) -> Result<String, TwError> {
    let body = json!({
        "signer": spec.signer,
        "engagementId": spec.engagement_id,
        "title": spec.title,
        "description": spec.description,
        "roles": {
            "approver": spec.platform,
            "serviceProvider": spec.creator,
            "platformAddress": spec.platform,
            "releaseSigner": spec.platform,
            "disputeResolver": spec.dispute_resolver,
            "receiver": spec.creator,
        },
        "amount": amount(spec.amount)?,
        // No platform commission; Trustless Work's own protocol fee still applies.
        "platformFee": 0,
        "milestones": [{ "description": spec.description }],
        // The issuer (G...), not the SAC: the API resolves the token contract.
        "trustline": { "address": spec.usdc_issuer, "symbol": "USDC" },
    });
    unsigned(api, "/deployer/single-release", body).await
}

/// `POST /escrow/single-release/fund-escrow`, signed by the contributor.
pub async fn fund<A: TwApi>(api: &A, escrow: &str, signer: &str, units: i128) -> Result<String, TwError> {
    let body = json!({ "contractId": escrow, "signer": signer, "amount": amount(units)? });
    unsigned(api, "/escrow/single-release/fund-escrow", body).await
}

/// `POST /escrow/single-release/change-milestone-status`, signed by the
/// service provider (the creator).
pub async fn mark_completed<A: TwApi>(
    api: &A,
    escrow: &str,
    service_provider: &str,
    evidence: &str,
) -> Result<String, TwError> {
    let body = json!({
        "contractId": escrow,
        "milestoneIndex": MILESTONE,
        "newStatus": "completed",
        "newEvidence": evidence,
        "serviceProvider": service_provider,
    });
    unsigned(api, "/escrow/single-release/change-milestone-status", body).await
}

/// `POST /escrow/single-release/approve-milestone`, signed by the approver.
pub async fn approve<A: TwApi>(api: &A, escrow: &str, approver: &str) -> Result<String, TwError> {
    let body = json!({ "contractId": escrow, "milestoneIndex": MILESTONE, "approver": approver });
    unsigned(api, "/escrow/single-release/approve-milestone", body).await
}

/// `POST /escrow/single-release/release-funds`, signed by the release signer.
pub async fn release<A: TwApi>(api: &A, escrow: &str, release_signer: &str) -> Result<String, TwError> {
    let body = json!({ "contractId": escrow, "releaseSigner": release_signer });
    unsigned(api, "/escrow/single-release/release-funds", body).await
}

/// `POST /escrow/single-release/dispute-escrow`, signed by any role except
/// the dispute resolver.
pub async fn dispute<A: TwApi>(api: &A, escrow: &str, signer: &str) -> Result<String, TwError> {
    let body = json!({ "contractId": escrow, "signer": signer });
    unsigned(api, "/escrow/single-release/dispute-escrow", body).await
}

/// `POST /escrow/single-release/resolve-dispute`, signed by the dispute
/// resolver. `distributions` must add up to the escrow's whole balance.
pub async fn resolve<A: TwApi>(
    api: &A,
    escrow: &str,
    dispute_resolver: &str,
    distributions: &[(String, i128)],
) -> Result<String, TwError> {
    let distributions = distributions
        .iter()
        .map(|(address, units)| Ok(json!({ "address": address, "amount": amount(*units)? })))
        .collect::<Result<Vec<Value>, TwError>>()?;
    let body = json!({
        "contractId": escrow,
        "disputeResolver": dispute_resolver,
        "distributions": distributions,
    });
    unsigned(api, "/escrow/single-release/resolve-dispute", body).await
}

/// `POST /helper/send-transaction`. Returns the `contractId` Trustless Work
/// reports (set for deploys).
pub async fn send_transaction<A: TwApi>(api: &A, signed_xdr: &str) -> Result<Option<String>, TwError> {
    let response = api.post("/helper/send-transaction", json!({ "signedXdr": signed_xdr })).await?;
    check_status(&response)?;
    Ok(response.get("contractId").and_then(Value::as_str).map(str::to_string))
}

#[cfg(test)]
pub mod mock {
    //! In-memory stand-in for the API: records every call and answers with
    //! queued responses (or a default per path).

    use std::collections::VecDeque;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct MockTw {
        pub calls: Mutex<Vec<(String, Value)>>,
        /// Responses served in order, before falling back to `default_for`.
        pub queue: Mutex<VecDeque<Result<Value, TwError>>>,
    }

    impl MockTw {
        pub fn push(&self, response: Result<Value, TwError>) {
            self.queue.lock().expect("lock").push_back(response);
        }

        pub fn calls_to(&self, path: &str) -> Vec<Value> {
            self.calls
                .lock()
                .expect("lock")
                .iter()
                .filter(|(p, _)| p == path)
                .map(|(_, body)| body.clone())
                .collect()
        }

        pub fn paths(&self) -> Vec<String> {
            self.calls.lock().expect("lock").iter().map(|(p, _)| p.clone()).collect()
        }
    }

    impl TwApi for MockTw {
        async fn post(&self, path: &str, body: Value) -> Result<Value, TwError> {
            self.calls.lock().expect("lock").push((path.to_string(), body));
            if let Some(response) = self.queue.lock().expect("lock").pop_front() {
                return response;
            }
            Err(TwError::Unexpected(format!("no mock response queued for {path}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mock::MockTw;
    use super::*;

    #[tokio::test]
    async fn deploy_body_maps_our_roles() {
        let api = MockTw::default();
        api.push(Ok(json!({ "status": "SUCCESS", "unsignedTransaction": "XDR" })));
        let spec = EscrowSpec {
            signer: "GCREATOR",
            engagement_id: "coffeeonchain-goal-7",
            title: "Cámara",
            description: "Review",
            creator: "GCREATOR",
            platform: "GPLATFORM",
            dispute_resolver: "GRESOLVER",
            amount: 500_000_000,
            usdc_issuer: "GUSDC",
        };
        assert_eq!(deploy(&api, &spec).await.expect("xdr"), "XDR");
        let body = &api.calls_to("/deployer/single-release")[0];
        assert_eq!(body["roles"]["approver"], "GPLATFORM");
        assert_eq!(body["roles"]["releaseSigner"], "GPLATFORM");
        assert_eq!(body["roles"]["platformAddress"], "GPLATFORM");
        assert_eq!(body["roles"]["disputeResolver"], "GRESOLVER");
        assert_eq!(body["roles"]["serviceProvider"], "GCREATOR");
        assert_eq!(body["roles"]["receiver"], "GCREATOR");
        assert_eq!(body["amount"].as_f64(), Some(50.0));
        assert_eq!(body["platformFee"], 0);
        assert_eq!(body["milestones"], json!([{ "description": "Review" }]));
        assert_eq!(body["trustline"], json!({ "address": "GUSDC", "symbol": "USDC" }));
    }

    #[tokio::test]
    async fn resolve_body_lists_every_contributor() {
        let api = MockTw::default();
        api.push(Ok(json!({ "unsignedTransaction": "XDR" })));
        let distributions = vec![("GA".to_string(), 25_000_000), ("GB".to_string(), 100_000)];
        resolve(&api, "CESCROW", "GRESOLVER", &distributions).await.expect("xdr");
        let body = &api.calls_to("/escrow/single-release/resolve-dispute")[0];
        assert_eq!(body["disputeResolver"], "GRESOLVER");
        assert_eq!(body["distributions"][0]["address"], "GA");
        assert_eq!(body["distributions"][0]["amount"].as_f64(), Some(2.5));
        assert_eq!(body["distributions"][1]["amount"].as_f64(), Some(0.01));
    }

    #[tokio::test]
    async fn failed_status_and_missing_xdr_are_errors() {
        let api = MockTw::default();
        api.push(Ok(json!({ "status": "FAILED", "message": "Escrow not found" })));
        let err = release(&api, "CESCROW", "GPLATFORM").await.expect_err("failed");
        assert!(err.to_string().contains("Escrow not found"), "{err}");

        api.push(Ok(json!({ "status": "SUCCESS" })));
        let err = approve(&api, "CESCROW", "GPLATFORM").await.expect_err("no xdr");
        assert!(matches!(err, TwError::Unexpected(_)), "{err}");

        // Amounts that cannot be written exactly never leave the backend.
        let err = fund(&api, "CESCROW", "GBOB", 0).await.expect_err("zero");
        assert!(matches!(err, TwError::Unexpected(_)), "{err}");
    }

    #[tokio::test]
    async fn send_transaction_reports_the_contract() {
        let api = MockTw::default();
        api.push(Ok(json!({ "status": "SUCCESS", "contractId": "CNEW" })));
        assert_eq!(send_transaction(&api, "SIGNED").await.expect("sent").as_deref(), Some("CNEW"));
        assert_eq!(api.calls_to("/helper/send-transaction")[0], json!({ "signedXdr": "SIGNED" }));
        api.push(Ok(json!({ "status": "SUCCESS" })));
        assert_eq!(send_transaction(&api, "SIGNED").await.expect("sent"), None);
    }

    /// Hits the real testnet API with a fake key: proves TLS, headers and
    /// error parsing end to end. Needs network: `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore = "needs network access to dev.api.trustlesswork.com"]
    async fn real_api_rejects_a_fake_key() {
        let api = HttpTwApi::new("https://dev.api.trustlesswork.com", &Secret::new("not-a-real-key")).expect("client");
        let err = fund(&api, "CESCROW", "GBOB", 100_000).await.expect_err("fake key");
        match err {
            TwError::Rejected { status, message } => {
                assert_eq!(status, 401);
                assert_eq!(message, "Unauthorized");
            }
            other => panic!("expected a 401, got {other:?}"),
        }
    }

    #[test]
    fn reads_error_messages() {
        assert_eq!(error_message(&json!({ "message": "nope" })).as_deref(), Some("nope"));
        assert_eq!(
            error_message(&json!({ "message": ["a must be a string", "b is required"] })).as_deref(),
            Some("a must be a string; b is required")
        );
        assert_eq!(error_message(&json!({ "error": "x" })), None);
        let long = "x".repeat(1000);
        assert_eq!(truncate(&long).chars().count(), MAX_MESSAGE_CHARS + 1);
    }
}
