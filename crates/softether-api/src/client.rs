//! JSON-RPC over HTTPS.

use crate::ApiError;
use crate::tls::{PinningVerifier, REJECT_MARK};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::error::Error as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where and how to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    pub host: String,
    pub port: u16,
    /// `Some(hub)` logs in as that hub's administrator; `None` as server administrator.
    pub hub: Option<String>,
    pub password: String,
    /// Trusted certificate fingerprint ([`crate::fingerprint`] format).
    pub pinned_fingerprint: Option<String>,
    /// Per-request timeout (connect + response).
    pub timeout: Duration,
}

impl ClientConfig {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            hub: None,
            password: String::new(),
            pinned_fingerprint: None,
            timeout: Duration::from_secs(15),
        }
    }
}

struct Inner {
    http: reqwest::Client,
    url: String,
    hub: String,
    password: String,
    pinned: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    rt: tokio::runtime::Handle,
    next_id: AtomicU64,
}

/// A connection to one server. Cheap to clone; safe to use from any executor.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("url", &self.inner.url)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// `rt` runs the network I/O, so callers may await from any executor.
    pub fn new(cfg: ClientConfig, rt: tokio::runtime::Handle) -> Result<Client, ApiError> {
        // ring keeps the build free of a C/asm toolchain on every target; SoftEther
        // servers do not negotiate post-quantum key exchange anyway.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let verifier = Arc::new(PinningVerifier::new(
            cfg.pinned_fingerprint.clone(),
            provider.clone(),
        ));
        let seen = verifier.seen.clone();
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| ApiError::Protocol(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();
        let http = reqwest::Client::builder()
            .use_preconfigured_tls(tls)
            .timeout(cfg.timeout)
            .connect_timeout(cfg.timeout)
            .pool_max_idle_per_host(2)
            .build()
            .map_err(|e| ApiError::Protocol(e.to_string()))?;
        let host = if cfg.host.contains(':') && !cfg.host.starts_with('[') {
            format!("[{}]", cfg.host) // IPv6 literal
        } else {
            cfg.host.clone()
        };
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                url: format!("https://{host}:{}/api/", cfg.port),
                hub: cfg.hub.unwrap_or_default(),
                password: cfg.password,
                pinned: cfg.pinned_fingerprint,
                seen,
                rt,
                next_id: AtomicU64::new(1),
            }),
        })
    }

    /// Calls `method` with `params` and decodes the `result`.
    pub async fn call<P: Serialize, R: DeserializeOwned + Send + 'static>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, ApiError> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id.to_string(),
            "method": method,
            "params": params,
        });
        let inner = self.inner.clone();
        let task = self.inner.rt.spawn(async move { inner.post(body).await });
        let value = task
            .await
            .map_err(|e| ApiError::Protocol(e.to_string()))??;
        serde_json::from_value(value).map_err(|e| ApiError::Protocol(e.to_string()))
    }
}

impl Inner {
    async fn post(&self, body: Value) -> Result<Value, ApiError> {
        let mut req = self
            .http
            .post(&self.url)
            .header("X-VPNADMIN-PASSWORD", &self.password);
        // An empty hub header makes the server close the connection, so
        // server-admin logins send no hub header at all.
        if !self.hub.is_empty() {
            req = req.header("X-VPNADMIN-HUBNAME", &self.hub);
        }
        let resp = req
            .json(&body)
            .send()
            .await
            .map_err(|e| self.map_send_error(e))?;
        let status = resp.status().as_u16();
        if status == 401 {
            return Err(ApiError::AuthFailed);
        }
        let text = resp.text().await.map_err(|e| self.map_send_error(e))?;
        let Ok(env) = serde_json::from_str::<Value>(&text) else {
            return Err(ApiError::ApiUnavailable { status });
        };
        if let Some(err) = env.get("error").filter(|e| !e.is_null()) {
            return Err(ApiError::Rpc {
                code: err["code"].as_i64().unwrap_or(0),
                message: err["message"]
                    .as_str()
                    .unwrap_or("unknown error")
                    .to_string(),
            });
        }
        match env.get("result") {
            Some(r) => Ok(r.clone()),
            None => Err(ApiError::ApiUnavailable { status }),
        }
    }

    fn map_send_error(&self, e: reqwest::Error) -> ApiError {
        if e.is_timeout() {
            return ApiError::Timeout;
        }
        let chain = error_chain(&e);
        if chain.contains(REJECT_MARK)
            && let Some(presented) = self.seen.lock().unwrap().clone()
        {
            return match &self.pinned {
                None => ApiError::UntrustedCertificate {
                    fingerprint: presented,
                },
                Some(p) => ApiError::CertificateChanged {
                    pinned: p.clone(),
                    presented,
                },
            };
        }
        if e.is_connect() || e.is_request() {
            return ApiError::Connect(friendly_connect(&chain));
        }
        ApiError::Protocol(chain)
    }
}

fn error_chain(e: &reqwest::Error) -> String {
    let mut parts = vec![e.to_string()];
    let mut src = e.source();
    while let Some(s) = src {
        let t = s.to_string();
        if !parts.contains(&t) {
            parts.push(t);
        }
        src = s.source();
    }
    parts.join(": ")
}

fn friendly_connect(chain: &str) -> String {
    let lower = chain.to_ascii_lowercase();
    if lower.contains("connection refused") {
        "the connection was refused (is the server running and the port correct?)".into()
    } else if lower.contains("dns") || lower.contains("failed to lookup") {
        "the host name could not be resolved".into()
    } else if lower.contains("invalidcontenttype")
        || lower.contains("corrupt message")
        || lower.contains("invalid message")
        || lower.contains("peer is incompatible")
        || lower.contains("received fatal alert")
    {
        "the port did not answer with HTTPS/TLS (is this the SoftEther management port?)".into()
    } else {
        chain.to_string()
    }
}
