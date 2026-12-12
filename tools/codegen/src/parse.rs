//! Line-oriented parser for the upstream C# stubs (`VPNServerRpcTypes.cs`, `VPNServerRpc.cs`).

use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Default)]
pub struct Model {
    pub enums: Vec<Enum>,
    pub classes: Vec<Class>,
}

#[derive(Debug)]
pub struct Enum {
    pub cs_name: String,
    pub rust_name: String,
    pub doc: Option<String>,
    pub variants: Vec<Variant>,
}

#[derive(Debug)]
pub struct Variant {
    pub name: String,
    pub value: u32,
    pub doc: Option<String>,
}

#[derive(Debug)]
pub struct Class {
    pub cs_name: String,
    pub rust_name: String,
    pub doc: Option<String>,
    pub fields: Vec<Field>,
}

#[derive(Debug)]
pub struct Field {
    pub json_name: String,
    pub rust_name: String,
    pub rust_type: String,
    pub doc: Option<String>,
}

#[derive(Debug)]
pub struct Method {
    pub method: String,
    pub rust_name: String,
    pub param: Option<String>,
    pub ret: String,
    pub doc: Option<String>,
}

const SUFFIXES: &[&str] = &["u32", "u64", "str", "utf", "bool", "ip", "dt", "bin"];

const RUST_KEYWORDS: &[&str] = &[
    "type", "mod", "fn", "struct", "enum", "impl", "match", "move", "ref", "self", "use", "where",
    "loop", "static", "const", "crate", "super", "trait", "async", "await", "dyn", "box", "in",
    "as", "break", "continue", "else", "for", "if", "let", "mut", "pub", "return", "true", "false",
    "while", "extern", "unsafe", "override", "priv", "virtual", "yield", "macro",
];

static RE_ENUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*public enum (\w+)").unwrap());
static RE_CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*public class (\w+)").unwrap());
static RE_VARIANT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\w+)\s*=\s*(\d+)\s*,?\s*$").unwrap());
static RE_JSONPROP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*\[JsonProperty\("([^"]+)"\)\]"#).unwrap());
static RE_FIELD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*public ([\w\[\]]+) (\w+)\s*(=[^;]*)?;").unwrap());
static RE_METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^\s*public async Task<(\w+)> (\w+)Async\((?:(\w+) \w+)?\) => await CallAsync<\w+>\("(\w+)""#,
    )
    .unwrap()
});

/// Collects `/// ...` lines between `<summary>` tags into one string.
#[derive(Default)]
struct DocBuf {
    lines: Vec<String>,
}

impl DocBuf {
    /// Returns true if the line was a doc comment line.
    fn feed(&mut self, line: &str) -> bool {
        let t = line.trim();
        let Some(rest) = t.strip_prefix("///") else {
            return false;
        };
        let rest = rest.trim();
        if rest.starts_with("<summary>") {
            self.lines.clear();
        } else if !rest.starts_with("</summary>") && !rest.starts_with('<') {
            self.lines.push(rest.to_string());
        }
        true
    }

    fn take(&mut self) -> Option<String> {
        let s = self.lines.join(" ").trim().to_string();
        self.lines.clear();
        (!s.is_empty()).then_some(s)
    }
}

/// Rust type name for a C# type name: drops `VpnRpc` or `Vpn` prefix.
pub fn rust_type_name(cs: &str) -> String {
    cs.strip_prefix("VpnRpc")
        .or_else(|| cs.strip_prefix("Vpn"))
        .unwrap_or(cs)
        .to_string()
}

