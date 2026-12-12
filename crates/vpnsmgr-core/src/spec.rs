//! Declarative screens: forms and tables over the server's JSON objects.
//!
//! Forms edit a copy of the object the server returned, so every field the
//! form does not show is sent back unchanged.

use serde_json::{Map, Value, json};
use std::net::{IpAddr, Ipv4Addr};
use std::rc::Rc;

/// What a form field edits.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldKind {
    Text,
    Multiline,
    /// Empty means "leave unchanged" when editing.
    Password,
    Int {
        min: u64,
        max: u64,
    },
    Bool,
    Choice(&'static [(u32, &'static str)]),
    Ipv4,
    /// IPv4 or IPv6.
    Ip,
    /// Date and time in UTC, `YYYY-MM-DD [HH:MM[:SS]]`; empty = never.
    Date,
    /// Shown but not editable.
    ReadOnly,
    /// `Vec<u32>` as comma-separated numbers, e.g. ports `443, 992`.
    U32List,
    /// `_bin` MAC address shown as `5E-11-22-33-44-55`.
    Mac,
    /// `_bin` shown as hex bytes, e.g. a certificate serial.
    Hex,
    /// `_bin` holding UTF-8 text (messages, config file).
    TextBin,
    /// `_bin` holding an IPv6 address (16 bytes).
    Ipv6Bin,
    /// `_bin` loaded from a file (certificates, keys).
    File,
    /// A heading that groups the fields after it; holds no value.
    Section,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// JSON key in the server object, e.g. `HubName_str`.
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    /// Editable only when creating (e.g. names used as keys).
    pub create_only: bool,
    pub help: Option<&'static str>,
    /// Shown and sent only if the server's object has the key (fields that
    /// some server versions no longer have).
    pub optional: bool,
    /// Lists to pick the value from, e.g. the hub's users.
    pub lookup: &'static [Lookup],
}

/// A list the server can enumerate, offered next to a text field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lookup {
    pub method: &'static str,
    pub rows: &'static str,
    pub name: &'static str,
    /// Shown after each name in the list, e.g. " (group)".
    pub suffix: &'static str,
}

pub const USERS: Lookup = Lookup {
    method: "EnumUser",
    rows: "UserList",
    name: "Name_str",
    suffix: "",
};
pub const GROUPS: Lookup = Lookup {
    method: "EnumGroup",
    rows: "GroupList",
    name: "Name_str",
    suffix: " (group)",
};

pub const HUBS: Lookup = Lookup {
    method: "EnumHub",
    rows: "HubList",
    name: "HubName_str",
    suffix: "",
};
pub const ADAPTERS: Lookup = Lookup {
    method: "EnumEthernet",
    rows: "EthList",
    name: "DeviceName_str",
    suffix: "",
};

/// (label, value) pairs from `result`, sorted by name.
pub fn lookup_items(l: &Lookup, result: &Value) -> Vec<(String, String)> {
    let mut names: Vec<String> = crate::ops::rows(result, l.rows)
        .iter()
        .map(|r| get_str(r, l.name))
        .filter(|n| !n.is_empty())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
        .into_iter()
        .map(|n| (format!("{n}{}", l.suffix), n))
        .collect()
}

impl Field {
    /// Whether this field applies to `obj` (see `optional`).
    pub fn applies_to(&self, obj: &Value) -> bool {
        !self.optional || !get(obj, self.key).is_null()
    }
    fn new(key: &'static str, label: &'static str, kind: FieldKind) -> Self {
        Field {
            key,
            label,
            kind,
            required: false,
            create_only: false,
            help: None,
            optional: false,
            lookup: &[],
        }
    }
    pub fn text(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Text)
    }
    pub fn multiline(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Multiline)
    }
    pub fn password(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Password)
    }
    pub fn int(key: &'static str, label: &'static str, min: u64, max: u64) -> Self {
        Self::new(key, label, FieldKind::Int { min, max })
    }
    pub fn uint(key: &'static str, label: &'static str) -> Self {
        Self::int(key, label, 0, u32::MAX as u64)
    }
    pub fn bool(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Bool)
    }
    pub fn choice(
        key: &'static str,
        label: &'static str,
        options: &'static [(u32, &'static str)],
    ) -> Self {
        Self::new(key, label, FieldKind::Choice(options))
    }
    pub fn ipv4(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Ipv4)
    }
    pub fn ip(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Ip)
    }
    pub fn date(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Date)
    }
    pub fn read_only(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::ReadOnly)
    }
    pub fn u32_list(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::U32List)
    }
    pub fn mac(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Mac)
    }
    pub fn hex(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Hex)
    }
    pub fn text_bin(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::TextBin)
    }
    pub fn ipv6_bin(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::Ipv6Bin)
    }
    pub fn file(key: &'static str, label: &'static str) -> Self {
        Self::new(key, label, FieldKind::File)
    }
    pub fn section(label: &'static str) -> Self {
        Self::new("", label, FieldKind::Section)
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn lookup(mut self, lists: &'static [Lookup]) -> Self {
        self.lookup = lists;
        self
    }
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }
    pub fn create_only(mut self) -> Self {
        self.create_only = true;
        self
    }
    pub fn help(mut self, help: &'static str) -> Self {
        self.help = Some(help);
        self
    }
}

