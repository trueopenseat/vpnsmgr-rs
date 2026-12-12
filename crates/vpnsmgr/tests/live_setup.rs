//! Easy setup against a real SoftEther VPN Server: a remote-access plan and an
//! edge plan whose cascade connects back to the same server.
//!
//! `VPNSMGR_LIVE_PASSWORD=<password> cargo test -p vpnsmgr --test live_setup -- --ignored`

use serde_json::{Value, json};
use softether_api::{ApiError, Client, ClientConfig};
use vpnsmgr::ops::{call, rows};
use vpnsmgr::setup;

async fn connect() -> Client {
    let password = std::env::var("VPNSMGR_LIVE_PASSWORD").expect("VPNSMGR_LIVE_PASSWORD");
    let port = std::env::var("VPNSMGR_LIVE_PORT").map_or(5555, |p| p.parse().unwrap());
    let mut cfg = ClientConfig {
        password,
        ..ClientConfig::new("127.0.0.1", port)
    };
    let c = Client::new(cfg.clone(), tokio::runtime::Handle::current()).unwrap();
    if let Err(ApiError::UntrustedCertificate { fingerprint }) = c.get_server_info().await {
        cfg.pinned_fingerprint = Some(fingerprint);
    }
    Client::new(cfg, tokio::runtime::Handle::current()).unwrap()
}

async fn hubs(c: &Client) -> Vec<String> {
    let r = call(c, "EnumHub", &json!({})).await.unwrap();
    rows(&r, "HubList")
        .iter()
        .map(|h| h["HubName_str"].as_str().unwrap().to_string())
        .collect()
}

async fn run(c: &Client, v: &Value) {
    for s in setup::plan(v, &hubs(c).await, false).unwrap() {
        call(c, s.method, &s.params)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", s.label));
    }
}

#[tokio::test]
#[ignore]
async fn remote_access_and_edge_setups_apply() {
    let c = connect().await;
    for h in ["LIVESETUP", "LIVEEDGE"] {
        let _ = call(&c, "DeleteHub", &json!({"HubName_str": h})).await;
    }

    let mut v = setup::defaults(false);
    v["hub"] = json!("LIVESETUP");
    v["user"] = json!("branch");
    v["password"] = json!("pw");
    v["securenat"] = json!(true);
    run(&c, &v).await;
    let user = call(
        &c,
        "GetUser",
        &json!({"HubName_str": "LIVESETUP", "Name_str": "branch"}),
    )
    .await
    .unwrap();
    assert_eq!(user["AuthType_u32"], 1);
    let nat = call(
        &c,
        "GetSecureNATStatus",
        &json!({"HubName_str": "LIVESETUP"}),
    )
    .await;
    assert!(nat.is_ok(), "{nat:?}");

    let mut e = setup::defaults(false);
    e["mode"] = json!(2);
    e["hub"] = json!("LIVEEDGE");
    e["center_host"] = json!("127.0.0.1");
    e["center_port"] = json!(5555);
    e["center_hub"] = json!("LIVESETUP");
    e["center_user"] = json!("branch");
    e["center_password"] = json!("pw");
    run(&c, &e).await;
    let link = call(
        &c,
        "GetLink",
        &json!({"HubName_Ex_str": "LIVEEDGE", "AccountName_utf": setup::CASCADE_NAME}),
    )
    .await
    .unwrap();
    assert_eq!(link["Hostname_str"], "127.0.0.1");
    let links = call(&c, "EnumLink", &json!({"HubName_str": "LIVEEDGE"}))
        .await
        .unwrap();
    assert_eq!(rows(&links, "LinkList")[0]["Online_bool"], true);

    for h in ["LIVESETUP", "LIVEEDGE"] {
        call(&c, "DeleteHub", &json!({"HubName_str": h}))
            .await
            .unwrap();
    }
}

