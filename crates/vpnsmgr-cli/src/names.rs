//! Matching what is typed on the command line to the page catalog: page,
//! action and field names, field values and rows.

use base64::Engine;
use serde_json::Value;
use vpnsmgr_core::spec::{self, Column, Field, FieldKind, Input};

/// `Local bridges`, `local-bridges` and `LOCAL_BRIDGES` all become
/// `localbridges`.
pub fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `Local bridges` → `local-bridges`, as the CLI shows names.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for w in s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&w.to_lowercase());
    }
    out
}

/// The one item whose name matches `typed`: exactly after [`norm`], else the
/// only one it is a prefix of.
pub fn pick<'a, T>(
    items: &'a [T],
    name: impl Fn(&T) -> String,
    typed: &str,
    what: &str,
) -> Result<&'a T, String> {
    let t = norm(typed);
    if let Some(i) = items.iter().find(|i| norm(&name(i)) == t) {
        return Ok(i);
    }
    let starts: Vec<&T> = items
        .iter()
        .filter(|i| !t.is_empty() && norm(&name(i)).starts_with(&t))
        .collect();
    match starts.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "no {what} \"{typed}\"; one of: {}",
            items
                .iter()
                .map(|i| slug(&name(i)))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        many => Err(format!(
            "\"{typed}\" could be {}",
            many.iter()
                .map(|i| slug(&name(i)))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// A field's JSON key without its type suffix: `Interval_u32` → `Interval`,
/// `policy:Access_bool` → `policy:Access`.
pub fn bare_key(key: &str) -> &str {
    const TYPES: &[&str] = &["str", "utf", "u32", "u64", "bool", "bin", "ip", "dt"];
    match key.rsplit_once('_') {
        Some((head, ty)) if !head.is_empty() && TYPES.contains(&ty) => head,
        _ => key,
    }
}

/// The name the CLI shows for a field: its JSON key without the type
/// suffix, as a slug (`Interval_u32` → `interval`, `HubName_str` →
/// `hubname`).
pub fn field_name(f: &Field) -> String {
    norm(bare_key(f.key))
}

/// Fields that take a value (not headings or read-only).
pub fn settable(fields: &[Field]) -> impl Iterator<Item = (usize, &Field)> {
    fields
        .iter()
        .enumerate()
        .filter(|(_, f)| !matches!(f.kind, FieldKind::Section | FieldKind::ReadOnly))
}

/// The field `typed` names: its whole key, its key without the suffix, or
/// its label.
pub fn find_field<'a>(fields: &'a [Field], typed: &str) -> Result<(usize, &'a Field), String> {
    let t = norm(typed);
    let mut hits: Vec<(usize, &Field)> = settable(fields)
        .filter(|(_, f)| norm(f.key) == t || field_name(f) == t || norm(f.label) == t)
        .collect();
    // Then a whole part of the key (`password` for `Auth_Password_str`, not
    // `policy:FixPassword_bool`).
    if hits.is_empty() {
        hits = settable(fields)
            .filter(|(_, f)| {
                bare_key(f.key)
                    .split(['_', ':'])
                    .any(|part| norm(part) == t)
            })
            .collect();
    }
    // Then the end of the key (`interval` for `KeepConnectInterval`) or the
    // start of the label, when only one field fits.
    if hits.is_empty() && !t.is_empty() {
        hits = settable(fields)
            .filter(|(_, f)| field_name(f).ends_with(&t) || norm(f.label).starts_with(&t))
            .collect();
    }
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!(
            "no field \"{typed}\"; one of: {}",
            settable(fields)
                .map(|(_, f)| field_name(f))
                .collect::<Vec<_>>()
                .join(", ")
        )),
        many => Err(format!(
            "\"{typed}\" names more than one field: {}",
            many.iter()
                .map(|(_, f)| field_name(f))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// `name=value` split at the first `=`.
pub fn split_assignment(a: &str) -> Result<(&str, &str), String> {
    a.split_once('=')
        .ok_or_else(|| format!("\"{a}\" is not FIELD=VALUE"))
}

/// What `text` means for `field`. `@path` reads a file into file and text
/// fields.
pub fn parse_input(field: &Field, text: &str) -> Result<Input, String> {
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    Ok(match &field.kind {
        FieldKind::Bool => Input::Bool(match norm(text).as_str() {
            "yes" | "y" | "true" | "on" | "1" => true,
            "no" | "n" | "false" | "off" | "0" => false,
            _ => {
                return Err(format!(
                    "{}: \"{text}\" is not yes or no",
                    field_name(field)
                ));
            }
        }),
        FieldKind::Choice(opts) => {
            if let Ok(n) = text.trim().parse::<u32>() {
                Input::Choice(n)
            } else {
                let opt = pick(opts, |o| o.1.to_string(), text, "choice")
                    .map_err(|e| format!("{}: {e}", field_name(field)))?;
                Input::Choice(opt.0)
            }
        }
        FieldKind::File => Input::Text(match text.strip_prefix('@') {
            Some(path) => base64::engine::general_purpose::STANDARD.encode(read(path)?),
            None => text.to_string(),
        }),
        FieldKind::TextBin | FieldKind::Multiline => Input::Text(match text.strip_prefix('@') {
            Some(path) => {
                String::from_utf8(read(path)?).map_err(|_| format!("{path} is not UTF-8 text"))?
            }
            None => text.to_string(),
        }),
        _ => Input::Text(text.to_string()),
    })
}

/// The form's values starting from `base`, with `assignments` applied.
pub fn inputs(
    fields: &[Field],
    base: &Value,
    assignments: &[String],
) -> Result<Vec<Input>, String> {
    let mut v: Vec<Input> = fields.iter().map(|f| spec::initial(f, base)).collect();
    for a in assignments {
        let (name, text) = split_assignment(a)?;
        let (i, f) = find_field(fields, name)?;
        v[i] = parse_input(f, text)?;
    }
    Ok(v)
}

/// The request a form makes from `base` and `assignments`, with the form's
/// own error messages.
pub fn fill(
    fields: &[Field],
    base: &Value,
    assignments: &[String],
    editing: bool,
) -> Result<Value, String> {
    let inputs = inputs(fields, base, assignments)?;
    spec::apply(fields, base, &inputs, editing).map_err(|errs| {
        errs.iter()
            .map(|(i, m)| format!("{}: {m}", field_name(&fields[*i])))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The row `typed` picks: `KEY=VALUE` on the row's JSON (key with or
/// without its suffix), else the text of the first column.
pub fn find_row<'a>(
    rows: &'a [Value],
    columns: &[Column],
    typed: &str,
) -> Result<&'a Value, String> {
    let matches: Vec<&Value> = match typed.split_once('=') {
        Some((k, v)) => rows
            .iter()
            .filter(|r| {
                r.as_object().is_some_and(|o| {
                    o.iter().any(|(rk, rv)| {
                        (norm(rk) == norm(k) || norm(bare_key(rk)) == norm(k))
                            && match rv {
                                Value::String(s) => s.eq_ignore_ascii_case(v),
                                other => serde_json::to_string(other).ok().as_deref() == Some(v),
                            }
                    })
                })
            })
            .collect(),
        None => {
            let Some(first) = columns.first() else {
                return Err("this list has no columns to match a row by".into());
            };
            rows.iter()
                .filter(|r| (first.cell)(r).eq_ignore_ascii_case(typed))
                .collect()
        }
    };
    match matches.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("no row matches \"{typed}\"")),
        _ => Err(format!(
            "{} rows match \"{typed}\"; use KEY=VALUE to pick one",
            matches.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_match_in_any_spelling_and_by_unique_prefix() {
        let pages = ["Local bridges", "Listeners", "Hubs"];
        let n = |s: &&str| s.to_string();
        assert_eq!(
            *pick(&pages, n, "local-bridges", "page").unwrap(),
            "Local bridges"
        );
        assert_eq!(
            *pick(&pages, n, "LOCAL BRIDGES", "page").unwrap(),
            "Local bridges"
        );
        assert_eq!(*pick(&pages, n, "hub", "page").unwrap(), "Hubs");
        let e = pick(&pages, n, "l", "page").unwrap_err();
        assert!(
            e.contains("local-bridges") && e.contains("listeners"),
            "{e}"
        );
        let e = pick(&pages, n, "nope", "page").unwrap_err();
        assert!(e.contains("one of: local-bridges, listeners, hubs"), "{e}");
        assert_eq!(slug("VPN over ICMP / DNS"), "vpn-over-icmp-dns");
    }

    #[test]
    fn fields_by_key_bare_key_or_label() {
        let fields = vec![
            Field::section("Group"),
            Field::int("Interval_u32", "Keep-alive interval (seconds)", 1, 600),
            Field::bool("UseKeepConnect_bool", "Keep the connection alive"),
            Field::read_only("Version_str", "Version"),
        ];
        assert_eq!(find_field(&fields, "Interval_u32").unwrap().0, 1);
        assert_eq!(find_field(&fields, "interval").unwrap().0, 1);
        assert_eq!(find_field(&fields, "use-keep-connect").unwrap().0, 2);
        assert_eq!(
            find_field(&fields, "Keep the connection alive").unwrap().0,
            2
        );
        // Read-only fields and headings take no value.
        let e = find_field(&fields, "version").unwrap_err();
        assert!(e.contains("one of: interval, usekeepconnect"), "{e}");
    }

    #[test]
    fn only_type_suffixes_are_dropped() {
        assert_eq!(bare_key("Interval_u32"), "Interval");
        assert_eq!(bare_key("policy:Access_bool"), "policy:Access");
        assert_eq!(bare_key("delete_others"), "delete_others");
        assert_eq!(bare_key("mode"), "mode");
    }

    #[test]
    fn values_by_kind() {
        let b = Field::bool("On_bool", "On");
        assert_eq!(parse_input(&b, "yes").unwrap(), Input::Bool(true));
        assert_eq!(parse_input(&b, "0").unwrap(), Input::Bool(false));
        assert!(parse_input(&b, "maybe").is_err());
        let c = Field::choice("Mode_u32", "Mode", &[(0, "Pass"), (1, "Discard")]);
        assert_eq!(parse_input(&c, "discard").unwrap(), Input::Choice(1));
        assert_eq!(parse_input(&c, "0").unwrap(), Input::Choice(0));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.der");
        std::fs::write(&path, [1u8, 2, 3]).unwrap();
        let f = Field::file("Cert_bin", "Certificate");
        assert_eq!(
            parse_input(&f, &format!("@{}", path.display())).unwrap(),
            Input::Text("AQID".into())
        );
    }

    #[test]
    fn filling_a_form_keeps_the_rest_and_reports_bad_values() {
        let fields = vec![
            Field::int("Interval_u32", "Interval", 1, 600),
            Field::text("Host_str", "Host"),
        ];
        let base = json!({"Interval_u32": 50, "Host_str": "a", "Other_u32": 7});
        let v = fill(&fields, &base, &["interval=60".into()], true).unwrap();
        assert_eq!(
            v,
            json!({"Interval_u32": 60, "Host_str": "a", "Other_u32": 7})
        );
        let e = fill(&fields, &base, &["interval=0".into()], true).unwrap_err();
        assert!(e.starts_with("interval:"), "{e}");
        assert!(fill(&fields, &base, &["interval".into()], true).is_err());
    }

    #[test]
    fn rows_by_first_column_or_key() {
        let rows = vec![
            json!({"HubName_str": "VPN", "Online_bool": true}),
            json!({"HubName_str": "Lab", "Online_bool": false}),
        ];
        let cols = vec![Column::str("Name", "HubName_str", 1.)];
        assert_eq!(find_row(&rows, &cols, "vpn").unwrap(), &rows[0]);
        assert_eq!(find_row(&rows, &cols, "online=false").unwrap(), &rows[1]);
        assert_eq!(find_row(&rows, &cols, "HubName_str=Lab").unwrap(), &rows[1]);
        assert!(find_row(&rows, &cols, "nope").is_err());
    }
}
