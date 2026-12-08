//! Client of the ACTA API (https://docs.acta.build, "API Reference",
//! OpenAPI 1.2.0 at /docs/specs/openapi-public.json). The backend only asks
//! it to build transactions (prepare: no `signedXdr`, the answer is
//! `{ xdr, network }`) and to read a credential's status; it signs with the
//! issuer key and sends through its own RPC, so ACTA never holds a key.
//!
//! The API key goes in `X-ACTA-Key`. Limits per key: 60 reads and 20 writes
//! per minute; `verify-vc` counts against both.

use std::future::Future;
use std::time::Duration;

use serde_json::{json, Value};
use thiserror::Error;

use crate::config::Secret;
use crate::http_json::JsonHttpClient;

/// Prepare simulates the transaction on ACTA's side: a few seconds at most.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest error message kept from an ACTA response (the full body only
/// goes to the log, never to the browser).
const MAX_MESSAGE_CHARS: usize = 300;

#[derive(Debug, Error)]
pub enum ActaError {
    /// 409 `vault_already_exists` or `vc_already_exists`: what the request
    /// would create is already on-chain.
    #[error("already exists ({0})")]
    AlreadyExists(String),
    /// ACTA answered with another error.
    #[error("rejected the request ({status} {code}): {message}")]
    Rejected { status: u16, code: String, message: String },
    /// Network failure, timeout or TLS error.
    #[error("could not be reached: {0}")]
    Transport(String),
    /// A success response without the expected fields.
    #[error("unexpected response: {0}")]
    Unexpected(String),
}

/// The one call the rewards module needs from ACTA: POST a JSON body, get
/// JSON back. Behind a trait so tests can replace it.
pub trait ActaApi: Send + Sync {
    fn post(&self, path: &str, body: Value) -> impl Future<Output = Result<Value, ActaError>> + Send;
}

/// HTTPS client of the real API.
pub struct HttpActaApi {
    http: JsonHttpClient,
}

impl HttpActaApi {
    /// `base_url` without a trailing slash, e.g. `https://sandbox-api.acta.build`.
    pub fn new(base_url: &str, api_key: &Secret) -> Result<Self, ActaError> {
        let http = JsonHttpClient::new(base_url, "x-acta-key", api_key).map_err(ActaError::Transport)?;
        Ok(Self { http })
    }
}

impl ActaApi for HttpActaApi {
    async fn post(&self, path: &str, body: Value) -> Result<Value, ActaError> {
        let (status, bytes) = self.http.post(path, &body, REQUEST_TIMEOUT).await.map_err(ActaError::Transport)?;
        let json: Option<Value> = serde_json::from_slice(&bytes).ok();
        if !(200..300).contains(&status) {
            let field = |name: &str| json.as_ref().and_then(|b| b.get(name)).and_then(Value::as_str).map(str::to_string);
            let code = field("error").unwrap_or_default();
            if status == 409 && (code == "vault_already_exists" || code == "vc_already_exists") {
                return Err(ActaError::AlreadyExists(code));
            }
            let message = field("message").unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
            return Err(ActaError::Rejected {
                status,
                code,
                message: truncate(&message),
            });
        }
        json.ok_or_else(|| ActaError::Unexpected(format!("{path} did not return JSON")))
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

fn unsigned_xdr(path: &str, body: &Value) -> Result<String, ActaError> {
    body.get("xdr")
        .and_then(Value::as_str)
        .filter(|xdr| !xdr.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ActaError::Unexpected(format!("{path} returned no xdr")))
}

/// `deploy_sponsored` of `owner`'s canonical vault (zero user salt), paid
/// and signed by `sponsor`. Unsigned XDR, or [`ActaError::AlreadyExists`]
/// when the vault is already deployed.
pub async fn prepare_sponsored_vault<A: ActaApi>(
    api: &A,
    factory: &str,
    sponsor: &str,
    owner: &str,
    did_uri: &str,
) -> Result<String, ActaError> {
    const PATH: &str = "/contracts/sponsored-vault/create";
    let body = json!({
        "contractId": factory,
        "sponsor": sponsor,
        "owner": owner,
        "didUri": did_uri,
        "sourcePublicKey": sponsor,
    });
    unsigned_xdr(PATH, &api.post(PATH, body).await?)
}

/// What [`prepare_issue`] asks ACTA to build.
#[derive(Debug, Clone, Copy)]
pub struct IssueRequest<'a> {
    pub factory: &'a str,
    /// The supporter: owner of the vault.
    pub owner: &'a str,
    pub vc_id: &'a str,
    pub vc_data: &'a str,
    pub issuer: &'a str,
    pub issuer_did: &'a str,
}

/// `issue` of a credential into the owner's canonical vault, paid and
/// signed by the issuer. Unsigned XDR, or [`ActaError::AlreadyExists`] when
/// the vault already has a credential with that id.
pub async fn prepare_issue<A: ActaApi>(api: &A, request: &IssueRequest<'_>) -> Result<String, ActaError> {
    const PATH: &str = "/contracts/vc/issue";
    let body = json!({
        "contractId": request.factory,
        "owner": request.owner,
        "vcId": request.vc_id,
        "vcData": request.vc_data,
        "issuer": request.issuer,
        "issuerDid": request.issuer_did,
        "sourcePublicKey": request.issuer,
    });
    unsigned_xdr(PATH, &api.post(PATH, body).await?)
}

/// On-chain status of a credential (`verify_vc` of the vault).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VcStatus {
    Valid,
    /// Revoked by the vault's owner.
    Revoked,
    /// Not in the vault (never issued there, or moved to another vault).
    Invalid,
    /// ACTA could not read the contract's answer.
    Unknown,
}

