//! RPC operations the views run, kept free of UI code so they can be tested.

use crate::messages::user_message;
use crate::spec::{get, get_bin};
use serde_json::{Value, json};
use softether_api::Client;

/// Calls `method` with `params`; errors come back as text for the user.
pub async fn call(client: &Client, method: &str, params: &Value) -> Result<Value, String> {
    client
        .call::<Value, Value>(method, params)
        .await
        .map_err(|e| user_message(&e))
}

/// The array `key` of a result, or nothing.
pub fn rows(result: &Value, key: &str) -> Vec<Value> {
    get(result, key).as_array().cloned().unwrap_or_default()
}

/// Largest file `read_chunked` will assemble (guards a server that never
/// returns an empty block).
pub const MAX_FILE: usize = 1 << 30;

/// Reads a file the way the official manager does: the RPC returns one block
/// (640 KiB on a real server) from `Offset_u32`; keep asking until a block is
/// empty.
pub async fn read_chunked(
    client: &Client,
    method: &str,
    params: &Value,
    bin_key: &str,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let mut p = params.clone();
        p["Offset_u32"] = json!(out.len() as u64);
        let r = call(client, method, &p).await?;
        let block = get_bin(&r, bin_key);
        if block.is_empty() {
            return Ok(out);
        }
        out.extend_from_slice(&block);
        if out.len() > MAX_FILE {
            return Err("The file is too large to download.".into());
        }
    }
}

/// Reads the `_bin` field `bin_key` of one call.
pub async fn read_bin(
    client: &Client,
    method: &str,
    params: &Value,
    bin_key: &str,
) -> Result<Vec<u8>, String> {
    let r = call(client, method, params).await?;
    Ok(get_bin(&r, bin_key))
}

/// Writes `items` back as the `array` of `base` (array pages' Save).
pub fn with_array(base: &Value, array: &str, items: &[Value]) -> Value {
    let mut v = base.clone();
    if !v.is_object() {
        v = json!({});
    }
    v[array] = Value::Array(items.to_vec());
    v
}

/// Turns a result into label/value pairs for a details view, in the order
/// the server sent them. Arrays of objects become one line per item.
pub fn details(result: &Value) -> Vec<(String, String)> {
    let mut out = vec![];
    if let Some(o) = result.as_object() {
        for (k, v) in o {
            flatten(k, v, &mut out);
        }
    }
    out
}

fn flatten(key: &str, v: &Value, out: &mut Vec<(String, String)>) {
    match v {
        Value::Array(items) => {
            for (i, it) in items.iter().enumerate() {
                match it.as_object() {
                    Some(o) => {
                        for (k, v) in o {
                            flatten(&format!("{} [{}] {}", label(key), i + 1, k), v, out);
                        }
                    }
                    None => out.push((format!("{} [{}]", label(key), i + 1), value_text(key, it))),
                }
            }
        }
        _ => out.push((label(key), value_text(key, v))),
    }
}

/// `NumSessions_u32` → `Num Sessions`; `Recv.UnicastBytes_u64` → `Recv Unicast Bytes`.
pub fn label(key: &str) -> String {
    let base = match key.rsplit_once('_') {
        Some((b, suffix))
            if ["u32", "u64", "str", "utf", "bool", "ip", "dt", "bin"].contains(&suffix) =>
        {
            b
        }
        _ => key,
    };
    let mut s = String::new();
    let chars: Vec<char> = base.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|j| chars[j]);
        let next = chars.get(i + 1);
        if i > 0
            && c.is_uppercase()
            && (prev.is_some_and(|p| p.is_lowercase())
                || (prev.is_some_and(|p| p.is_uppercase())
                    && next.is_some_and(|n| n.is_lowercase())))
        {
            s.push(' ');
        }
        if *c == '_' || *c == '.' {
            s.push(' ');
        } else {
            s.push(*c);
        }
    }
    s
}

fn value_text(key: &str, v: &Value) -> String {
    let suffix = key.rsplit('_').next().unwrap_or_default();
    match (suffix, v) {
        ("bool", Value::Bool(b)) => if *b { "Yes" } else { "No" }.into(),
        ("dt", Value::String(s)) => crate::format::dt(&softether_api::Dt(s.clone())),
        ("bin", Value::String(s)) => {
            let bytes = get_bin(&json!({ "k": s }), "k");
            if bytes.len() <= 32 {
                crate::spec::hex(&bytes, " ")
            } else {
                format!("{} bytes", bytes.len())
            }
        }
        ("u64", Value::Number(n)) if key.contains("Bytes") || key.contains("Size") => {
            crate::format::bytes(n.as_u64().unwrap_or(0))
        }
        (_, Value::String(s)) => s.clone(),
        (_, Value::Null) => String::new(),
        (_, other) => other.to_string(),
    }
}