/// The value a form control holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Text(String),
    Bool(bool),
    Choice(u32),
}

impl Input {
    pub fn text(&self) -> &str {
        match self {
            Input::Text(s) => s,
            _ => "",
        }
    }
}

/// Splits `Key[3]` into `("Key", Some(3))`.
fn split_index(key: &str) -> (&str, Option<usize>) {
    if let Some(open) = key.find('[')
        && key.ends_with(']')
        && let Ok(i) = key[open + 1..key.len() - 1].parse()
    {
        return (&key[..open], Some(i));
    }
    (key, None)
}

/// Reads `key` from `obj`. Keys are used literally (`policy:Access_bool`,
/// `Recv.BroadcastBytes_u64`), except a trailing `[i]` indexes an array.
pub fn get<'a>(obj: &'a Value, key: &str) -> &'a Value {
    let (k, i) = split_index(key);
    let v = obj.get(k).unwrap_or(&Value::Null);
    match i {
        Some(i) => v.get(i).unwrap_or(&Value::Null),
        None => v,
    }
}

/// Writes `key` (see [`get`]) into `obj`, growing arrays as needed.
pub fn set(obj: &mut Map<String, Value>, key: &str, value: Value) {
    let (k, i) = split_index(key);
    match i {
        None => {
            obj.insert(k.to_string(), value);
        }
        Some(i) => {
            let arr = obj
                .entry(k.to_string())
                .or_insert_with(|| Value::Array(vec![]));
            if !arr.is_array() {
                *arr = Value::Array(vec![]);
            }
            let a = arr.as_array_mut().unwrap();
            while a.len() <= i {
                a.push(json!(0));
            }
            a[i] = value;
        }
    }
}

fn b64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(s.trim())
        .unwrap_or_default()
}

fn to_b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Bytes of a `_bin` field.
pub fn get_bin(obj: &Value, key: &str) -> Vec<u8> {
    b64(&get_str(obj, key))
}

pub fn hex(bytes: &[u8], sep: &str) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(sep)
}

fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let clean: String = text.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let stripped: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | ':'))
        .collect();
    if clean.len() != stripped.len() || !clean.len().is_multiple_of(2) {
        return None;
    }
    (0..clean.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).ok())
        .collect()
}

/// `_bin` IPv6 (16 bytes) → text; empty or zero → empty.
pub fn ipv6_text(bytes: &[u8]) -> String {
    match <[u8; 16]>::try_from(bytes) {
        Ok(a) if a != [0; 16] => std::net::Ipv6Addr::from(a).to_string(),
        _ => String::new(),
    }
}