/// `POST /contracts/vault/verify-vc`: `{ status: valid | revoked | invalid
/// | unknown, since? }`.
pub async fn verify_vc<A: ActaApi>(api: &A, factory: &str, owner: &str, vc_id: &str) -> Result<VcStatus, ActaError> {
    const PATH: &str = "/contracts/vault/verify-vc";
    let body = json!({ "contractId": factory, "owner": owner, "vcId": vc_id });
    let response = api.post(PATH, body).await?;
    match response.get("status").and_then(Value::as_str) {
        Some("valid") => Ok(VcStatus::Valid),
        Some("revoked") => Ok(VcStatus::Revoked),
        Some("invalid") => Ok(VcStatus::Invalid),
        Some("unknown") => Ok(VcStatus::Unknown),
        other => Err(ActaError::Unexpected(format!("{PATH} returned status {other:?}"))),
    }
}

#[cfg(test)]
pub mod mock {
    //! An ACTA API that answers from a script and records every request.

    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    /// A scripted answer: the JSON body, or an error status and code.
    pub type Answer = Result<Value, (u16, String)>;

    #[derive(Default)]
    pub struct MockActa {
        /// Answers per path, served in order; the last one repeats.
        pub answers: Mutex<HashMap<String, Vec<Answer>>>,
        /// Every request: `(path, body)`.
        pub requests: Mutex<Vec<(String, Value)>>,
    }

    impl MockActa {
        pub fn answer(&self, path: &str, answers: Vec<Answer>) {
            self.answers.lock().expect("lock").insert(path.to_string(), answers);
        }

        pub fn calls(&self, path: &str) -> usize {
            self.requests.lock().expect("lock").iter().filter(|(p, _)| p == path).count()
        }
    }

    impl ActaApi for MockActa {
        async fn post(&self, path: &str, body: Value) -> Result<Value, ActaError> {
            self.requests.lock().expect("lock").push((path.to_string(), body));
            let mut answers = self.answers.lock().expect("lock");
            let Some(list) = answers.get_mut(path) else {
                return Err(ActaError::Transport(format!("no answer scripted for {path}")));
            };
            let answer = if list.len() > 1 { list.remove(0) } else { list[0].clone() };
            answer.map_err(|(status, code)| {
                if status == 409 && code.ends_with("_already_exists") {
                    ActaError::AlreadyExists(code)
                } else {
                    ActaError::Rejected {
                        status,
                        code,
                        message: "scripted error".into(),
                    }
                }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mock::MockActa;
    use super::*;

    #[tokio::test]
    async fn builds_the_documented_bodies() {
        let api = MockActa::default();
        api.answer("/contracts/sponsored-vault/create", vec![Ok(json!({ "xdr": "AAAA", "network": "testnet" }))]);
        api.answer("/contracts/vc/issue", vec![Ok(json!({ "xdr": "BBBB" }))]);
        api.answer("/contracts/vault/verify-vc", vec![Ok(json!({ "status": "revoked", "since": "2026-12-08T00:00:00Z" }))]);

        assert_eq!(prepare_sponsored_vault(&api, "CF", "GS", "GO", "did:pkh:stellar:testnet:GO").await.expect("xdr"), "AAAA");
        let request = IssueRequest {
            factory: "CF",
            owner: "GO",
            vc_id: "sup-GC",
            vc_data: "{}",
            issuer: "GI",
            issuer_did: "did:stellar:testnet:i",
        };
        assert_eq!(prepare_issue(&api, &request).await.expect("xdr"), "BBBB");
        assert_eq!(verify_vc(&api, "CF", "GO", "sup-GC").await.expect("status"), VcStatus::Revoked);

        let requests = api.requests.lock().expect("lock").clone();
        assert_eq!(
            requests[0].1,
            json!({ "contractId": "CF", "sponsor": "GS", "owner": "GO", "didUri": "did:pkh:stellar:testnet:GO", "sourcePublicKey": "GS" })
        );
        assert_eq!(
            requests[1].1,
            json!({ "contractId": "CF", "owner": "GO", "vcId": "sup-GC", "vcData": "{}", "issuer": "GI", "issuerDid": "did:stellar:testnet:i", "sourcePublicKey": "GI" })
        );
        assert_eq!(requests[2].1, json!({ "contractId": "CF", "owner": "GO", "vcId": "sup-GC" }));
    }

    #[tokio::test]
    async fn odd_answers_are_errors() {
        let api = MockActa::default();
        api.answer("/contracts/vc/issue", vec![Ok(json!({ "network": "testnet" }))]);
        api.answer("/contracts/vault/verify-vc", vec![Ok(json!({ "ok": true }))]);
        let request = IssueRequest {
            factory: "CF",
            owner: "GO",
            vc_id: "v",
            vc_data: "{}",
            issuer: "GI",
            issuer_did: "d",
        };
        assert!(matches!(prepare_issue(&api, &request).await, Err(ActaError::Unexpected(_))));
        assert!(matches!(verify_vc(&api, "CF", "GO", "v").await, Err(ActaError::Unexpected(_))));
        assert_eq!(truncate(&"x".repeat(400)).chars().count(), MAX_MESSAGE_CHARS + 1);
    }
}
