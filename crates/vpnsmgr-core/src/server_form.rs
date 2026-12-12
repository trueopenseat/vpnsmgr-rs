//! The add/edit server form, shared by the desktop and Android apps, and the
//! questions asked about a server's certificate.

use crate::config::{ProxyType, ServerProfile};
use crate::connect_flow;
use crate::spec::{Field, get_bool, get_str, get_u64};
use serde_json::{Value, json};

/// Fields of the add/edit server dialog.
pub fn server_fields() -> Vec<Field> {
    vec![
        Field::text("name", "Name").required(),
        Field::text("host", "Host name or IP address").required(),
        Field::int("port", "Port", 1, 65535)
            .required()
            .help("443, 992, 1194 or 5555 on a default install."),
        Field::bool("hub_admin", "Log in as a virtual hub administrator"),
        Field::text("hub", "Virtual hub name").help("Only for a hub administrator login."),
        Field::bool(
            "save_password",
            "Remember the password in the system keychain",
        ),
        Field::section("Proxy"),
        Field::choice("proxy_type", "Connect", PROXY_TYPES),
        Field::text("proxy_host", "Proxy host name or IP address"),
        Field::int("proxy_port", "Proxy port", 1, 65535),
        Field::text("proxy_user", "Proxy user name")
            .help("Leave empty if the proxy needs no login."),
        Field::password("proxy_password", "Proxy password").help("Kept in the system keychain."),
    ]
}

const PROXY_TYPES: &[(u32, &str)] = &[
    (0, "Directly"),
    (1, "Through an HTTP proxy"),
    (2, "Through a SOCKS4 proxy"),
    (3, "Through a SOCKS5 proxy"),
];

fn proxy_type_index(t: ProxyType) -> u32 {
    match t {
        ProxyType::Direct => 0,
        ProxyType::Http => 1,
        ProxyType::Socks4 => 2,
        ProxyType::Socks5 => 3,
    }
}

pub fn profile_to_form(p: &ServerProfile, proxy_password: &str) -> Value {
    json!({
        "name": p.name, "host": p.host, "port": p.port,
        "hub_admin": p.hub.as_deref().is_some_and(|h| !h.is_empty()),
        "hub": p.hub.clone().unwrap_or_default(),
        "save_password": p.save_password,
        "proxy_type": proxy_type_index(p.proxy_type),
        "proxy_host": p.proxy_host, "proxy_port": p.proxy_port,
        "proxy_user": p.proxy_user, "proxy_password": proxy_password,
    })
}

/// The profile a submitted dialog describes, or the errors to show.
pub fn form_to_profile(v: &Value, mut base: ServerProfile) -> Result<ServerProfile, String> {
    let port = get_u64(v, "port").to_string();
    let hub_admin = get_bool(v, "hub_admin");
    let errs = connect_flow::validate(
        &get_str(v, "name"),
        &get_str(v, "host"),
        &port,
        hub_admin,
        &get_str(v, "hub"),
    );
    if !errs.is_empty() {
        return Err(errs.iter().map(|e| e.1).collect::<Vec<_>>().join(" "));
    }
    let proxy_type = match get_u64(v, "proxy_type") {
        1 => ProxyType::Http,
        2 => ProxyType::Socks4,
        3 => ProxyType::Socks5,
        _ => ProxyType::Direct,
    };
    let proxy_host = get_str(v, "proxy_host").trim().to_string();
    if proxy_type != ProxyType::Direct && proxy_host.is_empty() {
        return Err("Enter the proxy host name.".into());
    }
    base.proxy_type = proxy_type;
    base.proxy_host = proxy_host;
    base.proxy_port = (get_u64(v, "proxy_port") as u16).max(1);
    base.proxy_user = get_str(v, "proxy_user").trim().to_string();
    let host = get_str(v, "host").trim().to_string();
    if host != base.host || get_u64(v, "port") as u16 != base.port {
        // A different server: its certificate must be confirmed again.
        base.pinned_fingerprint = None;
    }
    base.name = get_str(v, "name").trim().to_string();
    base.host = host;
    base.port = get_u64(v, "port") as u16;
    base.hub = hub_admin.then(|| get_str(v, "hub").trim().to_string());
    base.save_password = get_bool(v, "save_password");
    Ok(base)
}

/// The question asked on the first connection to a server.
pub fn trust_question(fingerprint: &str) -> String {
    format!(
        "This is the first connection to this server. Its certificate's SHA-256 fingerprint is:\n\n{fingerprint}\n\nCompare it with the server's certificate (Encryption page, or the server console) before trusting it. It is remembered for this server."
    )
}

/// The warning shown when a server presents a different certificate.
pub fn changed_warning(pinned: &str, presented: &str) -> String {
    format!(
        "The certificate this server presented is not the one you trusted before.\n\nTrusted: {pinned}\nPresented: {presented}\n\nThis happens when the certificate was replaced or regenerated, but it can also mean someone is intercepting the connection. Only continue if you know the certificate was changed."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_form_round_trips_a_profile() {
        let mut p = ServerProfile::new("vpn.example.com");
        p.port = 5555;
        p.hub = Some("HUB".into());
        p.pinned_fingerprint = Some("AA".into());
        let v = profile_to_form(&p, "");
        let back = form_to_profile(&v, p.clone()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn server_form_round_trips_a_proxy() {
        let mut p = ServerProfile::new("a");
        p.proxy_type = ProxyType::Socks4;
        p.proxy_host = "proxy".into();
        p.proxy_port = 1080;
        p.proxy_user = "u".into();
        let v = profile_to_form(&p, "pw");
        assert_eq!(v["proxy_password"], "pw");
        assert_eq!(form_to_profile(&v, p.clone()).unwrap(), p);
    }

    #[test]
    fn proxy_needs_a_host() {
        let p = ServerProfile::new("a");
        let mut v = profile_to_form(&p, "");
        v["proxy_type"] = json!(1);
        assert!(form_to_profile(&v, p).unwrap_err().contains("proxy host"));
    }

    #[test]
    fn changing_host_forgets_the_pinned_certificate() {
        let mut p = ServerProfile::new("a");
        p.pinned_fingerprint = Some("AA".into());
        let mut v = profile_to_form(&p, "");
        v["host"] = json!("b");
        assert_eq!(form_to_profile(&v, p).unwrap().pinned_fingerprint, None);
    }

    #[test]
    fn hub_admin_needs_a_hub() {
        let p = ServerProfile::new("a");
        let mut v = profile_to_form(&p, "");
        v["hub_admin"] = json!(true);
        assert!(
            form_to_profile(&v, p.clone())
                .unwrap_err()
                .contains("virtual hub")
        );
        v["hub_admin"] = json!(false);
        v["hub"] = json!("X");
        assert_eq!(form_to_profile(&v, p).unwrap().hub, None);
    }

    #[test]
    fn server_fields_match_form_keys() {
        let keys: Vec<_> = server_fields()
            .iter()
            .map(|f| f.key)
            .filter(|k| !k.is_empty())
            .collect();
        let v = profile_to_form(&ServerProfile::new("a"), "");
        for k in keys {
            assert!(v.get(k).is_some(), "{k}");
        }
    }
}
