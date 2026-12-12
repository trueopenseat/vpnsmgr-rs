//! Mock HTTPS JSON-RPC server with a fresh self-signed certificate, for tests.

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

/// What the mock returns for one request.
pub struct MockResponse {
    pub status: u16,
    pub body: String,
    pub delay: std::time::Duration,
}

impl MockResponse {
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
            delay: Default::default(),
        }
    }
}

/// A JSON-RPC success envelope.
pub fn rpc_ok(result: Value) -> MockResponse {
    MockResponse::new(
        200,
        json!({"jsonrpc":"2.0","id":"1","result":result}).to_string(),
    )
}

/// A JSON-RPC error envelope.
pub fn rpc_err(code: i64, message: &str) -> MockResponse {
    MockResponse::new(
        200,
        json!({"jsonrpc":"2.0","id":"1","error":{"code":code,"message":message}}).to_string(),
    )
}

pub struct MockServer {
    pub port: u16,
    /// SHA-256 fingerprint of the server certificate, in [`crate::fingerprint`] format.
    pub fingerprint: String,
}

/// Starts a mock server on 127.0.0.1. `handler` gets the request headers
/// and the parsed JSON-RPC request body.
pub async fn mock_server<F, Fut>(handler: F) -> MockServer
where
    F: Fn(HeaderMap, Value) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = MockResponse> + Send + 'static,
{
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert_der = ck.cert.der().to_vec();
    let key_der = ck.signing_key.serialize_der();
    let fingerprint = crate::fingerprint(&cert_der);

    // ring keeps the build free of a C/asm toolchain on every target; SoftEther
    // servers do not negotiate post-quantum key exchange anyway.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert_der.into()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key_der.into()),
        )
        .unwrap();
    let tls = axum_server::tls_rustls::RustlsConfig::from_config(Arc::new(config));

    let app = Router::new().route(
        "/api/",
        post(move |headers: HeaderMap, body: Bytes| {
            let handler = handler.clone();
            async move {
                let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let r = handler(headers, req).await;
                if !r.delay.is_zero() {
                    tokio::time::sleep(r.delay).await;
                }
                (StatusCode::from_u16(r.status).unwrap(), r.body).into_response()
            }
        }),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = axum_server::tls_rustls::from_tcp_rustls(listener, tls).unwrap();
    tokio::spawn(async move {
        let _ = server.serve(app.into_make_service()).await;
    });
    MockServer { port, fingerprint }
}

/// A mock that answers each method from a fixed table; unknown methods get
/// a JSON-RPC error. The handler also records every method called.
pub async fn mock_rpc(
    table: HashMap<&'static str, Value>,
) -> (MockServer, Arc<std::sync::Mutex<Vec<(String, Value)>>>) {
    let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
    let c2 = calls.clone();
    let table = Arc::new(table);
    let server = mock_server(move |_h, req| {
        let table = table.clone();
        let calls = c2.clone();
        async move {
            let method = req["method"].as_str().unwrap_or_default().to_string();
            calls
                .lock()
                .unwrap()
                .push((method.clone(), req["params"].clone()));
            match table.get(method.as_str()) {
                Some(v) => rpc_ok(v.clone()),
                None => rpc_err(1, "unknown method"),
            }
        }
    })
    .await;
    (server, calls)
}

/// An HTTPS server answering every GET with `body`.
pub struct TextServer {
    pub port: u16,
    /// SHA-1 of its certificate, uppercase hex.
    pub sha1: String,
    /// Path and query of each request.
    pub requests: Arc<std::sync::Mutex<Vec<String>>>,
}

pub async fn mock_text(body: &'static str) -> TextServer {
    use sha1::Digest;
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let cert_der = ck.cert.der().to_vec();
    let key_der = ck.signing_key.serialize_der();
    let sha1: String = sha1::Sha1::digest(&cert_der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert_der.into()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key_der.into()),
        )
        .unwrap();
    let tls = axum_server::tls_rustls::RustlsConfig::from_config(Arc::new(config));
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let r2 = requests.clone();
    let app = Router::new().fallback(move |uri: axum::http::Uri| {
        let r2 = r2.clone();
        async move {
            r2.lock().unwrap().push(uri.to_string());
            body
        }
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = axum_server::tls_rustls::from_tcp_rustls(listener, tls).unwrap();
    tokio::spawn(async move {
        let _ = server.serve(app.into_make_service()).await;
    });
    TextServer {
        port,
        sha1,
        requests,
    }
}
