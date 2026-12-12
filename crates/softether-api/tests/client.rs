use serde_json::json;
use softether_api::test_util::{MockResponse, mock_server, rpc_err, rpc_ok};
use softether_api::types::Test;
use softether_api::{ApiError, Client, ClientConfig, fingerprint};
use std::time::Duration;

fn cfg(port: u16, pinned: Option<String>) -> ClientConfig {
    ClientConfig {
        password: "secret".into(),
        pinned_fingerprint: pinned,
        ..ClientConfig::new("127.0.0.1", port)
    }
}

fn client(c: ClientConfig) -> Client {
    Client::new(c, tokio::runtime::Handle::current()).unwrap()
}

async fn ok_server() -> softether_api::test_util::MockServer {
    mock_server(|_, _| async { rpc_ok(json!({"IntValue_u32": 0, "StrValue_str": "7"})) }).await
}

#[tokio::test]
async fn untrusted_cert_reports_fingerprint() {
    let s = ok_server().await;
    let err = client(cfg(s.port, None))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ApiError::UntrustedCertificate {
            fingerprint: s.fingerprint
        }
    );
}

#[tokio::test]
async fn pinned_cert_succeeds_and_sends_headers() {
    let s = mock_server(|h, req| async move {
        // Real servers drop the connection on an empty hub header: omit it.
        assert!(h.get("x-vpnadmin-hubname").is_none());
        assert_eq!(h["x-vpnadmin-password"], "secret");
        assert_eq!(req["jsonrpc"], "2.0");
        assert_eq!(req["method"], "Test");
        assert_eq!(req["params"]["IntValue_u32"], 7);
        rpc_ok(json!({"IntValue_u32": 0, "StrValue_str": "7"}))
    })
    .await;
    let r = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test {
            int_value: 7,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(r.str_value, "7");
}

#[tokio::test]
async fn hub_admin_header() {
    let s = mock_server(|h, _| async move {
        assert_eq!(h["x-vpnadmin-hubname"], "HUB1");
        rpc_ok(json!({}))
    })
    .await;
    let c = ClientConfig {
        hub: Some("HUB1".into()),
        ..cfg(s.port, Some(s.fingerprint))
    };
    client(c).test(&Test::default()).await.unwrap();
}

#[tokio::test]
async fn changed_cert_blocks() {
    let s = ok_server().await;
    let err = client(cfg(s.port, Some("AA:BB".into())))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ApiError::CertificateChanged {
            pinned: "AA:BB".into(),
            presented: s.fingerprint
        }
    );
}

#[tokio::test]
async fn http_401_html_is_auth_failed() {
    let s =
        mock_server(|_, _| async { MockResponse::new(401, "<html>401 Unauthorized</html>") }).await;
    let err = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(err, ApiError::AuthFailed);
}

#[tokio::test]
async fn html_200_is_api_unavailable() {
    let s = mock_server(|_, _| async { MockResponse::new(200, "<html>hello</html>") }).await;
    let err = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(err, ApiError::ApiUnavailable { status: 200 });
}

#[tokio::test]
async fn http_403_html_is_api_unavailable() {
    let s = mock_server(|_, _| async { MockResponse::new(403, "<html>Forbidden</html>") }).await;
    let err = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(err, ApiError::ApiUnavailable { status: 403 });
}

#[tokio::test]
async fn rpc_error_mapped() {
    let s = mock_server(|_, _| async { rpc_err(12, "Access denied") }).await;
    let err = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert_eq!(
        err,
        ApiError::Rpc {
            code: 12,
            message: "Access denied".into()
        }
    );
}

#[tokio::test]
async fn timeout_mapped() {
    let s = mock_server(|_, _| async {
        MockResponse {
            delay: Duration::from_secs(2),
            ..rpc_ok(json!({}))
        }
    })
    .await;
    let c = ClientConfig {
        timeout: Duration::from_millis(300),
        ..cfg(s.port, Some(s.fingerprint))
    };
    let err = client(c).test(&Test::default()).await.unwrap_err();
    assert_eq!(err, ApiError::Timeout);
}

#[tokio::test]
async fn connection_refused_mapped() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = client(cfg(port, None))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ApiError::Connect(_)), "{err:?}");
}

#[tokio::test]
async fn plain_tcp_port_is_connect_error() {
    // Something that is not TLS: accept and send garbage.
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Ok((mut s, _)) = l.accept().await {
            let _ = s.write_all(b"HTTP/1.0 400 Bad Request\r\n\r\n").await;
        }
    });
    let err = client(cfg(port, None))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ApiError::Connect(_)), "{err:?}");
}

#[tokio::test]
async fn bad_result_shape_is_protocol_error() {
    let s = mock_server(|_, _| async { rpc_ok(json!({"IntValue_u32": "not a number"})) }).await;
    let err = client(cfg(s.port, Some(s.fingerprint)))
        .test(&Test::default())
        .await
        .unwrap_err();
    assert!(matches!(err, ApiError::Protocol(_)), "{err:?}");
}

