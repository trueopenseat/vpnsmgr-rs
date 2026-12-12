//! What the dashboard shows: the server's identity and how busy it is.

use crate::spec::{get_str, get_u64};
use serde_json::Value;

/// Uptime text from a `GetServerStatus` result.
pub fn uptime(status: &Value) -> String {
    let start = softether_api::Dt(get_str(status, "StartTime_dt")).to_datetime();
    let now = softether_api::Dt(get_str(status, "CurrentTime_dt")).to_datetime();
    match (start, now) {
        (Some(s), Some(n)) if n >= s => {
            crate::format::duration((n - s).to_std().unwrap_or_default())
        }
        _ => "—".into(),
    }
}

pub fn status_rows(s: &Value) -> Vec<(&'static str, String)> {
    let n = |k| crate::format::count(get_u64(s, k));
    let b = |k| crate::format::bytes(get_u64(s, k));
    vec![
        ("Uptime", uptime(s)),
        (
            "Sessions",
            format!(
                "{} ({} local, {} remote)",
                n("NumSessionsTotal_u32"),
                n("NumSessionsLocal_u32"),
                n("NumSessionsRemote_u32")
            ),
        ),
        (
            "TCP connections",
            format!(
                "{} ({} local, {} remote)",
                n("NumTcpConnections_u32"),
                n("NumTcpConnectionsLocal_u32"),
                n("NumTcpConnectionsRemote_u32")
            ),
        ),
        (
            "Virtual hubs",
            format!(
                "{} ({} standalone, {} static, {} dynamic)",
                n("NumHubTotal_u32"),
                n("NumHubStandalone_u32"),
                n("NumHubStatic_u32"),
                n("NumHubDynamic_u32")
            ),
        ),
        ("Users", n("NumUsers_u32")),
        ("Groups", n("NumGroups_u32")),
        ("MAC address tables", n("NumMacTables_u32")),
        ("IP address tables", n("NumIpTables_u32")),
        (
            "Received",
            format!(
                "{} unicast, {} broadcast",
                b("Recv.UnicastBytes_u64"),
                b("Recv.BroadcastBytes_u64")
            ),
        ),
        (
            "Sent",
            format!(
                "{} unicast, {} broadcast",
                b("Send.UnicastBytes_u64"),
                b("Send.BroadcastBytes_u64")
            ),
        ),
        (
            "Memory",
            format!("{} used of {}", b("UsedMemory_u64"), b("TotalMemory_u64")),
        ),
        (
            "Physical memory",
            format!("{} used of {}", b("UsedPhys_u64"), b("TotalPhys_u64")),
        ),
    ]
}

pub fn info_rows(i: &Value, kind: &str) -> Vec<(&'static str, String)> {
    let s = |k| get_str(i, k);
    vec![
        ("Product", s("ServerProductName_str")),
        ("Version", s("ServerVersionString_str")),
        ("Build", s("ServerBuildInfoString_str")),
        ("Server type", kind.to_string()),
        ("Host name", s("ServerHostName_str")),
        (
            "Operating system",
            format!("{} {}", s("OsProductName_str"), s("OsVersion_str"))
                .trim()
                .to_string(),
        ),
        (
            "Kernel",
            format!("{} {}", s("KernelName_str"), s("KernelVersion_str"))
                .trim()
                .to_string(),
        ),
    ]
}
