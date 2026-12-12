//! Human-readable text for errors.

use softether_api::ApiError;

pub fn user_message(e: &ApiError) -> String {
    match e {
        ApiError::AuthFailed => {
            "The password is wrong, or this account is not allowed to administer the server.".into()
        }
        ApiError::ApiUnavailable { .. } => "This server didn't answer as a SoftEther JSON-RPC API. It may be older than 4.29, have the JSON-RPC API disabled (DisableJsonRpcWebApi), or this port may belong to another service.".into(),
        ApiError::Connect(e) => format!("Couldn't connect: {e}"),
        ApiError::Timeout => "The server didn't respond in time.".into(),
        ApiError::Rpc { code, message } => {
            let prefix = format!("Error code {code}: ");
            let m = message.strip_prefix(&prefix).unwrap_or(message);
            format!("{m} (error {code})")
        }
        ApiError::UntrustedCertificate { .. } | ApiError::CertificateChanged { .. } => {
            "The server's certificate is not trusted.".into()
        }
        ApiError::Protocol(e) => format!("Unexpected response from server: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_exact_copy() {
        assert_eq!(
            user_message(&ApiError::AuthFailed),
            "The password is wrong, or this account is not allowed to administer the server."
        );
        assert_eq!(
            user_message(&ApiError::ApiUnavailable { status: 200 }),
            "This server didn't answer as a SoftEther JSON-RPC API. It may be older than 4.29, have the JSON-RPC API disabled (DisableJsonRpcWebApi), or this port may belong to another service."
        );
        assert_eq!(
            user_message(&ApiError::Connect("refused".into())),
            "Couldn't connect: refused"
        );
        assert_eq!(
            user_message(&ApiError::Timeout),
            "The server didn't respond in time."
        );
        assert_eq!(
            user_message(&ApiError::Rpc {
                code: 12,
                message: "Access denied".into()
            }),
            "Access denied (error 12)"
        );
        assert_eq!(
            user_message(&ApiError::UntrustedCertificate {
                fingerprint: "AA".into()
            }),
            "The server's certificate is not trusted."
        );
        assert_eq!(
            user_message(&ApiError::CertificateChanged {
                pinned: "A".into(),
                presented: "B".into()
            }),
            "The server's certificate is not trusted."
        );
        assert_eq!(
            user_message(&ApiError::Protocol("x".into())),
            "Unexpected response from server: x"
        );
    }

    #[test]
    fn rpc_message_strips_redundant_prefix() {
        // Real servers say "Error code 46: The connection destination is not a cluster controller."
        assert_eq!(
            user_message(&ApiError::Rpc {
                code: 46,
                message: "Error code 46: Not a controller.".into()
            }),
            "Not a controller. (error 46)"
        );
    }
}
