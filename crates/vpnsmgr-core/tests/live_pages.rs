//! Every screen in the catalog against a real SoftEther VPN Server: each page
//! loads, every field and column it shows is in the real response, and each
//! settings and array page saves its own values back unchanged.
//!
//! `scripts/live-server.sh <dir> <password> 5555`, then
//! `VPNSMGR_LIVE_PASSWORD=<password> cargo test -p vpnsmgr-core --test live_pages -- --ignored --nocapture`

use serde_json::{Value, json};
use softether_api::{ApiError, Client, ClientConfig};
use vpnsmgr_core::pages::{hub_pages, l3_switch_pages, server_pages};
use vpnsmgr_core::session::ServerKind;
use vpnsmgr_core::spec::{self, Action, Ctx, FieldKind, Page};

const HUB: &str = "LIVEPAGES";
const L3: &str = "LIVEL3";

/// Puts something in every list, so row forms are exercised too.
async fn seed(c: &Client) {
    let ok = |r: Result<Value, String>, what: &str| {
        if let Err(e) = r {
            panic!("seeding {what}: {e}")
        }
    };
    let rule4 = json!({"Note_utf": "web", "Active_bool": true, "Priority_u32": 10, "Protocol_u32": 6,
        "SrcIpAddress_ip": "10.0.0.0", "SrcSubnetMask_ip": "255.0.0.0",
        "DestIpAddress_ip": "0.0.0.0", "DestSubnetMask_ip": "0.0.0.0",
        "DestPortStart_u32": 80, "DestPortEnd_u32": 80, "SrcUsername_str": "alice"});
    let rule6 = json!({"Note_utf": "v6", "Active_bool": true, "Priority_u32": 20, "Discard_bool": true,
        "IsIPv6_bool": true, "Protocol_u32": 58,
        "SrcIpAddress6_bin": "IAENuAAAAAAAAAAAAAAAAQ==", "SrcSubnetMask6_bin": "/////////////////////w==",
        "CheckSrcMac_bool": true, "SrcMacAddress_bin": "XhESIjNE", "SrcMacMask_bin": "////////",
        "Delay_u32": 10, "Jitter_u32": 5, "Loss_u32": 1});
    for r in [rule4, rule6] {
        ok(
            call(
                c,
                "AddAccess",
                &json!({"HubName_str": HUB, "AccessListSingle": [r]}),
            )
            .await,
            "access",
        );
    }
    ok(call(c, "CreateLink", &json!({"HubName_Ex_str": HUB, "AccountName_utf": "to-default",
        "Hostname_str": "127.0.0.1", "Port_u32": 5555, "HubName_str": "DEFAULT", "AuthType_u32": 2,
        "Username_str": "u", "PlainPassword_str": "p", "MaxConnection_u32": 1, "UseEncrypt_bool": true,
        "AdditionalConnectionInterval_u32": 1})).await, "cascade");
    ok(
        call(
            c,
            "AddCrl",
            &json!({"HubName_str": HUB, "CommonName_utf": "revoked", "Serial_bin": "AQID"}),
        )
        .await,
        "crl",
    );
    let cert = call(c, "GetServerCert", &json!({})).await.unwrap();
    ok(
        call(
            c,
            "AddCa",
            &json!({"HubName_str": HUB, "Cert_bin": cert["Cert_bin"]}),
        )
        .await,
        "ca",
    );
    ok(call(c, "SetAcList", &json!({"HubName_str": HUB, "ACList": [{"Id_u32": 1, "Priority_u32": 1,
        "Deny_bool": true, "IpAddress_ip": "192.168.9.0", "SubnetMask_ip": "255.255.255.0", "Masked_bool": true}]})).await, "ac");
    let _ = call(c, "DelL3Switch", &json!({"Name_str": L3})).await;
    ok(call(c, "AddL3Switch", &json!({"Name_str": L3})).await, "l3");
    ok(
        call(
            c,
            "AddL3If",
            &json!({"Name_str": L3, "HubName_str": HUB, "IpAddress_ip": "192.168.50.1",
        "SubnetMask_ip": "255.255.255.0"}),
        )
        .await,
        "l3 if",
    );
    ok(
        call(
            c,
            "AddL3Table",
            &json!({"Name_str": L3, "NetworkAddress_ip": "10.9.0.0", "SubnetMask_ip": "255.255.0.0",
        "GatewayAddress_ip": "192.168.50.254", "Metric_u32": 1}),
        )
        .await,
        "l3 route",
    );
    let _ = call(c, "DeleteEtherIpId", &json!({"Id_str": "livepages"})).await;
    ok(
        call(
            c,
            "AddEtherIpId",
            &json!({"Id_str": "livepages", "HubName_str": HUB, "UserName_str": "alice",
        "Password_str": "pw"}),
        )
        .await,
        "etherip",
    );
}

