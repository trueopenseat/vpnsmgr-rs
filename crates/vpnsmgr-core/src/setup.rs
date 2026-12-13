//! Easy setup: the official manager's setup wizard as one form. The form is
//! turned into a list of RPC calls, run in order.

use crate::spec::{Field, get_bool, get_str, get_u64};
use serde_json::{Value, json};

pub const MODES: &[(u32, &str)] = &[
    (0, "Remote access VPN server"),
    (
        1,
        "Site-to-site VPN: accept connections from other sites (center)",
    ),
    (2, "Site-to-site VPN: connect to a center server (edge)"),
];

const REMOTE: u64 = 0;
const EDGE: u64 = 2;

/// The account name of the cascade an edge setup creates.
pub const CASCADE_NAME: &str = "Center";

/// One call of the plan, with a line describing it to the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub label: String,
    pub method: &'static str,
    pub params: Value,
}

pub fn fields(bridge: bool) -> Vec<Field> {
    let mut f = vec![Field::choice("mode", "Set this server up as", MODES)];
    if !bridge {
        f.push(
            Field::text("hub", "Virtual hub")
                .required()
                .lookup(&[crate::spec::HUBS])
                .help("A new name creates the hub; an existing one is set up."),
        );
        f.push(
            Field::bool("delete_others", "Delete every other virtual hub")
                .help("Starts from a clean server. The deleted hubs' users and settings are lost."),
        );
    }
    f.extend([
        Field::section("User for VPN clients and other sites"),
        Field::text("user", "User name").help("Leave empty to add users later."),
        Field::password("password", "Password"),
        Field::section("Network"),
        Field::bool(
            "securenat",
            "Enable SecureNAT (virtual NAT and DHCP server)",
        )
        .help("For remote access without a bridge: clients get addresses from the hub."),
        Field::text("bridge_nic", "Bridge to network adapter")
            .lookup(&[crate::spec::ADAPTERS])
            .help("Name of a physical adapter, as Local bridges lists it. Leave empty for none."),
        Field::section("Center server (edge only)"),
        Field::text("center_host", "Host name or IP address"),
        Field::int("center_port", "Port", 1, 65535),
        Field::text("center_hub", "Virtual hub on the center"),
        Field::text("center_user", "User name on the center"),
        Field::password("center_password", "Password on the center"),
    ]);
    f
}

/// The form's starting values.
pub fn defaults(bridge: bool) -> Value {
    json!({
        "mode": if bridge { EDGE } else { REMOTE },
        "hub": if bridge { "BRIDGE" } else { "VPN" },
        "delete_others": false,
        "user": "", "password": "",
        "securenat": false, "bridge_nic": "",
        "center_host": "", "center_port": 443, "center_hub": "VPN",
        "center_user": "", "center_password": "",
    })
}

/// The calls that carry out the form, given the hubs the server has now.
pub fn plan(v: &Value, existing_hubs: &[String], bridge: bool) -> Result<Vec<Step>, String> {
    let mode = get_u64(v, "mode");
    let hub = if bridge {
        "BRIDGE".to_string()
    } else {
        get_str(v, "hub").trim().to_string()
    };
    if hub.is_empty() {
        return Err("Enter a virtual hub name.".into());
    }
    let user = get_str(v, "user").trim().to_string();
    let password = get_str(v, "password");
    if !user.is_empty() && password.is_empty() {
        return Err("Enter a password for the user.".into());
    }
    let center_host = get_str(v, "center_host").trim().to_string();
    let center_hub = get_str(v, "center_hub").trim().to_string();
    let center_user = get_str(v, "center_user").trim().to_string();
    if mode == EDGE && (center_host.is_empty() || center_hub.is_empty() || center_user.is_empty()) {
        return Err("Enter the center server's host, virtual hub and user name.".into());
    }
    if bridge && mode != EDGE && !user.is_empty() {
        return Err("A VPN Bridge has no users: choose the edge setup.".into());
    }

    let same = |h: &String| h.eq_ignore_ascii_case(&hub);
    let mut steps = Vec::new();
    if !bridge && get_bool(v, "delete_others") {
        for h in existing_hubs.iter().filter(|h| !same(h)) {
            steps.push(Step {
                label: format!("Delete virtual hub {h}"),
                method: "DeleteHub",
                params: json!({ "HubName_str": h }),
            });
        }
    }
    if !existing_hubs.iter().any(same) {
        steps.push(Step {
            label: format!("Create virtual hub {hub}"),
            method: "CreateHub",
            params: json!({ "HubName_str": hub, "Online_bool": true, "HubType_u32": 0,
                "AdminPasswordPlainText_str": "" }),
        });
    }
    if !user.is_empty() && !bridge {
        steps.push(Step {
            label: format!("Create user {user}"),
            method: "CreateUser",
            params: json!({ "HubName_str": hub, "Name_str": user, "AuthType_u32": 1,
                "Auth_Password_str": password }),
        });
    }
    if get_bool(v, "securenat") {
        steps.push(Step {
            label: "Enable SecureNAT".into(),
            method: "EnableSecureNAT",
            params: json!({ "HubName_str": hub }),
        });
    }
    let nic = get_str(v, "bridge_nic").trim().to_string();
    if !nic.is_empty() {
        steps.push(Step {
            label: format!("Bridge {hub} to {nic}"),
            method: "AddLocalBridge",
            params: json!({ "DeviceName_str": nic, "HubNameLB_str": hub, "TapMode_bool": false }),
        });
    }
    if mode == EDGE {
        steps.push(Step {
            label: format!("Create cascade connection to {center_host}"),
            method: "CreateLink",
            params: json!({
                "HubName_Ex_str": hub, "AccountName_utf": CASCADE_NAME,
                "Hostname_str": center_host, "Port_u32": get_u64(v, "center_port").max(1),
                "HubName_str": center_hub, "AuthType_u32": 1,
                "Username_str": center_user, "PlainPassword_str": get_str(v, "center_password"),
                "MaxConnection_u32": 1, "UseEncrypt_bool": true, "UseCompress_bool": false,
                "HalfConnection_bool": false, "AdditionalConnectionInterval_u32": 1,
                "ConnectionDisconnectSpan_u32": 0,
            }),
        });
        steps.push(Step {
            label: "Bring the cascade connection online".into(),
            method: "SetLinkOnline",
            params: json!({ "HubName_str": hub, "AccountName_utf": CASCADE_NAME }),
        });
    }
    if steps.is_empty() {
        return Err("Nothing to do: the virtual hub already exists.".into());
    }
    Ok(steps)
}