/// `CamelCase`/`Mixed_Case` → `snake_case`, treating acronym runs as one word.
pub fn snake_case(s: &str) -> String {
    let s = s
        .replace("IPsec", "Ipsec")
        .replace("L2TP", "L2tp")
        .replace("IPv6", "Ipv6")
        .replace("IPv4", "Ipv4")
        .replace("DDns", "Ddns");
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || c == '.' || c == '-' || c == ':' {
            if !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
            continue;
        }
        if c.is_ascii_uppercase() && i > 0 {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            let boundary = prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next.is_some_and(|n| n.is_ascii_lowercase()));
            if boundary && !out.ends_with('_') && !out.is_empty() {
                out.push('_');
            }
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn strip_suffix(json: &str) -> &str {
    if let Some((base, suf)) = json.rsplit_once('_')
        && SUFFIXES.contains(&suf)
    {
        return base;
    }
    json
}

fn field_rust_name(json: &str, keep_suffix: bool) -> String {
    let base = if keep_suffix {
        json
    } else {
        strip_suffix(json)
    };
    let mut n = snake_case(base);
    if RUST_KEYWORDS.contains(&n.as_str()) {
        n.push('_');
    }
    n
}

fn map_type(cs: &str, names: &HashMap<String, String>) -> String {
    if let Some(inner) = cs.strip_suffix("[]") {
        if inner == "byte" {
            return "Bin".into();
        }
        return format!("Vec<{}>", map_type(inner, names));
    }
    match cs {
        "uint" => "u32".into(),
        "ulong" => "u64".into(),
        "int" => "i32".into(),
        "long" => "i64".into(),
        "bool" => "bool".into(),
        "string" => "String".into(),
        "DateTime" => "Dt".into(),
        other => names
            .get(other)
            .cloned()
            .unwrap_or_else(|| rust_type_name(other)),
    }
}

/// Parses enums and classes from `VPNServerRpcTypes.cs`.
pub fn parse_types(src: &str) -> Model {
    // First pass: every type name, so field types can be mapped. When
    // `VpnX` and `VpnRpcX` both exist, the `VpnX` one becomes `XItem`.
    let cs_names: Vec<String> = src
        .lines()
        .filter_map(|l| RE_ENUM.captures(l).or_else(|| RE_CLASS.captures(l)))
        .map(|c| c[1].to_string())
        .collect();
    let names: HashMap<String, String> = cs_names
        .iter()
        .map(|cs| {
            let r = rust_type_name(cs);
            let clash = !cs.starts_with("VpnRpc") && cs_names.contains(&format!("VpnRpc{r}"));
            (cs.clone(), if clash { format!("{r}Item") } else { r })
        })
        .collect();

    enum Cur {
        None,
        Enum(Enum),
        Class(Class, Vec<(String, String, Option<String>)>),
    }
    let mut model = Model::default();
    let mut doc = DocBuf::default();
    let mut pending_json: Option<String> = None;
    let mut cur = Cur::None;
    let mut depth = 0i32;
    let mut item_depth = 0i32;

    let finish = |cur: Cur, model: &mut Model| match cur {
        Cur::Enum(e) => model.enums.push(e),
        Cur::Class(mut c, raw) => {
            let mut counts: HashMap<String, usize> = HashMap::new();
            for (json, _, _) in &raw {
                *counts.entry(field_rust_name(json, false)).or_default() += 1;
            }
            for (json, ty, d) in raw {
                let collide = counts[&field_rust_name(&json, false)] > 1;
                c.fields.push(Field {
                    rust_name: field_rust_name(&json, collide),
                    json_name: json,
                    rust_type: ty,
                    doc: d,
                });
            }
            model.classes.push(c);
        }
        Cur::None => {}
    };

    for line in src.lines() {
        if doc.feed(line) {
            continue;
        }
        if let Some(c) = RE_ENUM.captures(line) {
            cur = Cur::Enum(Enum {
                cs_name: c[1].to_string(),
                rust_name: names[&c[1]].clone(),
                doc: doc.take(),
                variants: vec![],
            });
            item_depth = depth + 1;
        } else if let Some(c) = RE_CLASS.captures(line) {
            cur = Cur::Class(
                Class {
                    cs_name: c[1].to_string(),
                    rust_name: names[&c[1]].clone(),
                    doc: doc.take(),
                    fields: vec![],
                },
                vec![],
            );
            item_depth = depth + 1;
        } else if let Some(c) = RE_JSONPROP.captures(line) {
            pending_json = Some(c[1].to_string());
        } else {
            match &mut cur {
                Cur::Enum(e) => {
                    if let Some(c) = RE_VARIANT.captures(line) {
                        e.variants.push(Variant {
                            name: c[1].to_string(),
                            value: c[2].parse().unwrap(),
                            doc: doc.take(),
                        });
                    }
                }
                Cur::Class(_, raw) => {
                    if let Some(c) = RE_FIELD.captures(line)
                        && depth == item_depth
                    {
                        let json = pending_json.take().unwrap_or_else(|| c[2].to_string());
                        raw.push((json, map_type(&c[1], &names), doc.take()));
                    }
                }
                Cur::None => {}
            }
        }
        for ch in line.chars() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth < item_depth && !matches!(cur, Cur::None) {
                        finish(std::mem::replace(&mut cur, Cur::None), &mut model);
                        item_depth = 0;
                    }
                }
                _ => {}
            }
        }
        if !line.trim().is_empty() && !line.trim().starts_with('[') {
            // A non-doc, non-attribute line ends any pending doc block.
            doc.lines.clear();
        }
    }
    model
}

/// Parses the async RPC methods from `VPNServerRpc.cs`.
pub fn parse_methods(src: &str) -> Vec<Method> {
    let mut doc = DocBuf::default();
    let mut out = vec![];
    for line in src.lines() {
        if doc.feed(line) {
            continue;
        }
        if let Some(c) = RE_METHOD.captures(line) {
            let d = doc.take().map(|d| {
                d.replace(" (Async mode).", ".")
                    .replace(" (Async mode)", "")
            });
            out.push(Method {
                ret: rust_type_name(&c[1]),
                param: c.get(3).map(|p| rust_type_name(p.as_str())),
                method: c[4].to_string(),
                rust_name: snake_case(&c[4]),
                doc: d,
            });
        } else if !line.trim().is_empty() {
            doc.lines.clear();
        }
    }
    out
}