/// Certificates from the certificate tool are accepted by the server as a
/// trusted CA and as a user's certificate.
#[tokio::test]
#[ignore]
async fn generated_certificates_are_accepted() {
    use vpnsmgr::certgen::{Request, generate};
    let c = connect().await;
    let hub = "LIVECERT";
    let _ = call(&c, "DeleteHub", &json!({"HubName_str": hub})).await;
    call(
        &c,
        "CreateHub",
        &json!({"HubName_str": hub, "Online_bool": true}),
    )
    .await
    .unwrap();
    let b64 = |d: &[u8]| {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(d)
    };
    let ca = generate(&Request {
        common_name: "Live CA".into(),
        days: 30,
        bits: 2048,
        ..Default::default()
    })
    .unwrap();
    let user = generate(&Request {
        common_name: "carol".into(),
        days: 30,
        bits: 2048,
        issuer: Some((ca.cert_pem().into_bytes(), ca.key_pem().into_bytes())),
        ..Default::default()
    })
    .unwrap();
    call(
        &c,
        "AddCa",
        &json!({"HubName_str": hub, "Cert_bin": b64(&ca.cert_der)}),
    )
    .await
    .unwrap();
    let cas = call(&c, "EnumCa", &json!({"HubName_str": hub}))
        .await
        .unwrap();
    assert_eq!(rows(&cas, "CAList")[0]["SubjectName_utf"], "Live CA");
    call(
        &c,
        "CreateUser",
        &json!({"HubName_str": hub, "Name_str": "carol", "AuthType_u32": 2,
        "UserX_bin": b64(&user.cert_der)}),
    )
    .await
    .unwrap();
    let u = call(
        &c,
        "GetUser",
        &json!({"HubName_str": hub, "Name_str": "carol"}),
    )
    .await
    .unwrap();
    assert_eq!(u["UserX_bin"], b64(&user.cert_der));
    call(&c, "DeleteHub", &json!({"HubName_str": hub}))
        .await
        .unwrap();
}

/// Import with a chain and from PKCS#12, as the Encryption page does, then
/// put the original certificate back.
#[tokio::test]
#[ignore]
async fn server_certificate_import_and_export() {
    use base64::Engine;
    use vpnsmgr::certgen::{Request, generate};
    use vpnsmgr::pages::prepare_key_pair;
    let b64 = |d: &[u8]| base64::engine::general_purpose::STANDARD.encode(d);
    let c = connect().await;
    let original = call(&c, "GetServerCert", &json!({})).await.unwrap();

    let ca = generate(&Request {
        common_name: "Import CA".into(),
        days: 30,
        bits: 2048,
        ..Default::default()
    })
    .unwrap();
    let leaf = generate(&Request {
        common_name: "import.example".into(),
        days: 30,
        bits: 2048,
        issuer: Some((ca.cert_der.clone(), ca.key_pkcs8_der.clone())),
        ..Default::default()
    })
    .unwrap();
    let chain = format!("{}{}", leaf.cert_pem(), ca.cert_pem());
    let req = prepare_key_pair(&json!({"file": b64(chain.as_bytes()), "key": b64(leaf.key_pem().as_bytes()), "password": ""})).unwrap();
    assert_eq!(req["Chain_bin"].as_array().unwrap().len(), 1);
    let r = call(&c, "SetServerCert", &req).await;

    // The server now presents the new certificate: reconnect to it.
    let c2 = connect().await;
    let restore = |c: Client| {
        let original = original.clone();
        async move {
            call(
                &c,
                "SetServerCert",
                &json!({"Cert_bin": original["Cert_bin"], "Key_bin": original["Key_bin"]}),
            )
            .await
            .unwrap();
        }
    };
    if let Err(e) = r {
        restore(c2).await;
        panic!("SetServerCert with chain: {e}");
    }
    let now = call(&c2, "GetServerCert", &json!({})).await.unwrap();
    let same = now["Cert_bin"] == json!(b64(&leaf.cert_der));

    let p12 = leaf.pkcs12("pw", "x").unwrap();
    let req = prepare_key_pair(&json!({"file": b64(&p12), "key": "", "password": "pw"})).unwrap();
    let r2 = call(&c2, "SetServerCert", &req).await;
    let c3 = connect().await;
    restore(c3).await;
    assert!(same, "server certificate is not the imported one");
    r2.unwrap();
}

#[tokio::test]
#[ignore]
async fn cascade_client_certificate_from_pkcs12() {
    use base64::Engine;
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    let c = connect().await;
    let hub = "LIVEP12";
    let _ = call(&c, "DeleteHub", &json!({"HubName_str": hub})).await;
    call(
        &c,
        "CreateHub",
        &json!({"HubName_str": hub, "Online_bool": true}),
    )
    .await
    .unwrap();

    let g = vpnsmgr::certgen::generate(&vpnsmgr::certgen::Request {
        common_name: "cascade-client".into(),
        days: 30,
        bits: 2048,
        ..Default::default()
    })
    .unwrap();
    let p12 = g.pkcs12("pw", "cascade-client").unwrap();
    let page = vpnsmgr::pages::cascades();
    let Some(vpnsmgr::spec::Action::Form { form, method, .. }) =
        page.actions.iter().find(|a| a.label() == "New")
    else {
        panic!("no New action")
    };
    let v = json!({
        "HubName_Ex_str": hub, "AccountName_utf": "p12", "Hostname_str": "127.0.0.1",
        "Port_u32": 443, "HubName_str": "DEFAULT", "AuthType_u32": 3,
        "Username_str": "client", "MaxConnection_u32": 1,
        "ClientP12": b64(&p12), "ClientP12Password": "pw"
    });
    let req = (form.prepare.unwrap())(&v).unwrap();
    call(&c, method, &req).await.unwrap();
    let got = call(
        &c,
        "GetLink",
        &json!({"HubName_Ex_str": hub, "AccountName_utf": "p12"}),
    )
    .await
    .unwrap();
    assert_eq!(got["ClientX_bin"], json!(b64(&g.cert_der)));
    assert!(!got["ClientK_bin"].as_str().unwrap_or_default().is_empty());
    call(&c, "DeleteHub", &json!({"HubName_str": hub}))
        .await
        .unwrap();
}