pub fn get_str(obj: &Value, key: &str) -> String {
    match get(obj, key) {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

pub fn get_u64(obj: &Value, key: &str) -> u64 {
    get(obj, key).as_u64().unwrap_or(0)
}

pub fn get_bool(obj: &Value, key: &str) -> bool {
    get(obj, key).as_bool().unwrap_or(false)
}

/// The value a control starts with for `field`, read from `obj`.
pub fn initial(field: &Field, obj: &Value) -> Input {
    match &field.kind {
        FieldKind::Bool => Input::Bool(get_bool(obj, field.key)),
        FieldKind::Choice(_) => {
            // Yes/no choices (Pass/Discard, Allow/Deny) sit on `_bool` keys.
            let v = match get(obj, field.key) {
                Value::Bool(b) => *b as u32,
                _ => get_u64(obj, field.key) as u32,
            };
            // A value this version doesn't know stays as it is (see `choice_items`).
            Input::Choice(v)
        }
        FieldKind::Password => Input::Text(String::new()),
        FieldKind::Int { .. } => Input::Text(get_u64(obj, field.key).to_string()),
        FieldKind::Date => Input::Text(date_text(&get_str(obj, field.key))),
        FieldKind::U32List => Input::Text(
            get(obj, field.key)
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
        ),
        FieldKind::Mac => Input::Text(hex(&get_bin(obj, field.key), "-")),
        FieldKind::Hex => Input::Text(hex(&get_bin(obj, field.key), " ")),
        FieldKind::TextBin => {
            Input::Text(String::from_utf8_lossy(&get_bin(obj, field.key)).into_owned())
        }
        FieldKind::Ipv6Bin => Input::Text(ipv6_text(&get_bin(obj, field.key))),
        // Unset IPv4 addresses come back as "::" on some servers.
        FieldKind::Ipv4 => {
            let s = get_str(obj, field.key);
            Input::Text(if s == "::" { String::new() } else { s })
        }
        // Holds base64; the view shows the size and a "Load…" button.
        FieldKind::File => Input::Text(get_str(obj, field.key)),
        _ => Input::Text(get_str(obj, field.key)),
    }
}

/// `2030-01-02T03:04:05.000Z` → `2030-01-02 03:04:05`; "never" → empty.
pub fn date_text(raw: &str) -> String {
    match softether_api::Dt(raw.to_string()).to_datetime() {
        Some(t) if t.and_utc().timestamp() > 86400 => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        _ => String::new(),
    }
}

/// Parses user date text; empty → the server's "never".
pub fn parse_date(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok("1970-01-01T00:00:00.000Z".into());
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(d) = chrono::NaiveDateTime::parse_from_str(t, fmt) {
            return Ok(d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string());
        }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        return Ok(format!("{}T00:00:00.000Z", d.format("%Y-%m-%d")));
    }
    Err("Enter a date as YYYY-MM-DD or YYYY-MM-DD HH:MM:SS".into())
}

/// Writes the form's inputs into a copy of `base`. Errors are `(field index, message)`.
/// The options of a choice, plus `value` itself if it isn't one of them (a
/// setting from a newer server), so showing and saving it keeps it.
pub fn choice_items(opts: &[(u32, &str)], value: u32) -> Vec<(u32, String)> {
    let mut items: Vec<(u32, String)> = opts.iter().map(|o| (o.0, o.1.to_string())).collect();
    if !opts.iter().any(|o| o.0 == value) {
        items.push((value, format!("{value} (unknown)")));
    }
    items
}

pub fn apply(
    fields: &[Field],
    base: &Value,
    inputs: &[Input],
    editing: bool,
) -> Result<Value, Vec<(usize, String)>> {
    let mut obj: Map<String, Value> = base.as_object().cloned().unwrap_or_default();
    let mut errors = vec![];
    for (i, (f, input)) in fields.iter().zip(inputs).enumerate() {
        if matches!(f.kind, FieldKind::ReadOnly | FieldKind::Section)
            || (editing && f.create_only)
            || !f.applies_to(base)
        {
            continue;
        }
        let text = input.text().trim();
        if f.required
            && matches!(input, Input::Text(_))
            && text.is_empty()
            && !(f.kind == FieldKind::Password && editing)
        {
            errors.push((i, "Required".to_string()));
            continue;
        }
        // Untouched: send back exactly what the server sent (dates keep their
        // form, values this version doesn't know or would reject survive).
        if !get(base, f.key).is_null() && *input == initial(f, base) {
            continue;
        }
        let value = match (&f.kind, input) {
            (FieldKind::Bool, Input::Bool(b)) => json!(b),
            (FieldKind::Choice(_), Input::Choice(c)) if f.key.ends_with("_bool") => json!(*c != 0),
            (FieldKind::Choice(_), Input::Choice(c)) => json!(c),
            (FieldKind::Password, _) if text.is_empty() => continue,
            (FieldKind::Password, _) => json!(input.text()),
            (FieldKind::Int { min, max }, _) => match text.parse::<u64>() {
                Ok(n) if n >= *min && n <= *max => json!(n),
                _ => {
                    errors.push((i, format!("Enter a number from {min} to {max}")));
                    continue;
                }
            },
            (FieldKind::Ipv4, _) => {
                if text.is_empty() && get_str(base, f.key) == "::" {
                    // Left unset: give back the server's own "unset".
                    json!("::")
                } else if text.is_empty() {
                    json!("0.0.0.0")
                } else if text.parse::<Ipv4Addr>().is_ok() {
                    json!(text)
                } else {
                    errors.push((i, "Enter an IPv4 address, e.g. 192.168.30.1".into()));
                    continue;
                }
            }
            (FieldKind::Ip, _) => {
                if text.is_empty() || text.parse::<IpAddr>().is_ok() {
                    json!(text)
                } else {
                    errors.push((i, "Enter an IPv4 or IPv6 address".into()));
                    continue;
                }
            }
            (FieldKind::Date, _) => match parse_date(text) {
                Ok(d) => json!(d),
                Err(e) => {
                    errors.push((i, e));
                    continue;
                }
            },
            (FieldKind::Multiline, _) => json!(input.text()),
            (FieldKind::U32List, _) => {
                let parsed: Result<Vec<u32>, _> = text
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|p| !p.is_empty())
                    .map(str::parse)
                    .collect();
                match parsed {
                    Ok(v) => json!(v),
                    Err(_) => {
                        errors.push((i, "Enter numbers separated by commas".into()));
                        continue;
                    }
                }
            }
            (FieldKind::Mac, _) => match parse_hex(text) {
                Some(b) if b.len() == 6 || b.is_empty() => json!(to_b64(&b)),
                _ => {
                    errors.push((i, "Enter a MAC address, e.g. 5E-11-22-33-44-55".into()));
                    continue;
                }
            },
            (FieldKind::Hex, _) => match parse_hex(text) {
                Some(b) => json!(to_b64(&b)),
                None => {
                    errors.push((i, "Enter hexadecimal bytes, e.g. 01 A2 FF".into()));
                    continue;
                }
            },
            (FieldKind::TextBin, _) => json!(to_b64(input.text().as_bytes())),
            (FieldKind::Ipv6Bin, _) => {
                if text.is_empty() {
                    json!(to_b64(&[0u8; 16]))
                } else if let Ok(a) = text.parse::<std::net::Ipv6Addr>() {
                    json!(to_b64(&a.octets()))
                } else {
                    errors.push((i, "Enter an IPv6 address, e.g. 2001:db8::1".into()));
                    continue;
                }
            }
            (FieldKind::File, _) => json!(text),
            _ => json!(text),
        };
        set(&mut obj, f.key, value);
    }
    if errors.is_empty() {
        Ok(Value::Object(obj))
    } else {
        Err(errors)
    }
}

/// Where a screen is: the hub it belongs to, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ctx {
    pub hub: Option<String>,
    /// The server says it runs in a virtual machine (`b_is_in_vm`).
    pub in_vm: bool,
    /// The server is on this computer (connected to localhost).
    pub local: bool,
}