#[test]
fn fingerprint_format() {
    assert_eq!(
        fingerprint(b"abc"),
        "BA:78:16:BF:8F:01:CF:EA:41:41:40:DE:5D:AE:22:23:B0:03:61:A3:96:17:7A:9C:B4:10:FF:61:F2:00:15:AD"
    );
}

#[test]
fn callable_from_a_non_tokio_executor() {
    // gpui runs its own executor; the client must work from there too.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let s = rt.block_on(ok_server());
    let c = Client::new(cfg(s.port, Some(s.fingerprint)), rt.handle().clone()).unwrap();
    let r = futures_lite_block_on(c.test(&Test::default())).unwrap();
    assert_eq!(r.str_value, "7");
}

/// Minimal executor that is not tokio.
fn futures_lite_block_on<F: std::future::Future>(f: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    struct T(std::thread::Thread);
    impl Wake for T {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(T(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

/// A minimal HTTP CONNECT proxy: records each request head, then tunnels.
async fn connect_proxy() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut inbound, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if inbound.read(&mut byte).await.unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let target = head.split_whitespace().nth(1).unwrap().to_string();
                log.lock().unwrap().push(head);
                let mut outbound = tokio::net::TcpStream::connect(target).await.unwrap();
                inbound
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await
                    .unwrap();
                let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
            });
        }
    });
    (port, seen)
}

#[tokio::test]
async fn calls_go_through_an_http_proxy_with_credentials() {
    use softether_api::{ProxyConfig, ProxyKind};
    let s = ok_server().await;
    let (proxy_port, seen) = connect_proxy().await;
    let mut c = cfg(s.port, Some(s.fingerprint.clone()));
    c.proxy = Some(ProxyConfig {
        kind: ProxyKind::Http,
        host: "127.0.0.1".into(),
        port: proxy_port,
        username: "bob".into(),
        password: "p@ss".into(),
    });
    client(c).test(&Test::default()).await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with(&format!("CONNECT 127.0.0.1:{} ", s.port)));
    // base64("bob:p@ss")
    assert!(seen[0].contains("Ym9iOnBAc3M="), "{}", seen[0]);
}

#[test]
fn proxy_urls() {
    use softether_api::{ProxyConfig, ProxyKind};
    let mut p = ProxyConfig {
        kind: ProxyKind::Socks5,
        host: "proxy.lan".into(),
        port: 1080,
        username: "a b".into(),
        password: "x:y@z".into(),
    };
    assert_eq!(p.url(), "socks5h://a%20b:x%3Ay%40z@proxy.lan:1080");
    p.username.clear();
    assert_eq!(p.url(), "socks5h://proxy.lan:1080");
    p.kind = ProxyKind::Http;
    assert_eq!(p.url(), "http://proxy.lan:1080");
}

#[test]
fn socks4_url() {
    use softether_api::{ProxyConfig, ProxyKind};
    let p = ProxyConfig {
        kind: ProxyKind::Socks4,
        host: "10.0.0.1".into(),
        port: 1080,
        username: String::new(),
        password: String::new(),
    };
    assert_eq!(p.url(), "socks4a://10.0.0.1:1080");
}

/// SoftEther VPN 4.x (the Stable edition, which the official Windows builds
/// are) names two methods `…DDnsInternetSettng`; 5.x spells them out. A 4.x
/// server answers an unknown method with error 33.
#[tokio::test]
async fn ddns_internet_setting_falls_back_to_the_stable_spelling() {
    let s = mock_server(|_, req| async move {
        match req["method"].as_str().unwrap() {
            "GetDDnsInternetSettng" => rpc_ok(json!({"ProxyType_u32": 1})),
            "SetDDnsInternetSettng" => rpc_ok(req["params"].clone()),
            _ => rpc_err(33, "Unsupported."),
        }
    })
    .await;
    let c = client(cfg(s.port, Some(s.fingerprint)));
    let got: serde_json::Value = c.call("GetDDnsInternetSetting", &json!({})).await.unwrap();
    assert_eq!(got["ProxyType_u32"], 1);
    let set: serde_json::Value = c
        .call("SetDDnsInternetSetting", &json!({"ProxyType_u32": 2}))
        .await
        .unwrap();
    assert_eq!(set["ProxyType_u32"], 2);
    // Other methods are not retried under another name.
    let err = c
        .call::<_, serde_json::Value>("GetDDnsClientStatus", &json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, ApiError::Rpc { code: 33, .. }));
}

/// A 5.x server is asked once, under the documented name.
#[tokio::test]
async fn ddns_internet_setting_uses_the_documented_name_first() {
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let c2 = calls.clone();
    let s = mock_server(move |_, req| {
        c2.lock()
            .unwrap()
            .push(req["method"].as_str().unwrap().to_string());
        async { rpc_ok(json!({"ProxyType_u32": 0})) }
    })
    .await;
    let c = client(cfg(s.port, Some(s.fingerprint)));
    let _: serde_json::Value = c.call("GetDDnsInternetSetting", &json!({})).await.unwrap();
    assert_eq!(*calls.lock().unwrap(), ["GetDDnsInternetSetting"]);
}
