//! Live tests against a real SoftEther VPN Server.
//! Run `scripts/live-server.sh <dir> <password> 5555` first, then:
//! `VPNSMGR_LIVE_PASSWORD=<password> cargo test -p softether-api --test live -- --ignored`

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use softether_api::types::*;
use softether_api::{ApiError, Client, ClientConfig};

fn config() -> ClientConfig {
    let host = std::env::var("VPNSMGR_LIVE_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("VPNSMGR_LIVE_PORT")
        .map(|p| p.parse().unwrap())
        .unwrap_or(5555);
    ClientConfig {
        password: std::env::var("VPNSMGR_LIVE_PASSWORD").expect("VPNSMGR_LIVE_PASSWORD"),
        ..ClientConfig::new(host, port)
    }
}

async fn connect() -> Client {
    let rt = tokio::runtime::Handle::current();
    let first = Client::new(config(), rt.clone()).unwrap();
    let fp = match first.get_server_info().await {
        Err(ApiError::UntrustedCertificate { fingerprint }) => fingerprint,
        other => panic!("expected untrusted certificate first, got {other:?}"),
    };
    Client::new(
        ClientConfig {
            pinned_fingerprint: Some(fp),
            ..config()
        },
        rt,
    )
    .unwrap()
}

/// Calls `method` raw, decodes into `T`, and checks re-encoding loses nothing.
async fn check<T: Serialize + DeserializeOwned + Send + 'static>(
    c: &Client,
    method: &str,
    hub: bool,
) {
    let params = if hub {
        json!({"HubName_str": "DEFAULT"})
    } else {
        json!({})
    };
    let raw: Value = match c.call(method, &params).await {
        Ok(v) => v,
        // Not every feature exists on every build/OS (e.g. Azure, IPsec on some platforms).
        Err(ApiError::Rpc { code, message }) => {
            eprintln!("{method}: server error {code} {message} (skipped)");
            return;
        }
        Err(e) => panic!("{method}: {e:?}"),
    };
    let t: T = serde_json::from_value(raw.clone()).unwrap_or_else(|e| panic!("{method}: {e}"));
    let back = serde_json::to_value(&t).unwrap();
    for (k, v) in raw.as_object().unwrap() {
        assert_eq!(
            back.get(k),
            Some(v),
            "{method}: field {k} changed on round-trip"
        );
    }
}