impl Ctx {
    pub fn hub(&self) -> &str {
        self.hub.as_deref().unwrap_or_default()
    }
    /// `{"HubName_str": hub}` merged with `extra`.
    pub fn hub_params(&self, extra: Value) -> Value {
        let mut m = extra.as_object().cloned().unwrap_or_default();
        if let Some(h) = &self.hub {
            m.insert("HubName_str".into(), json!(h));
        }
        Value::Object(m)
    }
}

pub type ParamsFn = Rc<dyn Fn(&Ctx, &Value) -> Value>;
pub type CellFn = Rc<dyn Fn(&Value) -> String>;

/// A table column.
#[derive(Clone)]
pub struct Column {
    pub header: &'static str,
    pub width: f32,
    pub cell: CellFn,
    /// JSON keys the cell reads (checked against the schema in tests).
    pub keys: Vec<&'static str>,
}

impl Column {
    pub fn new(
        header: &'static str,
        width: f32,
        keys: Vec<&'static str>,
        cell: impl Fn(&Value) -> String + 'static,
    ) -> Self {
        Column {
            header,
            width,
            cell: Rc::new(cell),
            keys,
        }
    }
    pub fn str(header: &'static str, key: &'static str, width: f32) -> Self {
        Self::new(header, width, vec![key], move |r| get_str(r, key))
    }
    pub fn num(header: &'static str, key: &'static str, width: f32) -> Self {
        Self::new(header, width, vec![key], move |r| {
            crate::format::count(get_u64(r, key))
        })
    }
    pub fn bytes(header: &'static str, key: &'static str, width: f32) -> Self {
        Self::new(header, width, vec![key], move |r| {
            crate::format::bytes(get_u64(r, key))
        })
    }
    pub fn yes_no(
        header: &'static str,
        key: &'static str,
        yes: &'static str,
        no: &'static str,
        width: f32,
    ) -> Self {
        Self::new(header, width, vec![key], move |r| {
            if get_bool(r, key) { yes } else { no }.into()
        })
    }
    pub fn date(header: &'static str, key: &'static str, width: f32) -> Self {
        Self::new(header, width, vec![key], move |r| {
            crate::format::dt(&softether_api::Dt(get_str(r, key)))
        })
    }
    pub fn choice(
        header: &'static str,
        key: &'static str,
        options: &'static [(u32, &'static str)],
        width: f32,
    ) -> Self {
        Self::new(header, width, vec![key], move |r| {
            choice_label(options, get_u64(r, key) as u32)
        })
    }
}

pub fn choice_label(options: &[(u32, &str)], v: u32) -> String {
    options
        .iter()
        .find(|o| o.0 == v)
        .map(|o| o.1.to_string())
        .unwrap_or_else(|| v.to_string())
}

/// A form opened from a list or a settings page.
/// `Some(message)` for the submitted values asks before sending them.
pub type ConfirmFn = fn(&Ctx, &Value) -> Option<String>;

#[derive(Clone)]
pub struct Form {
    pub title: &'static str,
    pub fields: Vec<Field>,
    /// Values for keys the server left out (e.g. the default security
    /// policy for a user that has none yet).
    pub defaults: Option<fn() -> Value>,
    /// Turns the submitted values into the request, off the UI thread (for
    /// reading certificate files or generating keys). Its fields need not be
    /// API keys.
    pub prepare: Option<PrepareFn>,
    /// `Some(question)` for the submitted values asks before sending them,
    /// with a dangerous-style button.
    pub confirm: Option<ConfirmFn>,
}

impl Form {
    /// `obj` with `defaults` filled in where a key is missing.
    pub fn with_defaults(&self, obj: Value) -> Value {
        let (Some(d), Value::Object(mut o)) = (self.defaults, obj.clone()) else {
            return obj;
        };
        if let Value::Object(dm) = d() {
            for (k, v) in dm {
                o.entry(k).or_insert(v);
            }
        }
        Value::Object(o)
    }
}

/// A page another page can open for a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Manage the virtual hub named in `HubName_str`.
    Hub,
    /// Interfaces and routes of the layer-3 switch named in `Name_str`.
    L3Switch,
}