/// The WinPcap flow's "restart the service": the restarted server is seen.
#[tokio::test]
#[ignore]
async fn restart_waits_for_the_restarted_server() {
    let c = connect().await;
    let pause = || tokio::time::sleep(std::time::Duration::from_secs(1));
    vpnsmgr::checks::restart_and_wait(&c, pause, 60)
        .await
        .expect("server back");
    // The server answers normal calls again.
    call(&c, "GetServerInfo", &json!({})).await.unwrap();
}

/// Waits until the server answers with a start time other than `before`'s.
async fn wait_for_restart(c: &Client, before: &Value) {
    for _ in 0..90 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if let Ok(now) = call(c, "GetServerStatus", &json!({})).await
            && vpnsmgr::checks::restarted(before, &now)
        {
            return;
        }
    }
    panic!("the server did not come back after its configuration was replaced");
}

/// Replaces the configuration through the "Configuration file" page's
/// method and waits for the server to restart with it.
async fn set_config(c: &Client, text: &str) {
    use base64::Engine;
    let before = call(c, "GetServerStatus", &json!({})).await.unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(text);
    call(c, "SetConfig", &json!({"FileData_bin": data}))
        .await
        .unwrap();
    wait_for_restart(c, &before).await;
}

/// Windows servers only: with SoftEther's own bridge driver (SeLow) turned
/// off and no WinPcap installed, the server asks for WinPcap, and the bridge
/// page shows the notice that offers to install it from SoftEther's files.
/// Restores the configuration afterwards.
#[tokio::test]
#[ignore]
async fn winpcap_notice_on_a_windows_server_without_its_driver() {
    use base64::Engine;
    let c = connect().await;
    let info = call(&c, "GetServerInfo", &json!({})).await.unwrap();
    if !info["OsProductName_str"]
        .as_str()
        .unwrap_or_default()
        .contains("Windows")
    {
        println!("not a Windows server: nothing to check");
        return;
    }
    let cfg = call(&c, "GetConfig", &json!({})).await.unwrap();
    let original = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(cfg["FileData_bin"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    let off = if original.contains("bool EnableSoftEtherKernelModeDriver true") {
        original.replace(
            "bool EnableSoftEtherKernelModeDriver true",
            "bool EnableSoftEtherKernelModeDriver false",
        )
    } else {
        let at = original.find("declare ServerConfiguration").unwrap();
        let brace = at + original[at..].find('{').unwrap() + 1;
        let mut s = original.clone();
        s.insert_str(brace, "\r\n\t\tbool EnableSoftEtherKernelModeDriver false");
        s
    };
    set_config(&c, &off).await;

    let support = call(&c, "GetBridgeSupport", &json!({})).await;
    // Put the configuration back before judging, so a failure leaves the
    // server as it was.
    set_config(&c, &original).await;
    let support = support.unwrap();
    println!("without SeLow: {support}");
    assert_eq!(support["IsWinPcapNeeded_bool"], true);

    let page = vpnsmgr::pages::local_bridges();
    let local = vpnsmgr::spec::Ctx {
        local: true,
        ..Default::default()
    };
    let notice = (page.notice.unwrap().text)(&local, &support).expect("a notice");
    println!("notice: {}", notice.text);
    assert!(notice.winpcap && notice.restart && notice.text.contains("WinPcap"));
    let remote = (page.notice.unwrap().text)(&vpnsmgr::spec::Ctx::default(), &support).unwrap();
    assert!(
        !remote.winpcap,
        "only a manager on the server computer installs it"
    );

    // The installer the notice's button runs, from the server's own files.
    if let Ok(ham) = std::env::var("VPNSMGR_TEST_HAMCORE") {
        assert!(vpnsmgr::hamcore::find_winpcap_installer(&[ham.into()]).is_some());
    }
    let back = call(&c, "GetBridgeSupport", &json!({})).await.unwrap();
    assert_eq!(back["IsWinPcapNeeded_bool"], false, "restored");
}
