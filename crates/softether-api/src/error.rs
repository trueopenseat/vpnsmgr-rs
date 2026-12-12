//! Errors returned by API calls.

/// Everything that can go wrong talking to a server.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error("the server certificate is not trusted yet (SHA-256 {fingerprint})")]
    UntrustedCertificate { fingerprint: String },
    #[error("the server certificate changed (pinned {pinned}, presented {presented})")]
    CertificateChanged { pinned: String, presented: String },
    #[error("authentication failed")]
    AuthFailed,
    #[error("the JSON-RPC API is not available (HTTP {status})")]
    ApiUnavailable { status: u16 },
    #[error("{message} (error {code})")]
    Rpc { code: i64, message: String },
    #[error("timed out")]
    Timeout,
    #[error("{0}")]
    Connect(String),
    #[error("protocol error: {0}")]
    Protocol(String),
}