/// What a toolbar button does, with the selected row when it needs one.
#[derive(Clone)]
pub enum Action {
    /// Opens `form` on `base(ctx,row)` and sends the result with `method`
    /// (create, rename, prompts).
    Form {
        label: &'static str,
        method: &'static str,
        form: Form,
        base: ParamsFn,
        needs_row: bool,
    },
    /// Reads with `get`, edits with `form`, writes with `set`.
    Edit {
        label: &'static str,
        get: &'static str,
        set: &'static str,
        form: Form,
        key: ParamsFn,
    },
    /// Asks, then calls `method` with `key(ctx,row)`.
    Delete {
        label: &'static str,
        method: &'static str,
        key: ParamsFn,
        confirm: &'static str,
    },
    /// Calls `method` with `params(ctx,row)`, after `confirm` if given.
    Call {
        label: &'static str,
        method: &'static str,
        params: ParamsFn,
        needs_row: bool,
        confirm: Option<&'static str>,
    },
    /// Shows the result of `method` as a list of fields.
    Details {
        label: &'static str,
        method: &'static str,
        key: ParamsFn,
        needs_row: bool,
    },
    /// Calls `method` and saves the `_bin` field `bin_key` of the result to a file.
    /// `chunked` reads `ReadLogFile`-style in pieces using `Offset_u32`.
    SaveFile {
        label: &'static str,
        method: &'static str,
        params: ParamsFn,
        needs_row: bool,
        bin_key: &'static str,
        file_name: Rc<dyn Fn(&Value) -> String>,
        chunked: bool,
    },
    Open {
        label: &'static str,
        target: Target,
    },
    /// Optionally asks with `form`, calls `method`, and saves the files that
    /// `build(result, form values)` makes from the result.
    Export {
        label: &'static str,
        method: &'static str,
        params: ParamsFn,
        needs_row: bool,
        form: Option<Form>,
        build: ExportFn,
    },
    /// Shows the rows of another list that belong to the selected row, e.g.
    /// one session's MAC addresses or one group's members.
    Related {
        label: &'static str,
        method: &'static str,
        params: ParamsFn,
        rows: &'static str,
        columns: fn() -> Vec<Column>,
        /// `keep(selected, candidate)`.
        keep: fn(&Value, &Value) -> bool,
        title: fn(&Value) -> String,
    },
}

/// Turns submitted form values into a request.
pub type PrepareFn = fn(&Value) -> Result<Value, String>;

/// Files to save, as (suggested name, contents).
pub type ExportFn = fn(&Value, &Value) -> Result<Vec<(String, Vec<u8>)>, String>;

/// The rows `key` of `result` that `keep` says belong to `selected`.
pub fn related_rows(
    result: &Value,
    key: &str,
    selected: &Value,
    keep: fn(&Value, &Value) -> bool,
) -> Vec<Value> {
    crate::ops::rows(result, key)
        .into_iter()
        .filter(|r| keep(selected, r))
        .collect()
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Action::Form { label, .. }
            | Action::Edit { label, .. }
            | Action::Delete { label, .. }
            | Action::Call { label, .. }
            | Action::Details { label, .. }
            | Action::SaveFile { label, .. }
            | Action::Open { label, .. }
            | Action::Related { label, .. }
            | Action::Export { label, .. } => label,
        }
    }
    pub fn needs_row(&self) -> bool {
        match self {
            Action::Form { needs_row, .. }
            | Action::Call { needs_row, .. }
            | Action::Details { needs_row, .. }
            | Action::SaveFile { needs_row, .. }
            | Action::Export { needs_row, .. } => *needs_row,
            Action::Edit { .. }
            | Action::Delete { .. }
            | Action::Open { .. }
            | Action::Related { .. } => true,
        }
    }
    /// The RPC methods this action calls.
    pub fn methods(&self) -> Vec<&'static str> {
        match self {
            Action::Form { method, .. }
            | Action::Delete { method, .. }
            | Action::Call { method, .. }
            | Action::Details { method, .. }
            | Action::SaveFile { method, .. }
            | Action::Related { method, .. }
            | Action::Export { method, .. } => vec![method],
            Action::Edit { get, set, .. } => vec![get, set],
            Action::Open { .. } => vec![],
        }
    }
}

/// A list screen: one RPC returns the rows; actions act on them.
#[derive(Clone)]
pub struct ListPage {
    pub title: &'static str,
    pub method: &'static str,
    pub params: ParamsFn,
    /// JSON key of the array in the result.
    pub rows: &'static str,
    pub columns: Vec<Column>,
    pub actions: Vec<Action>,
    /// Refresh automatically while visible.
    pub live: bool,
    /// Rows to show; `None` shows all.
    pub keep: Option<fn(&Ctx, &Value) -> bool>,
    /// A warning shown above the table, from a second call.
    pub notice: Option<Notice>,
    pub description: Option<&'static str>,
}

/// Calls `method` (no parameters) when the page loads; `text` of the
/// result, if any, is shown as a warning.
#[derive(Clone, Copy)]
pub struct Notice {
    pub method: &'static str,
    pub text: fn(&Ctx, &Value) -> Option<NoticeView>,
}

/// What a list page's notice shows.
#[derive(Debug, Clone, PartialEq)]
pub struct NoticeView {
    pub text: String,
    /// A button that opens a web page: (label, URL).
    pub link: Option<(&'static str, &'static str)>,
    /// A button that restarts the VPN Server service and waits for it.
    pub restart: bool,
    /// Offer the WinPcap installer from an installed `hamcore.se2`, as the
    /// official manager does, when this computer has one.
    pub winpcap: bool,
}

impl NoticeView {
    pub fn text(text: impl Into<String>) -> Self {
        NoticeView {
            text: text.into(),
            link: None,
            restart: false,
            winpcap: false,
        }
    }
}

/// A settings screen: one object read with `get` and written with `set`
/// (read-only when `set` is `None`).
#[derive(Clone)]
pub struct SettingsPage {
    pub title: &'static str,
    pub get: &'static str,
    pub set: Option<&'static str>,
    pub params: ParamsFn,
    pub fields: Vec<Field>,
    pub description: Option<&'static str>,
    /// Extra buttons (none of them need a row).
    pub actions: Vec<Action>,
    pub live: bool,
    /// Checks the edited object before Save; `Some(message)` blocks it.
    pub validate: Option<fn(&Value) -> Option<&'static str>>,
    /// Asked (as a dangerous action) before Save.
    pub confirm: Option<&'static str>,
}