#[tokio::test]
#[ignore]
async fn core_calls() {
    let c = connect().await;
    let info = c.get_server_info().await.unwrap();
    assert!(!info.server_product_name.is_empty());
    let hubs = c.enum_hub().await.unwrap();
    assert!(hubs.hub_list.iter().any(|h| h.hub_name == "DEFAULT"));
    let caps = c.get_caps().await.unwrap();
    assert!(!caps.caps_list.is_empty());

    let _ = c
        .delete_hub(&DeleteHub {
            hub_name: "LIVETEST".into(),
            ..Default::default()
        })
        .await;
    c.create_hub(&CreateHub {
        hub_name: "LIVETEST".into(),
        online: true,
        admin_password_plain_text: "x".into(),
        ..Default::default()
    })
    .await
    .unwrap();
    let got = c
        .get_hub(&CreateHub {
            hub_name: "LIVETEST".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(got.online);
    c.delete_hub(&DeleteHub {
        hub_name: "LIVETEST".into(),
        ..Default::default()
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore]
async fn wrong_password_is_auth_failed() {
    let c = connect().await;
    let _ = c.get_server_info().await.unwrap();
    let rt = tokio::runtime::Handle::current();
    let fp = match Client::new(config(), rt.clone())
        .unwrap()
        .test(&Test::default())
        .await
    {
        Err(ApiError::UntrustedCertificate { fingerprint }) => fingerprint,
        o => panic!("{o:?}"),
    };
    let bad = ClientConfig {
        password: "wrong".into(),
        pinned_fingerprint: Some(fp),
        ..config()
    };
    let err = Client::new(bad, rt)
        .unwrap()
        .get_server_info()
        .await
        .unwrap_err();
    assert_eq!(err, ApiError::AuthFailed);
}

#[tokio::test]
#[ignore]
async fn all_readonly_calls_decode() {
    let c = connect().await;
    check::<ServerInfo>(&c, "GetServerInfo", false).await;
    check::<ServerStatus>(&c, "GetServerStatus", false).await;
    check::<ListenerList>(&c, "EnumListener", false).await;
    check::<Farm>(&c, "GetFarmSetting", false).await;
    check::<EnumFarm>(&c, "EnumFarmMember", false).await;
    check::<FarmConnectionStatus>(&c, "GetFarmConnectionStatus", false).await;
    check::<Str>(&c, "GetServerCipher", false).await;
    check::<CreateHub>(&c, "GetHub", true).await;
    check::<EnumHub>(&c, "EnumHub", false).await;
    check::<EnumConnection>(&c, "EnumConnection", false).await;
    check::<HubStatus>(&c, "GetHubStatus", true).await;
    check::<HubLog>(&c, "GetHubLog", true).await;
    check::<HubEnumCA>(&c, "EnumCa", true).await;
    check::<HubGetCA>(&c, "GetCa", true).await;
    check::<EnumLink>(&c, "EnumLink", true).await;
    check::<EnumAccessList>(&c, "EnumAccess", true).await;
    check::<EnumUser>(&c, "EnumUser", true).await;
    check::<EnumGroup>(&c, "EnumGroup", true).await;
    check::<EnumSession>(&c, "EnumSession", true).await;
    check::<EnumMacTable>(&c, "EnumMacTable", true).await;
    check::<EnumIpTable>(&c, "EnumIpTable", true).await;
    check::<Keep>(&c, "GetKeep", false).await;
    check::<VhOption>(&c, "GetSecureNATOption", false).await;
    check::<EnumNat>(&c, "EnumNAT", true).await;
    check::<EnumDhcp>(&c, "EnumDHCP", true).await;
    check::<NatStatus>(&c, "GetSecureNATStatus", true).await;
    check::<EnumEth>(&c, "EnumEthernet", false).await;
    check::<EnumLocalBridge>(&c, "EnumLocalBridge", false).await;
    check::<BridgeSupport>(&c, "GetBridgeSupport", false).await;
    check::<Capslist>(&c, "GetCaps", false).await;
    check::<Config>(&c, "GetConfig", false).await;
    check::<AdminOption>(&c, "GetHubAdminOptions", true).await;
    check::<AdminOption>(&c, "GetHubExtOptions", true).await;
    check::<EnumL3Sw>(&c, "EnumL3Switch", false).await;
    check::<EnumCrl>(&c, "EnumCrl", true).await;
    check::<Crl>(&c, "GetCrl", true).await;
    check::<AcList>(&c, "GetAcList", true).await;
    check::<EnumLogFile>(&c, "EnumLogFile", false).await;
    check::<SyslogSetting>(&c, "GetSysLog", false).await;
    check::<Msg>(&c, "GetHubMsg", true).await;
    check::<Msg>(&c, "GetAdminMsg", true).await;
    check::<IPsecServices>(&c, "GetIPsecServices", false).await;
    check::<EnumEtherIpId>(&c, "EnumEtherIpId", false).await;
    check::<OpenVpnSstpConfig>(&c, "GetOpenVpnSstpConfig", false).await;
    check::<DDnsClientStatus>(&c, "GetDDnsClientStatus", false).await;
    check::<SpecialListener>(&c, "GetSpecialListener", false).await;
    check::<AzureStatus>(&c, "GetAzureStatus", false).await;
    check::<InternetSetting>(&c, "GetDDnsInternetSetting", false).await;
    check::<VgsConfig>(&c, "GetVgsConfig", false).await;
}
