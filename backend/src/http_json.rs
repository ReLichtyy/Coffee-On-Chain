//! HTTPS client for the JSON APIs the backend calls with an API key in a
//! header: Trustless Work (`modules::goals::trustless`) and ACTA
//! (`modules::rewards::acta`). Each module parses its own responses; this
//! only sends the request and reads a bounded body.
//!
//! The key goes only in its header, marked sensitive: it is never logged and
//! never appears in an error.

use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE};
use hyper::{Method, Request};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use rustls_platform_verifier::ConfigVerifierExt;
use serde_json::Value;

use crate::config::Secret;

/// Largest response body read (a JSON object with an XDR is a few KB).
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

pub struct JsonHttpClient {
    base_url: String,
    key_header: HeaderName,
    api_key: HeaderValue,
    client: Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl JsonHttpClient {
    /// `base_url` without a trailing slash; `key_header` is the header that
    /// carries `api_key`. The error names the header, never the key.
    pub fn new(base_url: &str, key_header: &'static str, api_key: &Secret) -> Result<Self, String> {
        let mut api_key = HeaderValue::from_str(api_key.expose())
            .map_err(|_| format!("the API key is not a valid {key_header} header value"))?;
        api_key.set_sensitive(true);
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(rustls::ClientConfig::with_platform_verifier())
            .https_only()
            .enable_http1()
            .build();
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            key_header: HeaderName::from_static(key_header),
            api_key,
            client: Client::builder(TokioExecutor::new()).build(https),
        })
    }

    /// POSTs `body` as JSON to `path` and returns the status and the raw
    /// body. The error is a transport failure (network, TLS, timeout, a body
    /// over the limit), never an HTTP error status.
    pub async fn post(&self, path: &str, body: &Value, timeout: Duration) -> Result<(u16, Bytes), String> {
        tokio::time::timeout(timeout, self.send(path, body))
            .await
            .map_err(|_| format!("{path} timed out after {}s", timeout.as_secs()))?
    }

    async fn send(&self, path: &str, body: &Value) -> Result<(u16, Bytes), String> {
        let request = Request::builder()
            .method(Method::POST)
            .uri(format!("{}{path}", self.base_url))
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .header(self.key_header.clone(), self.api_key.clone())
            .body(Full::new(Bytes::from(body.to_string())))
            .map_err(|e| format!("could not build the request: {e}"))?;
        let response = self.client.request(request).await.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let bytes = Limited::new(response.into_body(), MAX_RESPONSE_BYTES)
            .collect()
            .await
            .map_err(|e| format!("could not read the response: {e}"))?
            .to_bytes();
        Ok((status, bytes))
    }
}
