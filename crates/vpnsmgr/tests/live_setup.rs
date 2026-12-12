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
