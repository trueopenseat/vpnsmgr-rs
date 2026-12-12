//! The update check, against the format the official manager reads.

use softether_api::update::{self, Update};

const LIST: &str = "# comment\n\
    PacketiX 20240101 9999 4.99-9999 https://example.com/packetix\n\
    softether 20250412 9821 5.02.5185 https://example.com/se\n\
    softether 20260101 9900 5.03.9900 https://example.com/newer\n";

#[test]
fn the_first_newer_build_of_the_family_is_reported() {
    let u = update::parse(LIST, "SoftEther", 9000).unwrap();
    assert_eq!(
        u,
        Update {
            date: "2025-04-12".into(),
            build: 9821,
            version: "5.02.5185".into(),
            url: "https://example.com/se".into(),
        }
    );
    assert_eq!(update::parse(LIST, "softether", 9821).unwrap().build, 9900);
    assert_eq!(update::parse(LIST, "softether", 9900), None);
    assert_eq!(update::parse(LIST, "unknown", 1), None);
    assert_eq!(
        update::parse("softether junk 9 x y\nshort line", "softether", 1),
        None
    );
}

#[test]
fn the_request_names_the_server_like_the_official_manager() {
    assert_eq!(
        update::check_url(
            update::URL_GLOBAL,
            "softether",
            "vpnserver@VPN.Example.com",
            9821
        ),
        "https://update-check.softether-network.net/update/update.aspx?family=softether&software=vpnserver%40vpn.example.com&mybuild=9821&lang=en"
    );
    assert_eq!(
        update::server_software(false, "My Host:5555"),
        "vpnserver@my_host_5555"
    );
    assert_eq!(update::server_software(true, "h"), "vpnbridge@h");
    assert_eq!(
        update::family("", "SoftEther VPN Server (64 bit)"),
        Some("softether".into())
    );
    assert_eq!(
        update::family("", "PacketiX VPN Server 4.0"),
        Some("PacketiX".into())
    );
    assert_eq!(
        update::family("SoftEtherDev", "x"),
        Some("SoftEtherDev".into())
    );
    assert_eq!(update::family("", "Other"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn checks_only_a_pinned_update_server() {
    let srv = softether_api::test_util::mock_text(LIST).await;
    let base = format!("https://127.0.0.1:{}/update/update.aspx", srv.port);
    let rt = tokio::runtime::Handle::current();
    let found = update::check(
        &base,
        &[srv.sha1.as_str()],
        "softether",
        "vpnserver@x",
        9000,
        &rt,
    )
    .await
    .unwrap();
    assert_eq!(found.unwrap().build, 9821);
    let q = srv.requests.lock().unwrap().clone();
    assert!(
        q[0].contains("family=softether") && q[0].contains("mybuild=9000"),
        "{q:?}"
    );

    // Any other certificate is refused, as the official client refuses it.
    let err = update::check(&base, &["00".repeat(20).as_str()], "softether", "x", 1, &rt)
        .await
        .unwrap_err();
    assert!(!err.is_empty());
}