/// The hub the setup configures.
pub fn hub_of(v: &Value, bridge: bool) -> String {
    if bridge {
        "BRIDGE".into()
    } else {
        get_str(v, "hub").trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn methods(s: &[Step]) -> Vec<&str> {
        s.iter().map(|s| s.method).collect()
    }

    #[test]
    fn remote_access_creates_hub_user_and_securenat() {
        let mut v = defaults(false);
        v["user"] = json!("alice");
        v["password"] = json!("pw");
        v["securenat"] = json!(true);
        let s = plan(&v, &["DEFAULT".into()], false).unwrap();
        assert_eq!(methods(&s), ["CreateHub", "CreateUser", "EnableSecureNAT"]);
        assert_eq!(s[0].params["HubName_str"], "VPN");
        assert_eq!(s[1].params["Auth_Password_str"], "pw");
    }

    #[test]
    fn delete_others_keeps_the_target_hub() {
        let mut v = defaults(false);
        v["delete_others"] = json!(true);
        v["hub"] = json!("vpn");
        let s = plan(&v, &["DEFAULT".into(), "VPN".into()], false).unwrap();
        assert_eq!(methods(&s), ["DeleteHub"]);
        assert_eq!(s[0].params["HubName_str"], "DEFAULT");
    }

    #[test]
    fn edge_creates_an_online_cascade() {
        let mut v = defaults(false);
        v["mode"] = json!(2);
        v["center_host"] = json!("hq.example.com");
        v["center_user"] = json!("branch");
        v["center_password"] = json!("s");
        v["bridge_nic"] = json!("eth1");
        let s = plan(&v, &[], false).unwrap();
        assert_eq!(
            methods(&s),
            ["CreateHub", "AddLocalBridge", "CreateLink", "SetLinkOnline"]
        );
        let link = &s[2].params;
        assert_eq!(link["HubName_Ex_str"], "VPN");
        assert_eq!(link["HubName_str"], "VPN");
        assert_eq!(link["Port_u32"], 443);
        assert_eq!(link["PlainPassword_str"], "s");
    }

    #[test]
    fn bridge_uses_the_bridge_hub() {
        let mut v = defaults(true);
        v["center_host"] = json!("hq");
        v["center_user"] = json!("b");
        let s = plan(&v, &["BRIDGE".into()], true).unwrap();
        assert_eq!(methods(&s), ["CreateLink", "SetLinkOnline"]);
        assert_eq!(s[0].params["HubName_Ex_str"], "BRIDGE");
        assert!(fields(true).iter().all(|f| f.key != "hub"));
    }

    #[test]
    fn incomplete_forms_are_refused() {
        let mut v = defaults(false);
        v["mode"] = json!(2);
        assert!(plan(&v, &[], false).unwrap_err().contains("center"));
        let mut v = defaults(false);
        v["user"] = json!("bob");
        assert!(plan(&v, &[], false).unwrap_err().contains("password"));
        let mut v = defaults(false);
        v["hub"] = json!(" ");
        assert!(plan(&v, &[], false).is_err());
        assert!(plan(&defaults(false), &["VPN".into()], false).is_err());
    }

    #[test]
    fn fields_have_defaults() {
        let d = defaults(false);
        for f in fields(false).iter().filter(|f| !f.key.is_empty()) {
            assert!(d.get(f.key).is_some(), "{}", f.key);
        }
    }
}