/// Pages whose Save would restart the server or needs a feature this build lacks.
/// Fields the server only sends when they have a value.
const ABSENT_WHEN_UNSET: &[&str] = &[
    "Ports_u32",      // cluster member ports, empty on a standalone server
    "CommonName_utf", // user auth-type specific
    "Serial_bin",
    "RadiusUsername_utf",
    "NtUsername_utf",
    "Msg_bin", // empty hub message
    // revoked-certificate entries carry only the fields that were set
    "Organization_utf",
    "Unit_utf",
    "Country_utf",
    "State_utf",
    "Local_utf",
    "DigestMD5_bin",
    "DigestSHA1_bin",
];

const NO_SAVE: &[&str] = &["Configuration file", "Clustering", "VPN Gate"];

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

async fn call(c: &Client, m: &str, p: &Value) -> Result<Value, String> {
    vpnsmgr_core::ops::call(c, m, p).await
}

/// The form's own values written back over `obj`, as Save would send them.
fn resave(fields: &[spec::Field], obj: &Value) -> Result<Value, String> {
    let inputs: Vec<_> = fields.iter().map(|f| spec::initial(f, obj)).collect();
    spec::apply(fields, obj, &inputs, true).map_err(|e| {
        e.iter()
            .map(|(i, m)| {
                format!(
                    "form rejects {}={} ({m})",
                    fields[*i].key,
                    spec::get(obj, fields[*i].key)
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    })
}

/// Fields an older server reports as 0 while unset and fills with its default
/// once saved, as it does for the official manager, which shows 0 as blank.
const ZERO_FILLED_ON_SAVE: &[&str] = &["RadiusRetryInterval_u32"];

/// Fields whose value differs between two reads of the same object.
fn changed(fields: &[spec::Field], before: &Value, after: &Value) -> Vec<String> {
    fields
        .iter()
        .filter(|f| {
            !matches!(
                f.kind,
                FieldKind::Section | FieldKind::Password | FieldKind::ReadOnly
            )
        })
        .filter(|f| spec::get(before, f.key) != spec::get(after, f.key))
        .filter(|f| !(ZERO_FILLED_ON_SAVE.contains(&f.key) && spec::get_u64(before, f.key) == 0))
        .map(|f| {
            format!(
                "{}: {} -> {}",
                f.key,
                spec::get(before, f.key),
                spec::get(after, f.key)
            )
        })
        .collect()
}

fn missing(fields: &[spec::Field], obj: &Value) -> Vec<&'static str> {
    fields
        .iter()
        .filter(|f| {
            !matches!(
                f.kind,
                FieldKind::Section | FieldKind::Password | FieldKind::File
            )
        })
        .filter(|f| f.applies_to(obj))
        .filter(|f| !ABSENT_WHEN_UNSET.contains(&f.key))
        // The server leaves out false flags such as UsePolicy_bool.
        .filter(|f| f.kind != FieldKind::Bool)
        .filter(|f| spec::get(obj, f.key).is_null())
        // A user or group without its own policy has no policy fields.
        .filter(|f| !(f.key.starts_with("policy:") && !spec::get_bool(obj, "UsePolicy_bool")))
        .map(|f| f.key)
        .collect()
}

#[tokio::test]
#[ignore]
async fn every_page_loads_and_saves() {
    let c = connect().await;
    let _ = call(&c, "DeleteHub", &json!({"HubName_str": HUB})).await;
    call(
        &c,
        "CreateHub",
        &json!({"HubName_str": HUB, "Online_bool": true, "AdminPasswordPlainText_str": "x"}),
    )
    .await
    .unwrap();
    let mut user = json!({"HubName_str": HUB, "Name_str": "alice", "AuthType_u32": 1, "Auth_Password_str": "pw"});
    user["UsePolicy_bool"] = json!(true);
    for (k, v) in vpnsmgr_core::pages::default_policy().as_object().unwrap() {
        user[k] = v.clone();
    }
    call(&c, "CreateUser", &user).await.unwrap();
    call(
        &c,
        "CreateGroup",
        &json!({"HubName_str": HUB, "Name_str": "staff"}),
    )
    .await
    .unwrap();
    seed(&c).await;

    let ctx = Ctx {
        hub: Some(HUB.into()),
        ..Default::default()
    };
    let server_ctx = Ctx::default();
    let l3_ctx = Ctx {
        hub: Some(L3.into()),
        ..Default::default()
    };
    let mut problems: Vec<String> = vec![];
    let mut checked = 0;

    let caps: Vec<String> =
        vpnsmgr_core::ops::rows(&call(&c, "GetCaps", &json!({})).await.unwrap(), "CapsList")
            .iter()
            .filter(|c| spec::get_u64(c, "CapsValue_u32") != 0)
            .map(|c| spec::get_str(c, "CapsName_str"))
            .collect();
    let has = |n: &str| caps.iter().any(|c| c == n);
    let pages: Vec<(&str, Page, &Ctx)> = server_pages(ServerKind::Standalone, false, &has)
        .into_iter()
        .map(|(n, p)| (n, p, &server_ctx))
        .chain(
            hub_pages(ServerKind::Standalone, &has)
                .into_iter()
                .map(|(n, p)| (n, p, &ctx)),
        )
        .chain(l3_switch_pages().into_iter().map(|(n, p)| (n, p, &l3_ctx)))
        .collect();

    for (name, page, ctx) in pages {
        checked += 1;
        match &page {
            Page::List(p) => {
                let r = match call(&c, p.method, &(p.params)(ctx, &Value::Null)).await {
                    Ok(r) => r,
                    // Tagged VLAN works only on Windows servers; elsewhere the
                    // server says so, and the page shows that answer.
                    Err(e) if p.method == "EnumEthVLan" && e.contains("(error 33)") => {
                        println!("{name}: unsupported on this server, as expected");
                        continue;
                    }
                    Err(e) => {
                        problems.push(format!("{name}: {} failed: {e}", p.method));
                        continue;
                    }
                };
                let rows = vpnsmgr_core::ops::rows(&r, p.rows);
                if r.get(p.rows).is_none() {
                    problems.push(format!("{name}: result has no {}", p.rows));
                }
                if let Some(row) = rows.first() {
                    for col in &p.columns {
                        for k in &col.keys {
                            if spec::get(row, k).is_null() {
                                problems.push(format!("{name}: rows have no {k}"));
                            }
                        }
                    }
                }
                // Row edit forms: read, then write back unchanged.
                if let Some(row) = rows.first() {
                    for a in &p.actions {
                        if let Action::Edit {
                            get,
                            set,
                            form,
                            key,
                            label,
                        } = a
                        {
                            match call(&c, get, &key(ctx, row)).await {
                                Ok(obj) => {
                                    let obj = form.with_defaults(obj);
                                    for k in missing(&form.fields, &obj) {
                                        problems
                                            .push(format!("{name} / {label}: {get} has no {k}"));
                                    }
                                    let obj = spec::merge(obj, &key(ctx, row));
                                    let v = match resave(&form.fields, &obj) {
                                        Ok(v) => v,
                                        Err(e) => {
                                            problems.push(format!("{name} / {label}: {e}"));
                                            continue;
                                        }
                                    };
                                    if let Err(e) = call(&c, set, &v).await {
                                        problems.push(format!(
                                            "{name} / {label}: {set} unchanged failed: {e}"
                                        ));
                                        continue;
                                    }
                                    // A CRL entry's key is its address on the server; saving replaces it.
                                    if *set == "SetCrl" {
                                        continue;
                                    }
                                    let after = match call(&c, get, &key(ctx, row)).await {
                                        Ok(a) => a,
                                        Err(e) => {
                                            problems.push(format!(
                                                "{name} / {label}: after save, {get} failed: {e}"
                                            ));
                                            continue;
                                        }
                                    };
                                    let after =
                                        spec::merge(form.with_defaults(after), &key(ctx, row));
                                    for d in changed(&form.fields, &obj, &after) {
                                        problems.push(format!(
                                            "{name} / {label}: saving unchanged altered {d}"
                                        ));
                                    }
                                }
                                Err(e) => {
                                    problems.push(format!("{name} / {label}: {get} failed: {e}"))
                                }
                            }
                        }
                    }
                }
            }
            Page::Settings(p) => {
                let r = match call(&c, p.get, &(p.params)(ctx, &Value::Null)).await {
                    Ok(r) => r,
                    Err(e) => {
                        problems.push(format!("{name}: {} failed: {e}", p.get));
                        continue;
                    }
                };
                for k in missing(&p.fields, &r) {
                    problems.push(format!("{name}: {} has no {k}", p.get));
                }
                if let Some(set) = p.set
                    && !NO_SAVE.contains(&name)
                {
                    let r = spec::merge(r, &(p.params)(ctx, &Value::Null));
                    let v = match resave(&p.fields, &r) {
                        Ok(v) => v,
                        Err(e) => {
                            problems.push(format!("{name}: {e}"));
                            continue;
                        }
                    };
                    if let Err(e) = call(&c, set, &v).await {
                        problems.push(format!("{name}: {set} unchanged failed: {e}"));
                        continue;
                    }
                    let after = call(&c, p.get, &(p.params)(ctx, &Value::Null))
                        .await
                        .unwrap();
                    let after = spec::merge(after, &(p.params)(ctx, &Value::Null));
                    for d in changed(&p.fields, &r, &after) {
                        problems.push(format!("{name}: saving unchanged altered {d}"));
                    }
                }
            }
            Page::Array(p) => {
                let r = match call(&c, p.get, &(p.params)(ctx, &Value::Null)).await {
                    Ok(r) => r,
                    Err(e) => {
                        problems.push(format!("{name}: {} failed: {e}", p.get));
                        continue;
                    }
                };
                let mut items = vpnsmgr_core::ops::rows(&r, p.array);
                // Edit each item through its form, as the page would.
                for it in items.iter_mut() {
                    match resave(&p.item_form.fields, it) {
                        Ok(v) => *it = v,
                        Err(e) => problems.push(format!("{name}: {e}")),
                    }
                }
                let mut base = r.clone();
                base["HubName_str"] = json!(HUB);
                let v = vpnsmgr_core::ops::with_array(&base, p.array, &items);
                if let Err(e) = call(&c, p.set, &v).await {
                    problems.push(format!("{name}: {} unchanged failed: {e}", p.set));
                    continue;
                }
                let before = vpnsmgr_core::ops::rows(&r, p.array);
                let after = call(&c, p.get, &(p.params)(ctx, &Value::Null))
                    .await
                    .unwrap();
                let after = vpnsmgr_core::ops::rows(&after, p.array);
                let strip = |v: &[Value]| -> Vec<Value> {
                    v.iter()
                        .map(|i| {
                            let mut i = i.clone();
                            if let Some(o) = i.as_object_mut() {
                                o.remove("Id_u32");
                                o.remove("UniqueId_u32");
                                o.remove("CreatedTime_dt");
                                o.remove("UpdatedTime_dt");
                            }
                            i
                        })
                        .collect()
                };
                if strip(&before) != strip(&after) {
                    problems.push(format!(
                        "{name}: saving unchanged altered the list\nbefore {}\nafter  {}",
                        serde_json::to_string(&strip(&before)).unwrap(),
                        serde_json::to_string(&strip(&after)).unwrap()
                    ));
                }
            }
        }
    }

    // Read-only actions everywhere; state-changing ones only inside the test hub and switch.
    let pages: Vec<(&str, Page, &Ctx)> = server_pages(ServerKind::Standalone, false, &has)
        .into_iter()
        .map(|(n, p)| (n, p, &server_ctx))
        .chain(
            hub_pages(ServerKind::Standalone, &has)
                .into_iter()
                .map(|(n, p)| (n, p, &ctx)),
        )
        .chain(l3_switch_pages().into_iter().map(|(n, p)| (n, p, &l3_ctx)))
        .collect();
    let mut ran = 0;
    for (name, page, ctx) in &pages {
        let (actions, rows) = match page {
            Page::List(p) => {
                let r = call(&c, p.method, &(p.params)(ctx, &Value::Null))
                    .await
                    .unwrap_or_default();
                (&p.actions, vpnsmgr_core::ops::rows(&r, p.rows))
            }
            Page::Settings(p) => (&p.actions, vec![]),
            Page::Array(_) => continue,
        };
        let in_test_scope = ctx.hub.is_some();
        for a in actions.iter() {
            let row = rows.first().cloned().unwrap_or(Value::Null);
            if a.needs_row() && row.is_null() {
                continue;
            }
            let label = a.label();
            let result = match a {
                Action::Details { method, key, .. } => {
                    call(&c, method, &key(ctx, &row)).await.map(|_| ())
                }
                Action::SaveFile {
                    method,
                    params,
                    bin_key,
                    chunked,
                    ..
                } => {
                    let p = params(ctx, &row);
                    let r = if *chunked {
                        vpnsmgr_core::ops::read_chunked(&c, method, &p, bin_key).await
                    } else {
                        vpnsmgr_core::ops::read_bin(&c, method, &p, bin_key).await
                    };
                    match r {
                        Ok(b) if b.is_empty() => Err("empty file".to_string()),
                        Ok(_) => Ok(()),
                        Err(e) => Err(e),
                    }
                }
                Action::Export {
                    method,
                    params,
                    build,
                    ..
                } => match call(&c, method, &params(ctx, &row)).await {
                    Ok(v) => build(&v, &json!({"password": "pw"})).and_then(|files| {
                        if files.iter().all(|(_, d)| !d.is_empty()) {
                            Ok(())
                        } else {
                            Err("empty export".into())
                        }
                    }),
                    Err(e) => Err(e),
                },
                Action::Related {
                    method,
                    params,
                    rows: key,
                    columns,
                    keep,
                    title,
                    ..
                } => match call(&c, method, &params(ctx, &row)).await {
                    Ok(v) => {
                        let _ = title(&row);
                        let shown = spec::related_rows(&v, key, &row, *keep);
                        for r in &shown {
                            for col in columns() {
                                for k in col.keys {
                                    assert!(!spec::get(r, k).is_null(), "{name}/{label}: {k}");
                                }
                            }
                        }
                        Ok(())
                    }
                    Err(e) => Err(e),
                },
                Action::Call { method, params, .. } if in_test_scope => {
                    call(&c, method, &params(ctx, &row)).await.map(|_| ())
                }
                _ => continue,
            };
            ran += 1;
            match result {
                // The test turned the cascade off just before; the server says so.
                Err(e) if label == "Status" && e.contains("(error 61)") => {}
                Err(e) => problems.push(format!("{name} / {label}: {e}")),
                Ok(()) => {}
            }
        }
    }
    // Deletes last: each must remove the row it was given.
    for (name, page, ctx) in &pages {
        let Page::List(p) = page else { continue };
        if ctx.hub.is_none() {
            continue;
        }
        for a in &p.actions {
            let Action::Delete {
                method, key, label, ..
            } = a
            else {
                continue;
            };
            let r = call(&c, p.method, &(p.params)(ctx, &Value::Null))
                .await
                .unwrap();
            let rows = vpnsmgr_core::ops::rows(&r, p.rows);
            let Some(row) = rows.first() else { continue };
            ran += 1;
            if let Err(e) = call(&c, method, &key(ctx, row)).await {
                problems.push(format!("{name} / {label}: {e}"));
                continue;
            }
            let r = call(&c, p.method, &(p.params)(ctx, &Value::Null))
                .await
                .unwrap();
            if vpnsmgr_core::ops::rows(&r, p.rows).len() != rows.len() - 1 {
                problems.push(format!("{name} / {label}: the row is still there"));
            }
        }
    }
    println!("ran {ran} actions");

    let _ = call(&c, "DelL3Switch", &json!({"Name_str": L3})).await;
    let _ = call(&c, "DeleteEtherIpId", &json!({"Id_str": "livepages"})).await;
    let _ = call(&c, "DeleteHub", &json!({"HubName_str": HUB})).await;
    println!("checked {checked} pages");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// Windows servers only (it says so and returns elsewhere): local bridges and
/// Tagged VLAN, which only a Windows server answers in full.
#[tokio::test]
#[ignore]
async fn windows_bridge_and_tagged_vlan() {
    let c = connect().await;
    let info = call(&c, "GetServerInfo", &json!({})).await.unwrap();
    let os = spec::get_str(&info, "OsProductName_str").to_string();
    if !os.contains("Windows") {
        println!("server runs on {os:?}, not Windows: nothing to check");
        return;
    }
    println!("server runs on {os}");
    let local = Ctx {
        local: true,
        ..Default::default()
    };

    // The bridge page's notice, from the server's own answer.
    let bridges = vpnsmgr_core::pages::local_bridges();
    let support = call(&c, "GetBridgeSupport", &json!({})).await.unwrap();
    println!("GetBridgeSupport: {support}");
    assert!(spec::get_bool(&support, "IsBridgeSupportedOs_bool"));
    let notice = (bridges.notice.as_ref().unwrap().text)(&local, &support);
    println!("notice: {notice:?}");
    assert_eq!(
        notice.as_ref().is_some_and(|n| n.winpcap),
        spec::get_bool(&support, "IsWinPcapNeeded_bool")
    );

    // Adapters a bridge can use.
    let eth = call(&c, "EnumEthernet", &json!({})).await.unwrap();
    let devices = vpnsmgr_core::ops::rows(&eth, "EthList");
    println!("EnumEthernet: {devices:?}");

    // Tagged VLAN: answered, not refused as on other systems.
    let vlan_page = vpnsmgr_core::pages::tagged_vlan();
    let vlan = call(&c, "EnumEthVLan", &json!({}))
        .await
        .expect("a Windows server answers EnumEthVLan");
    let rows = vpnsmgr_core::ops::rows(&vlan, vlan_page.rows);
    println!("EnumEthVLan: {rows:?}");
    for row in &rows {
        for col in &vlan_page.columns {
            for k in &col.keys {
                assert!(!spec::get(row, k).is_null(), "Tagged VLAN rows have no {k}");
            }
        }
    }
    // Changing it rewrites the adapter's driver settings and resets it, which
    // would cut a CI runner off; only when asked.
    if std::env::var("VPNSMGR_LIVE_VLAN_TOGGLE").is_ok()
        && let Some(row) = rows.iter().find(|r| spec::get_bool(r, "Support_bool"))
    {
        let name = spec::get_str(row, "DeviceName_str");
        let was = spec::get_bool(row, "Enabled_bool");
        for on in [!was, was] {
            call(
                &c,
                "SetEnableEthVLan",
                &json!({"StrValue_str": name, "IntValue_u32": on as u32}),
            )
            .await
            .unwrap();
        }
    }

    // A bridge to the first adapter: created, listed, deleted.
    if let Some(dev) = devices.first() {
        let dev = spec::get_str(dev, "DeviceName_str").to_string();
        let hub = "WINBRIDGE";
        let _ = call(&c, "DeleteHub", &json!({"HubName_str": hub})).await;
        call(
            &c,
            "CreateHub",
            &json!({"HubName_str": hub, "Online_bool": true}),
        )
        .await
        .unwrap();
        let add = json!({"HubNameLB_str": hub, "DeviceName_str": dev, "TapMode_bool": false});
        let spec::Action::Form { form, .. } = &bridges.actions[0] else {
            panic!("the bridge page's first action is Create")
        };
        println!(
            "warning before creating: {:?}",
            (form.confirm.unwrap())(&local, &add)
        );
        call(&c, "AddLocalBridge", &add).await.unwrap();
        let list = call(&c, "EnumLocalBridge", &json!({})).await.unwrap();
        let rows = vpnsmgr_core::ops::rows(&list, bridges.rows);
        println!("EnumLocalBridge: {rows:?}");
        let row = rows
            .iter()
            .find(|r| spec::get_str(r, "HubNameLB_str") == hub)
            .expect("the new bridge is listed");
        for col in &bridges.columns {
            for k in &col.keys {
                assert!(!spec::get(row, k).is_null(), "bridge rows have no {k}");
            }
        }
        call(
            &c,
            "DeleteLocalBridge",
            &json!({"HubNameLB_str": hub, "DeviceName_str": dev}),
        )
        .await
        .unwrap();
        let _ = call(&c, "DeleteHub", &json!({"HubName_str": hub})).await;
    }
}