/// An array inside one object, edited locally and written back whole
/// (access lists, IP access control, admin options).
#[derive(Clone)]
pub struct ArrayPage {
    pub title: &'static str,
    pub get: &'static str,
    pub set: &'static str,
    pub params: ParamsFn,
    /// JSON key of the array.
    pub array: &'static str,
    pub columns: Vec<Column>,
    pub item_form: Form,
    /// New items start as this object.
    pub new_item: Value,
    pub can_add_delete: bool,
    /// If set, moving rows rewrites this field to 1, 2, 3… in list order.
    pub priority_key: Option<&'static str>,
    pub description: Option<&'static str>,
    /// Optional single-item RPCs that apply at once instead of on Save:
    /// `(method, array key)` sends `{HubName_str, <array key>: [item]}`.
    pub add_now: Option<(&'static str, &'static str)>,
    /// `(method, id key)` sends `{HubName_str, <id key>: item[<id key>]}`.
    pub delete_now: Option<(&'static str, &'static str)>,
}

/// Every kind of page.
#[derive(Clone)]
pub enum Page {
    List(ListPage),
    Settings(SettingsPage),
    Array(ArrayPage),
}

impl Page {
    pub fn title(&self) -> &'static str {
        match self {
            Page::List(p) => p.title,
            Page::Settings(p) => p.title,
            Page::Array(p) => p.title,
        }
    }
}

/// Moves item `i` one step up (`-1`) or down (`1`), then renumbers
/// `priority_key` 1..n in the new order. Out-of-range moves change nothing.
pub fn move_item(items: &mut [Value], i: usize, delta: isize, priority_key: Option<&str>) -> bool {
    let j = i as isize + delta;
    if i >= items.len() || j < 0 || j as usize >= items.len() {
        return false;
    }
    items.swap(i, j as usize);
    if let Some(k) = priority_key {
        for (n, it) in items.iter_mut().enumerate() {
            if let Some(o) = it.as_object_mut() {
                o.insert(k.to_string(), json!(n as u32 + 1));
            }
        }
    }
    true
}

/// `obj` with every key of `params` written over it. Saves use this so the
/// object goes back to the hub the page is for, even when the server's
/// answer left the hub name empty (`GetHubMsg` does).
pub fn merge(mut obj: Value, params: &Value) -> Value {
    if let (Some(o), Some(p)) = (obj.as_object_mut(), params.as_object()) {
        for (k, v) in p {
            o.insert(k.clone(), v.clone());
        }
    }
    obj
}

pub fn params(f: impl Fn(&Ctx, &Value) -> Value + 'static) -> ParamsFn {
    Rc::new(f)
}

/// `{HubName_str: hub, <key>: row[<row_key>]}`.
pub fn key_param(key: &'static str, row_key: &'static str) -> ParamsFn {
    params(move |ctx, row| ctx.hub_params(json!({ key: get(row, row_key).clone() })))
}

/// `{HubName_str: hub}`.
pub fn hub_only() -> ParamsFn {
    params(|ctx, _| ctx.hub_params(json!({})))
}

#[cfg(test)]
mod tests {
    #[test]
    fn pick_lists_name_users_and_groups() {
        let users = json!({"UserList": [{"Name_str": "bob"}, {"Name_str": "alice"}]});
        let groups = json!({"GroupList": [{"Name_str": "staff"}]});
        assert_eq!(
            lookup_items(&USERS, &users),
            vec![
                ("alice".to_string(), "alice".to_string()),
                ("bob".to_string(), "bob".to_string())
            ]
        );
        assert_eq!(
            lookup_items(&GROUPS, &groups),
            vec![("staff (group)".to_string(), "staff".to_string())]
        );
        assert!(lookup_items(&USERS, &json!({})).is_empty());
    }

    use super::*;

    #[test]
    fn optional_fields_follow_the_server_object() {
        let f = vec![
            Field::text("Ports_str", "Ports").optional(),
            Field::bool("On_bool", "On"),
        ];
        let inputs = vec![Input::Text("1194".into()), Input::Bool(true)];
        let v = apply(&f, &json!({}), &inputs, true).unwrap();
        assert_eq!(v, json!({"On_bool": true}));
        let v = apply(&f, &json!({"Ports_str": ""}), &inputs, true).unwrap();
        assert_eq!(v["Ports_str"], "1194");
    }

    #[test]
    fn choice_over_a_bool_key_reads_and_writes_bools() {
        let f = vec![Field::choice(
            "Discard_bool",
            "Action",
            &[(0, "Pass"), (1, "Discard")],
        )];
        assert_eq!(
            initial(&f[0], &json!({"Discard_bool": true})),
            Input::Choice(1)
        );
        assert_eq!(
            initial(&f[0], &json!({"Discard_bool": false})),
            Input::Choice(0)
        );
        let v = apply(&f, &json!({}), &[Input::Choice(1)], true).unwrap();
        assert_eq!(v, json!({"Discard_bool": true}));
        let v = apply(&f, &json!({}), &[Input::Choice(0)], true).unwrap();
        assert_eq!(v, json!({"Discard_bool": false}));
    }

