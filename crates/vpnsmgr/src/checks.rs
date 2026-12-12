//! What the official manager does around its screens: the one-time "set up
//! IPsec?" question after connecting, and waiting for a restarted server.

use crate::spec::get_str;
use serde_json::{Value, json};

/// Methods used here rather than by a screen.
pub const METHODS: [&str; 2] = ["Debug", "Test"];

/// The official manager's question, asked once per server.
pub const IPSEC_QUESTION: &str = "This VPN Server can accept IPsec / L2TP / EtherIP / L2TPv3 \
compatible VPN clients and VPN routers: smartphones such as iPhone, iPad and Android, and the \
built-in VPN clients of macOS and Windows.\n\nDo you want to set up IPsec now? You can do it \
any time later on the IPsec / L2TP page.";

/// Whether to ask at all: as the official manager, on servers with IPsec
/// whose VPN Gate client support does not replace the question.
pub fn ask_ipsec(has: &dyn Fn(&str) -> bool) -> bool {
    has("b_support_ipsec") && !has("b_support_vgs_in_client")
}

/// `Debug` call that reads the server's "IPsec question shown" flag.
pub fn ipsec_flag_get() -> Value {
    json!({ "IntValue_u32": 8, "StrValue_str": "" })
}

/// `Debug` call that sets it, so the question is not asked again from any
/// manager.
pub fn ipsec_flag_set() -> Value {
    json!({ "IntValue_u32": 9, "StrValue_str": "1" })
}

/// Whether the flag read with [`ipsec_flag_get`] says it was already asked.
/// A failed read counts as asked, as in the official manager.
pub fn ipsec_already_asked(r: &Result<Value, String>) -> bool {
    match r {
        Ok(v) => {
            get_str(v, "StrValue_str")
                .trim()
                .parse::<u32>()
                .unwrap_or(1)
                != 0
        }
        Err(_) => true,
    }
}

/// Whether `host` is this computer, where the official manager installs
/// WinPcap for the server.
pub fn is_local(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost")
        || h.parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

/// The `Test` call that tells whether a restarted server answers again.
pub fn ping() -> Value {
    json!({ "IntValue_u32": 0, "Int64Value_u64": 0, "StrValue_str": "", "UniStrValue_utf": "" })
}

/// Whether the server whose `GetServerStatus` was `before` has restarted,
/// judging by `now`. The server restarts in the background a few seconds
/// after `RebootServer` returns, so answering `Test` alone proves nothing.
pub fn restarted(before: &Value, now: &Value) -> bool {
    let start = |v: &Value| v.get("StartTime_dt").cloned().unwrap_or(Value::Null);
    !start(now).is_null() && start(now) != start(before)
}

/// Restarts the VPN Server service and waits until the restarted server
/// answers, checking once after each `pause()`, at most `tries` times.
pub async fn restart_and_wait<F, P>(
    client: &softether_api::Client,
    pause: P,
    tries: u32,
) -> Result<(), String>
where
    P: Fn() -> F,
    F: std::future::Future<Output = ()>,
{
    use crate::ops::call;
    let before = call(client, "GetServerStatus", &json!({}))
        .await
        .unwrap_or(Value::Null);
    call(client, "RebootServer", &json!({ "IntValue_u32": 0 }))
        .await
        .map_err(|e| format!("The server did not restart: {e}"))?;
    for _ in 0..tries {
        pause().await;
        // `Test` as the official manager, then the start time to be sure
        // this is the restarted server.
        if call(client, "Test", &ping()).await.is_err() {
            continue;
        }
        if let Ok(now) = call(client, "GetServerStatus", &json!({})).await
            && restarted(&before, &now)
        {
            return Ok(());
        }
    }
    Err(
        "The server has not come back after the restart. Check the VPN Server service on \
         its computer."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipsec_question_once() {
        assert!(!ipsec_already_asked(&Ok(json!({"StrValue_str": "0"}))));
        assert!(ipsec_already_asked(&Ok(json!({"StrValue_str": "1"}))));
        assert!(ipsec_already_asked(&Err("Unsupported".into())));
        assert_eq!(ipsec_flag_get()["IntValue_u32"], 8);
        assert_eq!(ipsec_flag_set()["IntValue_u32"], 9);
        assert!(ask_ipsec(&|c| c == "b_support_ipsec"));
        assert!(!ask_ipsec(&|_| true));
        assert!(!ask_ipsec(&|_| false));
    }

    #[test]
    fn restart_is_seen_by_the_start_time() {
        let a = json!({"StartTime_dt": "2026-12-12T07:17:11.004Z"});
        let b = json!({"StartTime_dt": "2026-12-12T09:46:54.663Z"});
        assert!(!restarted(&a, &a));
        assert!(restarted(&a, &b));
        assert!(!restarted(&a, &json!({})));
    }

    #[test]
    fn local_hosts() {
        for h in [
            "localhost",
            "127.0.0.1",
            "127.1.2.3",
            "::1",
            "[::1]",
            "LocalHost",
        ] {
            assert!(is_local(h), "{h}");
        }
        for h in ["vpn.example.com", "10.0.0.1", "192.168.1.1"] {
            assert!(!is_local(h), "{h}");
        }
    }
}