/// Safe default file name: the part after the last path separator.
pub fn file_name_of(path: &str, fallback: &str) -> String {
    let n = path.rsplit(['/', '\\']).next().unwrap_or_default();
    if n.is_empty() {
        fallback.into()
    } else {
        n.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use softether_api::ClientConfig;
    use softether_api::test_util::{mock_rpc, mock_server, rpc_ok};

    fn b64(b: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(b)
    }

    fn client(port: u16, fp: String) -> Client {
        let cfg = ClientConfig {
            password: "pw".into(),
            pinned_fingerprint: Some(fp),
            ..ClientConfig::new("127.0.0.1", port)
        };
        Client::new(cfg, tokio::runtime::Handle::current()).unwrap()
    }

    #[tokio::test]
    async fn read_chunked_reads_until_an_empty_block() {
        let data: Vec<u8> = (0..2500u32).map(|i| i as u8).collect();
        let d2 = data.clone();
        let s = mock_server(move |_, req| {
            let data = d2.clone();
            async move {
                let off = req["params"]["Offset_u32"].as_u64().unwrap() as usize;
                assert_eq!(req["params"]["FilePath_str"], "server_log/a.log");
                let end = (off + 1000).min(data.len());
                rpc_ok(json!({ "Buffer_bin": b64(&data[off.min(end)..end]) }))
            }
        })
        .await;
        let c = client(s.port, s.fingerprint);
        let got = read_chunked(
            &c,
            "ReadLogFile",
            &json!({"FilePath_str": "server_log/a.log", "ServerName_str": "x"}),
            "Buffer_bin",
        )
        .await
        .unwrap();
        assert_eq!(got, data);
    }

    #[tokio::test]
    async fn read_chunked_passes_errors_through() {
        let (s, _) = mock_rpc(Default::default()).await;
        let c = client(s.port, s.fingerprint);
        let e = read_chunked(&c, "ReadLogFile", &json!({}), "Buffer_bin")
            .await
            .unwrap_err();
        assert!(e.contains("unknown method"), "{e}");
    }

    #[tokio::test]
    async fn call_returns_the_result_object() {
        let (s, calls) =
            mock_rpc([("EnumHub", json!({"HubList": [{"HubName_str": "A"}]}))].into()).await;
        let c = client(s.port, s.fingerprint);
        let r = call(&c, "EnumHub", &json!({})).await.unwrap();
        assert_eq!(rows(&r, "HubList").len(), 1);
        assert_eq!(calls.lock().unwrap()[0].0, "EnumHub");
    }

    #[test]
    fn rows_of_missing_key_is_empty() {
        assert!(rows(&json!({}), "X").is_empty());
        assert!(rows(&json!({"X": 3}), "X").is_empty());
    }

    #[test]
    fn with_array_keeps_other_fields() {
        let v = with_array(
            &json!({"HubName_str": "H", "AccessList": [1]}),
            "AccessList",
            &[json!(2), json!(3)],
        );
        assert_eq!(v, json!({"HubName_str": "H", "AccessList": [2, 3]}));
    }

    #[test]
    fn labels_read_like_words() {
        assert_eq!(label("NumSessions_u32"), "Num Sessions");
        assert_eq!(label("ServerProductName_str"), "Server Product Name");
        assert_eq!(label("DHCPServer_bool"), "DHCP Server");
        assert_eq!(label("Recv.UnicastBytes_u64"), "Recv Unicast Bytes");
    }

    #[test]
    fn details_formats_by_suffix() {
        let d = details(&json!({
            "Online_bool": true,
            "Created_dt": "1970-01-01T09:00:00.000Z",
            "Mac_bin": b64(&[0x5e, 1, 2, 3, 4, 5]),
            "Recv.UnicastBytes_u64": 2048,
            "List": [{"Name_str": "a"}]
        }));
        assert_eq!(d[0], ("Online".into(), "Yes".into()));
        assert_eq!(d[1].1, "—");
        assert_eq!(d[2].1, "5E 01 02 03 04 05");
        assert_eq!(d[3].0, "Recv Unicast Bytes");
        assert_eq!(d[4].0, "List [1] Name");
        assert_eq!(d[4].1, "a");
    }

    #[test]
    fn file_names() {
        assert_eq!(
            file_name_of("server_log/vpn_20261212.log", "x"),
            "vpn_20261212.log"
        );
        assert_eq!(file_name_of("a\\b.log", "x"), "b.log");
        assert_eq!(file_name_of("", "x"), "x");
    }
}