    #[test]
    fn unset_ipv4_reads_as_empty() {
        let f = Field::ipv4("Dns_ip", "DNS");
        assert_eq!(
            initial(&f, &json!({"Dns_ip": "::"})),
            Input::Text(String::new())
        );
        assert_eq!(
            initial(&f, &json!({"Dns_ip": "1.1.1.1"})),
            Input::Text("1.1.1.1".into())
        );
        let fs = vec![f];
        let empty = [Input::Text(String::new())];
        assert_eq!(
            apply(&fs, &json!({"Dns_ip": "::"}), &empty, true).unwrap()["Dns_ip"],
            "::"
        );
        assert_eq!(
            apply(&fs, &json!({}), &empty, true).unwrap()["Dns_ip"],
            "0.0.0.0"
        );
    }

    #[test]
    fn merge_overrides_hub_name() {
        let v = merge(
            json!({"HubName_str": "", "Msg_bin": ""}),
            &json!({"HubName_str": "H"}),
        );
        assert_eq!(v, json!({"HubName_str": "H", "Msg_bin": ""}));
    }

    fn fields() -> Vec<Field> {
        vec![
            Field::text("HubName_str", "Name").required().create_only(),
            Field::bool("Online_bool", "Online"),
            Field::password("AdminPasswordPlainText_str", "Password"),
            Field::int("MaxSession_u32", "Max sessions", 0, 100),
            Field::choice("HubType_u32", "Type", &[(0, "Standalone"), (1, "Static")]),
            Field::ipv4("Ip_ip", "IP"),
            Field::date("ExpireTime_dt", "Expires"),
        ]
    }

    #[test]
    fn apply_preserves_unshown_fields() {
        let base = json!({"HubName_str":"H","Online_bool":false,"MaxSession_u32":5,"Secret_bin":"AAA=","HubType_u32":1,"Ip_ip":"1.2.3.4","ExpireTime_dt":"1970-01-01T09:00:00.000Z"});
        let f = fields();
        let mut inputs: Vec<Input> = f.iter().map(|x| initial(x, &base)).collect();
        inputs[1] = Input::Bool(true);
        let out = apply(&f, &base, &inputs, true).unwrap();
        let mut expected = base.clone();
        expected["Online_bool"] = json!(true);
        assert_eq!(out, expected);
    }

    #[test]
    fn empty_password_on_edit_is_unchanged() {
        let base = json!({"HubName_str":"H"});
        let f = vec![Field::password("AdminPasswordPlainText_str", "Password").required()];
        let out = apply(&f, &base, &[Input::Text("".into())], true).unwrap();
        assert!(out.get("AdminPasswordPlainText_str").is_none());
        let out = apply(&f, &base, &[Input::Text("pw".into())], true).unwrap();
        assert_eq!(out["AdminPasswordPlainText_str"], "pw");
        let err = apply(&f, &base, &[Input::Text("".into())], false).unwrap_err();
        assert_eq!(err, vec![(0, "Required".to_string())]);
    }

    #[test]
    fn create_only_ignored_when_editing() {
        let f = fields();
        let base = json!({"HubName_str":"H"});
        let mut inputs: Vec<Input> = f.iter().map(|x| initial(x, &base)).collect();
        inputs[0] = Input::Text("CHANGED".into());
        let out = apply(&f, &base, &inputs, true).unwrap();
        assert_eq!(out["HubName_str"], "H");
        let out = apply(&f, &base, &inputs, false).unwrap();
        assert_eq!(out["HubName_str"], "CHANGED");
    }

    #[test]
    fn validation_errors() {
        let f = fields();
        let inputs = vec![
            Input::Text("".into()),
            Input::Bool(false),
            Input::Text("".into()),
            Input::Text("101".into()),
            Input::Choice(0),
            Input::Text("999.1.1.1".into()),
            Input::Text("tomorrow".into()),
        ];
        let errs = apply(&f, &json!({}), &inputs, false).unwrap_err();
        let idx: Vec<usize> = errs.iter().map(|e| e.0).collect();
        assert_eq!(idx, [0, 3, 5, 6]);
        assert_eq!(errs[1].1, "Enter a number from 0 to 100");
    }

    #[test]
    fn dates() {
        assert_eq!(
            parse_date("2030-01-02").unwrap(),
            "2030-01-02T00:00:00.000Z"
        );
        assert_eq!(
            parse_date("2030-01-02 03:04:05").unwrap(),
            "2030-01-02T03:04:05.000Z"
        );
        assert_eq!(parse_date("").unwrap(), "1970-01-01T00:00:00.000Z");
        assert_eq!(date_text("2030-01-02T03:04:05.000Z"), "2030-01-02 03:04:05");
        assert_eq!(date_text("1970-01-01T09:00:00.000Z"), "");
    }

    #[test]
    fn unknown_choice_value_kept_visible() {
        let f = Field::choice("T_u32", "T", &[(0, "A"), (1, "B")]);
        assert_eq!(initial(&f, &json!({"T_u32": 1})), Input::Choice(1));
        assert_eq!(initial(&f, &json!({"T_u32": 7})), Input::Choice(7));
        assert_eq!(choice_label(&[(0, "A")], 7), "7");
        assert_eq!(
            choice_items(&[(0, "A"), (1, "B")], 7),
            vec![(0, "A".into()), (1, "B".into()), (7, "7 (unknown)".into())]
        );
        assert_eq!(choice_items(&[(0, "A")], 0), vec![(0, "A".into())]);
    }

    #[test]
    fn untouched_fields_go_back_verbatim() {
        let fields = vec![
            Field::choice("T_u32", "T", &[(0, "A"), (1, "B")]),
            Field::date("Exp_dt", "Expires"),
            Field::date("Never_dt", "Never"),
            Field::int("N_u32", "N", 1, 10),
            Field::text("Name_str", "Name"),
        ];
        let base = json!({"T_u32": 7, "Exp_dt": "2030-01-02T03:04:05.123Z",
            "Never_dt": "1970-01-01T09:00:00.000Z", "N_u32": 99, "Name_str": "a"});
        let mut inputs: Vec<Input> = fields.iter().map(|f| initial(f, &base)).collect();
        inputs[4] = Input::Text("b".into());
        let out = apply(&fields, &base, &inputs, true).unwrap();
        let mut expected = base.clone();
        expected["Name_str"] = json!("b");
        assert_eq!(out, expected);
        // An edited date is still parsed.
        inputs[1] = Input::Text("2031-01-01 00:00:00".into());
        let out = apply(&fields, &base, &inputs, true).unwrap();
        assert_eq!(out["Exp_dt"], "2031-01-01T00:00:00.000Z");
    }

    #[test]
    fn indexed_keys() {
        let base = json!({"PacketLogConfig_u32": [0, 1, 2]});
        let f = Field::choice(
            "PacketLogConfig_u32[1]",
            "TCP",
            &[(0, "None"), (1, "Header"), (2, "All")],
        );
        assert_eq!(initial(&f, &base), Input::Choice(1));
        let out = apply(&[f], &base, &[Input::Choice(2)], true).unwrap();
        assert_eq!(out["PacketLogConfig_u32"], json!([0, 2, 2]));
        let f = Field::bool("A_bool[2]", "x");
        let out = apply(&[f], &json!({}), &[Input::Bool(true)], true).unwrap();
        assert_eq!(out["A_bool"], json!([0, 0, true]));
    }

    #[test]
    fn binary_kinds_roundtrip() {
        let base = json!({
            "MacAddress_bin": "XhEiM0RV",          // 5E-11-22-33-44-55
            "Serial_bin": "AaL/",                   // 01 A2 FF
            "Msg_bin": "aGVsbG8=",                  // hello
            "SrcIpAddress6_bin": "IAENuAAAAAAAAAAAAAAAAQ==", // 2001:db8::1
            "Ports_u32": [443, 992],
        });
        let f = vec![
            Field::mac("MacAddress_bin", "MAC"),
            Field::hex("Serial_bin", "Serial"),
            Field::text_bin("Msg_bin", "Msg"),
            Field::ipv6_bin("SrcIpAddress6_bin", "v6"),
            Field::u32_list("Ports_u32", "Ports"),
        ];
        let inputs: Vec<Input> = f.iter().map(|x| initial(x, &base)).collect();
        assert_eq!(inputs[0], Input::Text("5E-11-22-33-44-55".into()));
        assert_eq!(inputs[1], Input::Text("01 A2 FF".into()));
        assert_eq!(inputs[2], Input::Text("hello".into()));
        assert_eq!(inputs[3], Input::Text("2001:db8::1".into()));
        assert_eq!(inputs[4], Input::Text("443, 992".into()));
        assert_eq!(apply(&f, &base, &inputs, true).unwrap(), base);
        let bad = vec![
            Input::Text("5E-11".into()),
            Input::Text("XYZ".into()),
            Input::Text("".into()),
            Input::Text("::zz".into()),
            Input::Text("443, x".into()),
        ];
        let idx: Vec<usize> = apply(&f, &base, &bad, true)
            .unwrap_err()
            .iter()
            .map(|e| e.0)
            .collect();
        assert_eq!(idx, [0, 1, 3, 4]);
    }

    #[test]
    fn move_item_renumbers_priorities() {
        let mut items = vec![
            json!({"Id":1,"Priority_u32":10}),
            json!({"Id":2,"Priority_u32":20}),
            json!({"Id":3,"Priority_u32":30}),
        ];
        assert!(move_item(&mut items, 2, -1, Some("Priority_u32")));
        let ids: Vec<u64> = items.iter().map(|i| i["Id"].as_u64().unwrap()).collect();
        assert_eq!(ids, [1, 3, 2]);
        let pr: Vec<u64> = items
            .iter()
            .map(|i| i["Priority_u32"].as_u64().unwrap())
            .collect();
        assert_eq!(pr, [1, 2, 3]);
        assert!(!move_item(&mut items, 0, -1, None));
        assert!(!move_item(&mut items, 2, 1, None));
    }

    #[test]
    fn ctx_params() {
        let ctx = Ctx {
            hub: Some("H".into()),
            ..Default::default()
        };
        let p = key_param("Name_str", "Name_str")(&ctx, &json!({"Name_str":"u"}));
        assert_eq!(p, json!({"HubName_str":"H","Name_str":"u"}));
        assert_eq!(hub_only()(&Ctx::default(), &Value::Null), json!({}));
    }
}
