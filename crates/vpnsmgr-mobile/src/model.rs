//! The screens of the desktop app as a state machine: Kotlin asks for a
//! view, starts an action, and answers the step it gets back. All of it runs
//! on one thread (the catalog is not `Send`); `Manager` gives it one.

use crate::view::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;
use vpnsmgr_core::config::{Profiles, ProxyType, ServerProfile};
use vpnsmgr_core::connect_flow::{self, Outcome};
use vpnsmgr_core::secrets::SecretStore;
use vpnsmgr_core::session::{self, ServerKind, Session};
use vpnsmgr_core::spec::{self, Action, Ctx, Field, Input, Page, Target};
use vpnsmgr_core::{backup, certgen, checks, dashboard, ops, pages, server_form, setup, updates};

/// Output formats of the certificate tool that work on a phone.
const CERT_FORMATS: &[(u32, &str)] = &[
    (0, "X.509 certificate and private key (two PEM files)"),
    (1, "PKCS#12 file (certificate and key, password protected)"),
];

struct PageState {
    server: Uuid,
    ctx: Ctx,
    title: String,
    page: Option<Page>,
    actions: Vec<Action>,
    /// List rows or items, as last loaded (or edited, for items).
    rows: Vec<Value>,
    /// Bumped each time a reload brings different rows; a row index from
    /// an older version may name another row.
    rows_version: u64,
    /// The settings object, or the object holding the items.
    base: Value,
    dirty: bool,
    notice: Option<NoticeView>,
    error: Option<String>,
    /// Server-provided choices for a settings page's text fields.
    picks: HashMap<usize, Vec<Pick>>,
}

#[derive(Clone)]
struct PendingForm {
    title: String,
    ok: String,
    fields: Vec<Field>,
    base: Value,
    editing: bool,
    picks: HashMap<usize, Vec<Pick>>,
    /// What was typed, once submitted.
    inputs: Option<Vec<Input>>,
    error: Option<String>,
}

enum Pending {
    Form(Box<PendingForm>, Then),
    Confirm(Then),
}

/// What to do with a submitted form or a "yes".
#[derive(Clone)]
enum Then {
    Send {
        server: Uuid,
        ctx: Ctx,
        method: &'static str,
        prepare: Option<spec::PrepareFn>,
        ask: Option<spec::ConfirmFn>,
        done: String,
    },
    /// After "Are you sure?": send `value`; on error, back to `form`.
    SendNow {
        server: Uuid,
        method: &'static str,
        value: Value,
        prepare: Option<spec::PrepareFn>,
        done: String,
        form: Box<(PendingForm, Then)>,
    },
    Call {
        server: Uuid,
        method: &'static str,
        params: Value,
        done: String,
    },
    Export {
        server: Uuid,
        method: &'static str,
        params: Value,
        build: spec::ExportFn,
        label: String,
    },
    SettingsNow {
        page: u64,
        value: Value,
    },
    Item {
        page: u64,
        index: Option<usize>,
    },
    AddNow {
        page: u64,
        method: &'static str,
        key: &'static str,
    },
    DeleteNow {
        page: u64,
        method: &'static str,
        params: Value,
    },
    Restart {
        page: u64,
    },
    Setup {
        server: Uuid,
        bridge: bool,
    },
    /// After the review: apply `steps`; "Back" returns to `form`.
    SetupApply {
        server: Uuid,
        steps: Vec<setup::Step>,
        hub: String,
        form: Box<(PendingForm, Then)>,
    },
    Trust {
        server: Uuid,
        fingerprint: String,
        password: String,
    },
    Password {
        server: Uuid,
    },
    ServerSave {
        base: Box<ServerProfile>,
    },
    ServerDelete {
        id: Uuid,
    },
    Certgen,
    Ipsec {
        server: Uuid,
    },
    /// The file password form for exporting servers.
    ExportServers,
    /// Export without a file password, after the warning.
    ExportServersPlain,
    /// The file password of a server list being imported.
    ImportServers {
        data: Vec<u8>,
    },
}

/// A form submitted to `after_form` either moves on or stays open with a message.
enum Flow {
    Next(Step),
    Retry(String),
}

pub struct Model {
    path: PathBuf,
    profiles: Profiles,
    store: Arc<dyn SecretStore>,
    rt: tokio::runtime::Handle,
    sessions: HashMap<Uuid, Session>,
    pages: HashMap<u64, PageState>,
    next_page: u64,
    pending: Option<Pending>,
    /// Proxy passwords the secret store refused to keep.
    proxy_passwords: HashMap<Uuid, String>,
    updates: HashMap<Uuid, (updates::Target, softether_api::update::Update)>,
    /// Why the saved server list was set aside, once.
    load_warning: Option<String>,
}

fn failed(message: impl Into<String>) -> Step {
    Step::Failed {
        message: message.into(),
    }
}

fn done(message: impl Into<String>, reload: bool) -> Step {
    Step::Done {
        message: message.into(),
        reload,
        go_to: None,
        open: None,
    }
}

fn confirm(title: &str, text: &str, ok: &str, dangerous: bool) -> Step {
    Step::Confirm {
        title: title.into(),
        text: text.into(),
        ok_label: ok.into(),
        cancel_label: "Cancel".into(),
        dangerous,
    }
}

fn parse_id(id: &str) -> Option<Uuid> {
    Uuid::parse_str(id).ok()
}

fn kind_view(f: &Field, value: &Input) -> FieldKind {
    use spec::FieldKind as K;
    match &f.kind {
        K::Text => FieldKind::Text,
        K::Multiline => FieldKind::Multiline,
        K::Password => FieldKind::Password,
        K::Int { min, max } => FieldKind::Number {
            min: *min,
            max: *max,
        },
        K::Bool => FieldKind::Bool,
        K::Choice(opts) => {
            let v = match value {
                Input::Choice(v) => *v,
                _ => 0,
            };
            FieldKind::Choice {
                options: spec::choice_items(opts, v)
                    .into_iter()
                    .map(|(value, label)| Choice { value, label })
                    .collect(),
            }
        }
        K::Ipv4 => FieldKind::Ipv4,
        K::Ip => FieldKind::Ip,
        K::Date => FieldKind::Date,
        K::ReadOnly => FieldKind::ReadOnly,
        K::U32List => FieldKind::NumberList,
        K::Mac => FieldKind::Mac,
        K::Hex => FieldKind::Hex,
        K::TextBin => FieldKind::TextBin,
        K::Ipv6Bin => FieldKind::Ipv6,
        K::File => FieldKind::File,
        K::Section => FieldKind::Section,
    }
}

fn input_view(i: &Input) -> InputValue {
    match i {
        Input::Text(t) => InputValue::Text { text: t.clone() },
        Input::Bool(b) => InputValue::Bool { value: *b },
        Input::Choice(c) => InputValue::Choice { value: *c },
    }
}

fn to_input(v: InputValue) -> Input {
    match v {
        InputValue::Text { text } => Input::Text(text),
        InputValue::Bool { value } => Input::Bool(value),
        InputValue::Choice { value } => Input::Choice(value),
    }
}

/// Android has no system keychain in the desktop sense; say where it goes.
fn label_of(f: &Field) -> String {
    match f.key {
        "save_password" => "Remember the password on this device".into(),
        _ => f.label.into(),
    }
}

fn help_of(f: &Field) -> Option<String> {
    match f.key {
        "proxy_password" => Some("Kept encrypted on this device.".into()),
        _ => f.help.map(String::from),
    }
}

/// The form as Kotlin draws it, with what was typed and the errors, if any.
fn form_view(pf: &PendingForm, errors: &[(usize, String)]) -> FormView {
    let fields = pf
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let value = pf
                .inputs
                .as_ref()
                .and_then(|v| v.get(i).cloned())
                .unwrap_or_else(|| spec::initial(f, &pf.base));
            FieldView {
                key: f.key.into(),
                label: label_of(f),
                kind: kind_view(f, &value),
                required: f.required,
                help: help_of(f),
                editable: f.kind != spec::FieldKind::ReadOnly && !(pf.editing && f.create_only),
                visible: f.applies_to(&pf.base),
                value: input_view(&value),
                picks: pf.picks.get(&i).cloned().unwrap_or_default(),
                error: errors.iter().find(|e| e.0 == i).map(|e| e.1.clone()),
            }
        })
        .collect();
    FormView {
        title: pf.title.clone(),
        ok_label: pf.ok.clone(),
        fields,
        error: pf.error.clone(),
    }
}

/// The lists offered next to text fields (users, groups, hubs, adapters).
/// A list the server refuses is left out.
async fn load_picks(
    client: &softether_api::Client,
    ctx: &Ctx,
    fields: &[spec::Field],
    editing: bool,
) -> HashMap<usize, Vec<Pick>> {
    let params = ctx.hub_params(json!({}));
    let mut picks = HashMap::new();
    for (i, f) in fields.iter().enumerate() {
        let editable = !(editing && f.create_only);
        if f.lookup.is_empty() || !editable || f.kind != spec::FieldKind::Text {
            continue;
        }
        let mut items = vec![];
        for l in f.lookup {
            if let Ok(r) = ops::call(client, l.method, &params).await {
                items.extend(
                    spec::lookup_items(l, &r)
                        .into_iter()
                        .map(|(label, value)| Pick { label, value }),
                );
            }
        }
        if !items.is_empty() {
            picks.insert(i, items);
        }
    }
    picks
}

fn plain_form(
    title: &str,
    ok: &str,
    fields: Vec<Field>,
    base: Value,
    editing: bool,
) -> PendingForm {
    PendingForm {
        title: title.into(),
        ok: ok.into(),
        fields,
        base,
        editing,
        picks: HashMap::new(),
        inputs: None,
        error: None,
    }
}

fn table(columns: &[spec::Column], rows: &[Value]) -> TableView {
    TableView {
        columns: columns.iter().map(|c| c.header.to_string()).collect(),
        rows: rows
            .iter()
            .map(|r| columns.iter().map(|c| (c.cell)(r)).collect())
            .collect(),
    }
}

fn pairs(rows: Vec<(impl Into<String>, String)>) -> Vec<Pair> {
    rows.into_iter()
        .map(|(l, v)| Pair {
            label: l.into(),
            value: v,
        })
        .collect()
}

/// Which action tapping a row runs: open, edit, or details.
fn default_action(actions: &[Action]) -> Option<u32> {
    let find = |f: &dyn Fn(&Action) -> bool| actions.iter().position(f).map(|i| i as u32);
    find(&|a| matches!(a, Action::Open { .. }))
        .or_else(|| find(&|a| matches!(a, Action::Edit { .. })))
        .or_else(|| {
            find(&|a| {
                matches!(
                    a,
                    Action::Details {
                        needs_row: true,
                        ..
                    }
                )
            })
        })
}

fn action_views(actions: &[Action]) -> Vec<ActionView> {
    actions
        .iter()
        .enumerate()
        .map(|(i, a)| ActionView {
            index: i as u32,
            label: a.label().into(),
            needs_row: a.needs_row(),
        })
        .collect()
}

impl Model {
    pub fn new(path: PathBuf, store: Arc<dyn SecretStore>, rt: tokio::runtime::Handle) -> Model {
        let (profiles, load_warning) = Profiles::load_or_set_aside(&path);
        Model {
            path,
            profiles,
            store,
            rt,
            sessions: HashMap::new(),
            pages: HashMap::new(),
            next_page: 1,
            pending: None,
            proxy_passwords: HashMap::new(),
            updates: HashMap::new(),
            load_warning,
        }
    }

    fn save(&self) -> Result<(), String> {
        self.profiles
            .save(&self.path)
            .map_err(|e| format!("Could not save the server list: {e}"))
    }

    /// Why the saved server list could not be read, once.
    pub fn take_load_warning(&mut self) -> Option<String> {
        self.load_warning.take()
    }

    // ----- saved servers -----

    pub fn servers(&self) -> Vec<ServerItem> {
        self.profiles
            .servers
            .iter()
            .map(|p| ServerItem {
                id: p.id.to_string(),
                name: p.name.clone(),
                host: p.host.clone(),
                port: p.port,
                hub: p.hub.clone().filter(|h| !h.is_empty()),
                save_password: p.save_password,
                connected: self.sessions.contains_key(&p.id),
            })
            .collect()
    }

    /// The add (no id) or edit server form.
    pub fn edit_server(&mut self, id: Option<&str>) -> Step {
        let editing = id.is_some();
        let base = match id {
            Some(id) => match parse_id(id).and_then(|i| self.profiles.get(i).cloned()) {
                Some(p) => p,
                None => return failed("This server is no longer in the list."),
            },
            None => {
                let mut p = ServerProfile::new("");
                p.name.clear();
                p
            }
        };
        let proxy = self.proxy_password(&base);
        let pf = plain_form(
            if editing { "Edit server" } else { "New server" },
            "Save",
            server_form::server_fields(),
            server_form::profile_to_form(&base, &proxy),
            false,
        );
        self.show_form(
            pf,
            Then::ServerSave {
                base: Box::new(base),
            },
        )
    }

    pub fn delete_server(&mut self, id: &str) -> Step {
        let Some(p) = parse_id(id).and_then(|i| self.profiles.get(i)) else {
            return Step::Idle;
        };
        let text = format!(
            "Remove \"{}\" from the list? Its saved password is deleted too.",
            p.name
        );
        self.pending = Some(Pending::Confirm(Then::ServerDelete { id: p.id }));
        confirm("Delete server", &text, "Delete", true)
    }

    fn proxy_password(&self, p: &ServerProfile) -> String {
        self.proxy_passwords.get(&p.id).cloned().unwrap_or_else(|| {
            self.store
                .get(p.proxy_secret_id())
                .ok()
                .flatten()
                .unwrap_or_default()
        })
    }

    fn save_proxy_password(&mut self, p: &ServerProfile, pw: &str) {
        let id = p.proxy_secret_id();
        let used = p.proxy_type != ProxyType::Direct && !p.proxy_user.is_empty() && !pw.is_empty();
        if !used {
            let _ = self.store.delete(id);
            self.proxy_passwords.remove(&p.id);
        } else if self.store.set(id, pw).is_err() {
            self.proxy_passwords.insert(p.id, pw.to_string());
        } else {
            self.proxy_passwords.remove(&p.id);
        }
    }

    // ----- connecting -----

    /// Connects with `password`, the saved one, or after asking.
    pub async fn connect(&mut self, id: &str, password: Option<String>) -> Step {
        let Some(profile) = parse_id(id).and_then(|i| self.profiles.get(i).cloned()) else {
            return failed("This server is no longer in the list.");
        };
        let password =
            password.or_else(|| connect_flow::saved_password(&profile, self.store.as_ref()));
        let Some(password) = password else {
            return self.ask_password(&profile, None);
        };
        let proxy = self.proxy_password(&profile);
        let r = session::connect(&profile, &password, &proxy, self.rt.clone()).await;
        match connect_flow::classify(r) {
            Outcome::Connected(s) => {
                let warning =
                    connect_flow::remember_password(&s.profile, &password, self.store.as_ref());
                let root = match s.hub_admin() {
                    Some(h) => ScopeKind::Hub { name: h.into() },
                    None => ScopeKind::Server,
                };
                self.sessions.insert(profile.id, *s);
                match (self.scope(id, root), warning) {
                    (Some(scope), None) => Step::Open { scope },
                    (Some(scope), Some(w)) => Step::Done {
                        message: w,
                        reload: false,
                        go_to: None,
                        open: Some(scope),
                    },
                    (None, _) => failed("Connected, but the server is gone from the list."),
                }
            }
            Outcome::AskPassword { error } => self.ask_password(&profile, error),
            Outcome::Trust { fingerprint } => {
                let text = server_form::trust_question(&fingerprint);
                self.pending = Some(Pending::Confirm(Then::Trust {
                    server: profile.id,
                    fingerprint,
                    password,
                }));
                confirm("Trust this server?", &text, "Trust and connect", false)
            }
            Outcome::CertChanged { pinned, presented } => {
                let text = server_form::changed_warning(&pinned, &presented);
                self.pending = Some(Pending::Confirm(Then::Trust {
                    server: profile.id,
                    fingerprint: presented,
                    password,
                }));
                confirm(
                    "The server's certificate has changed",
                    &text,
                    "Trust the new certificate",
                    true,
                )
            }
            Outcome::Failed(msg) => failed(msg),
        }
    }

    fn ask_password(&mut self, p: &ServerProfile, error: Option<String>) -> Step {
        let who = if p.hub.as_deref().is_some_and(|h| !h.is_empty()) {
            "The virtual hub's administrator password."
        } else {
            "The server administrator password."
        };
        let fields = vec![Field::password("password", "Password").required().help(who)];
        let mut pf = plain_form(
            &format!("Connect to {}", p.name),
            "Connect",
            fields,
            json!({}),
            false,
        );
        pf.error = error;
        self.show_form(pf, Then::Password { server: p.id })
    }

    pub fn disconnect(&mut self, id: &str) {
        if let Some(id) = parse_id(id) {
            self.sessions.remove(&id);
            self.updates.remove(&id);
            self.pages.retain(|_, p| p.server != id);
            if matches!(&self.pending, Some(Pending::Form(_, Then::Password { server })) if *server == id)
            {
                self.pending = None;
            }
        }
    }

    /// As the official manager, once per server (the server keeps the flag):
    /// offer to set up IPsec after connecting.
    pub async fn after_connect(&mut self, id: &str) -> Step {
        let Some(s) = parse_id(id).and_then(|i| self.sessions.get(&i)) else {
            return Step::Idle;
        };
        if s.hub_admin().is_some() || !checks::ask_ipsec(&|c| s.caps.has(c)) {
            return Step::Idle;
        }
        let server = s.profile.id;
        let r = ops::call(&s.client, "Debug", &checks::ipsec_flag_get()).await;
        if checks::ipsec_already_asked(&r) {
            return Step::Idle;
        }
        self.pending = Some(Pending::Confirm(Then::Ipsec { server }));
        Step::Confirm {
            title: "Set up IPsec?".into(),
            text: checks::IPSEC_QUESTION.into(),
            ok_label: "Set up IPsec".into(),
            cancel_label: "Not now".into(),
            dangerous: false,
        }
    }

    /// Asks SoftEther's update service whether the server has a newer build.
    pub async fn check_update(&mut self, id: &str) -> Option<UpdateView> {
        use softether_api::update;
        if !self.profiles.check_updates {
            return None;
        }
        let s = parse_id(id).and_then(|i| self.sessions.get(&i))?;
        if s.hub_admin().is_some() {
            return None;
        }
        let server = s.profile.id;
        let t = updates::Target::new(
            &s.info.server_family_name,
            &s.info.server_product_name,
            s.info.server_build_int,
            s.kind == ServerKind::Bridge,
            &s.profile.host,
        )?;
        let pins: Vec<&str> = update::CERT_SHA1.to_vec();
        let u = update::check(
            update::URL_GLOBAL,
            &pins,
            &t.family,
            &t.software,
            t.build,
            &self.rt,
        )
        .await
        .ok()??;
        if !updates::should_tell(&self.profiles, &t, &u) {
            return None;
        }
        let view = UpdateView {
            text: format!(
                "A newer build of this server is available: {} (build {}, released {}).",
                u.version, u.build, u.date
            ),
            url: u.url.clone(),
        };
        self.updates.insert(server, (t, u));
        Some(view)
    }

    pub fn dismiss_update(&mut self, id: &str, forever: bool) {
        if let Some((t, u)) = parse_id(id).and_then(|i| self.updates.remove(&i))
            && forever
        {
            self.profiles.ignored_updates.insert(t.key(), u.build);
            let _ = self.save();
        }
    }

    // ----- scopes and pages -----

    fn catalog(&self, server: Uuid, scope: &ScopeKind) -> Option<(Ctx, Vec<(&'static str, Page)>)> {
        let s = self.sessions.get(&server)?;
        let has = |c: &str| s.caps.has(c);
        let base = Ctx {
            hub: None,
            in_vm: s.caps.has("b_is_in_vm"),
            local: checks::is_local(&s.profile.host),
        };
        Some(match scope {
            ScopeKind::Server => (
                base,
                pages::server_pages(s.kind, s.hub_admin().is_some(), &has),
            ),
            ScopeKind::Hub { name } => (
                Ctx {
                    hub: Some(name.clone()),
                    ..base
                },
                pages::hub_pages(s.kind, &has),
            ),
            ScopeKind::Switch { name } => (
                Ctx {
                    hub: Some(name.clone()),
                    ..base
                },
                pages::l3_switch_pages(),
            ),
        })
    }

    pub fn scope(&self, id: &str, scope: ScopeKind) -> Option<ScopeView> {
        let server = parse_id(id)?;
        let s = self.sessions.get(&server)?;
        let (_, catalog) = self.catalog(server, &scope)?;
        let title = match &scope {
            ScopeKind::Server => s.profile.name.clone(),
            ScopeKind::Hub { name } => format!("Virtual hub {name}"),
            ScopeKind::Switch { name } => format!("Layer 3 switch {name}"),
        };
        Some(ScopeView {
            server: id.into(),
            dashboard: scope == ScopeKind::Server && s.hub_admin().is_none(),
            title,
            pages: catalog
                .iter()
                .enumerate()
                .map(|(i, (n, _))| PageEntry {
                    index: i as u32,
                    title: (*n).into(),
                })
                .collect(),
            scope,
        })
    }

    /// Opens page `index` of `scope`; returns its id, or 0 if the server is gone.
    pub fn open_page(&mut self, id: &str, scope: ScopeKind, index: u32) -> u64 {
        let Some(server) = parse_id(id) else { return 0 };
        let Some((ctx, mut catalog)) = self.catalog(server, &scope) else {
            return 0;
        };
        if index as usize >= catalog.len() {
            return 0;
        }
        let (title, page) = catalog.swap_remove(index as usize);
        let actions = match &page {
            Page::List(p) => p.actions.clone(),
            Page::Settings(p) => p.actions.clone(),
            Page::Array(_) => vec![],
        };
        self.add_page(PageState {
            server,
            ctx,
            title: title.into(),
            page: Some(page),
            actions,
            rows: vec![],
            rows_version: 0,
            base: Value::Null,
            dirty: false,
            notice: None,
            error: None,
            picks: HashMap::new(),
        })
    }

    fn add_page(&mut self, st: PageState) -> u64 {
        let id = self.next_page;
        self.next_page += 1;
        self.pages.insert(id, st);
        id
    }

    pub fn close_page(&mut self, page: u64) {
        self.pages.remove(&page);
    }

    fn client(&self, server: Uuid) -> Option<softether_api::Client> {
        self.sessions.get(&server).map(|s| s.client.clone())
    }

    /// Reads the page from the server. Unsaved item edits are kept.
    pub async fn load_page(&mut self, page: u64) -> Option<PageView> {
        let st = self.pages.get(&page)?;
        let client = self.client(st.server)?;
        let ctx = st.ctx.clone();
        // Choices for settings fields are read once per page.
        let picks = match st.page.as_ref()? {
            Page::Settings(p) if p.set.is_some() && st.picks.is_empty() => {
                Some(load_picks(&client, &ctx, &p.fields, true).await)
            }
            _ => None,
        };
        let st = self.pages.get(&page)?;
        let (result, notice) = match st.page.as_ref()? {
            Page::List(p) => {
                let r = ops::call(&client, p.method, &(p.params)(&ctx, &Value::Null)).await;
                let notice = match p.notice {
                    Some(n) => ops::call(&client, n.method, &json!({}))
                        .await
                        .ok()
                        .and_then(|v| (n.text)(&ctx, &v))
                        .map(|t| NoticeView {
                            text: t.text,
                            link_label: t.link.map(|l| l.0.into()),
                            link_url: t.link.map(|l| l.1.into()),
                            restart: t.restart,
                        }),
                    None => None,
                };
                (
                    r.map(|v| {
                        let mut rows = ops::rows(&v, p.rows);
                        if let Some(keep) = p.keep {
                            rows.retain(|r| keep(&ctx, r));
                        }
                        (v, Some(rows))
                    }),
                    notice,
                )
            }
            Page::Settings(p) => {
                let params = (p.params)(&ctx, &Value::Null);
                let r = ops::call(&client, p.get, &params).await;
                (r.map(|v| (spec::merge(v, &params), None)), None)
            }
            Page::Array(p) => {
                let params = (p.params)(&ctx, &Value::Null);
                let r = ops::call(&client, p.get, &params).await;
                let rows_key = p.array;
                (
                    r.map(|v| {
                        let rows = ops::rows(&v, rows_key);
                        (spec::merge(v, &params), Some(rows))
                    }),
                    None,
                )
            }
        };
        let st = self.pages.get_mut(&page)?;
        match result {
            Ok((base, rows)) => {
                st.error = None;
                st.base = base;
                if let Some(rows) = rows
                    && !st.dirty
                {
                    if st.rows != rows {
                        st.rows_version += 1;
                    }
                    st.rows = rows;
                }
            }
            Err(e) => st.error = Some(e),
        }
        st.notice = notice;
        if let Some(picks) = picks {
            st.picks = picks;
        }
        self.page_view(page)
    }

    /// The page as last loaded, with local item edits.
    pub fn page_view(&self, page: u64) -> Option<PageView> {
        let st = self.pages.get(&page)?;
        let p = st.page.as_ref()?;
        let mut view = PageView {
            id: page,
            title: st.title.clone(),
            description: None,
            kind: PageKind::List,
            table: TableView {
                columns: vec![],
                rows: vec![],
            },
            actions: action_views(&st.actions),
            default_action: None,
            form: None,
            notice: st.notice.clone(),
            items: None,
            live: false,
            error: st.error.clone(),
            rows_version: st.rows_version,
        };
        match p {
            Page::List(p) => {
                view.description = p.description.map(String::from);
                view.table = table(&p.columns, &st.rows);
                view.default_action = default_action(&st.actions);
                view.live = p.live;
            }
            Page::Settings(p) => {
                view.description = p.description.map(String::from);
                view.kind = if p.set.is_some() {
                    PageKind::Settings
                } else {
                    PageKind::ReadOnly
                };
                view.live = p.live && p.set.is_none();
                if !st.base.is_null() {
                    let mut pf = plain_form(
                        p.title,
                        "Save",
                        p.fields.clone(),
                        st.base.clone(),
                        p.set.is_some(),
                    );
                    pf.picks = st.picks.clone();
                    view.form = Some(form_view(&pf, &[]));
                }
            }
            Page::Array(p) => {
                view.description = p.description.map(String::from);
                view.kind = PageKind::Items;
                view.table = table(&p.columns, &st.rows);
                view.items = Some(ItemsView {
                    can_add_delete: p.can_add_delete,
                    dirty: st.dirty,
                    add_now: p.add_now.is_some(),
                    delete_now: p.delete_now.is_some(),
                });
            }
        }
        Some(view)
    }

    // ----- actions -----

    /// Starts action `index` of a page on row `row` of the rows the page
    /// showed at `rows_version`.
    pub async fn start_action(
        &mut self,
        page: u64,
        index: u32,
        row: Option<u32>,
        rows_version: u64,
    ) -> Step {
        let Some(st) = self.pages.get(&page) else {
            return failed("This page is closed.");
        };
        if row.is_some() && rows_version != st.rows_version {
            return failed("The list changed while you chose; check the row and try again.");
        }
        let Some(action) = st.actions.get(index as usize).cloned() else {
            return failed("Unknown action.");
        };
        let row = match row {
            Some(r) => match st.rows.get(r as usize) {
                Some(v) => v.clone(),
                None => return failed("That row is gone; reload the page."),
            },
            None => Value::Null,
        };
        if action.needs_row() && row.is_null() {
            return failed("Choose a row first.");
        }
        let (server, ctx) = (st.server, st.ctx.clone());
        let Some(client) = self.client(server) else {
            return failed("Not connected.");
        };
        match action {
            Action::Form {
                label,
                method,
                form,
                base,
                ..
            } => {
                let pf = plain_form(
                    form.title,
                    "OK",
                    form.fields.clone(),
                    base(&ctx, &row),
                    false,
                );
                let then = Then::Send {
                    server,
                    ctx: ctx.clone(),
                    method,
                    prepare: form.prepare,
                    ask: form.confirm,
                    done: format!("{label}: done"),
                };
                self.show_form_with_picks(pf, then, &client, &ctx).await
            }
            Action::Edit {
                get,
                set,
                form,
                key,
                ..
            } => {
                let params = key(&ctx, &row);
                let obj = match ops::call(&client, get, &params).await {
                    Ok(v) => spec::merge(form.with_defaults(v), &params),
                    Err(e) => return failed(e),
                };
                let pf = plain_form(form.title, "OK", form.fields.clone(), obj, true);
                let then = Then::Send {
                    server,
                    ctx: ctx.clone(),
                    method: set,
                    prepare: form.prepare,
                    ask: form.confirm,
                    done: "Saved".into(),
                };
                self.show_form_with_picks(pf, then, &client, &ctx).await
            }
            Action::Delete {
                label,
                method,
                key,
                confirm: text,
            } => {
                self.pending = Some(Pending::Confirm(Then::Call {
                    server,
                    method,
                    params: key(&ctx, &row),
                    done: format!("{label}: done"),
                }));
                confirm(label, text, label, true)
            }
            Action::Call {
                label,
                method,
                params,
                confirm: text,
                ..
            } => {
                let then = Then::Call {
                    server,
                    method,
                    params: params(&ctx, &row),
                    done: format!("{label}: done"),
                };
                match text {
                    Some(t) => {
                        self.pending = Some(Pending::Confirm(then));
                        confirm(label, t, label, false)
                    }
                    None => self.run(then).await,
                }
            }
            Action::Details {
                label, method, key, ..
            } => match ops::call(&client, method, &key(&ctx, &row)).await {
                Ok(v) => Step::Details {
                    title: label.into(),
                    rows: pairs(ops::details(&v)),
                },
                Err(e) => failed(e),
            },
            Action::SaveFile {
                method,
                params,
                bin_key,
                file_name,
                chunked,
                ..
            } => {
                let p = params(&ctx, &row);
                let data = if chunked {
                    ops::read_chunked(&client, method, &p, bin_key).await
                } else {
                    ops::read_bin(&client, method, &p, bin_key).await
                };
                match data {
                    Ok(d) if d.is_empty() => failed("The server returned an empty file."),
                    Ok(d) => Step::SaveFiles {
                        files: vec![FileOut {
                            name: file_name(&row),
                            data: d,
                        }],
                    },
                    Err(e) => failed(e),
                }
            }
            Action::Open { target, .. } => {
                let scope = match target {
                    Target::Hub => ScopeKind::Hub {
                        name: spec::get_str(&row, "HubName_str"),
                    },
                    Target::L3Switch => ScopeKind::Switch {
                        name: spec::get_str(&row, "Name_str"),
                    },
                };
                match self.scope(&server.to_string(), scope) {
                    Some(scope) => Step::Open { scope },
                    None => failed("Not connected."),
                }
            }
            Action::Export {
                label,
                method,
                params,
                form,
                build,
                ..
            } => {
                let then = Then::Export {
                    server,
                    method,
                    params: params(&ctx, &row),
                    build,
                    label: label.trim_end_matches('…').into(),
                };
                match form {
                    Some(f) => self.show_form(
                        plain_form(f.title, "Save", f.fields.clone(), json!({}), false),
                        then,
                    ),
                    None => match self.export(then, json!({})).await {
                        Flow::Next(s) => s,
                        Flow::Retry(e) => failed(e),
                    },
                }
            }
            Action::Related {
                method,
                params,
                rows,
                columns,
                keep,
                title,
                ..
            } => match ops::call(&client, method, &params(&ctx, &row)).await {
                Ok(v) => Step::Table {
                    title: title(&row),
                    table: table(&columns(), &spec::related_rows(&v, rows, &row, keep)),
                },
                Err(e) => failed(e),
            },
        }
    }

    fn show_form(&mut self, pf: PendingForm, then: Then) -> Step {
        let form = form_view(&pf, &[]);
        self.pending = Some(Pending::Form(Box::new(pf), then));
        Step::Form { form }
    }

    /// Fills the lists offered next to text fields (users, groups, hubs,
    /// adapters), then shows the form. A list the server refuses is left out.
    async fn show_form_with_picks(
        &mut self,
        mut pf: PendingForm,
        then: Then,
        client: &softether_api::Client,
        ctx: &Ctx,
    ) -> Step {
        pf.picks = load_picks(client, ctx, &pf.fields, pf.editing).await;
        self.show_form(pf, then)
    }

    /// Runs a step that needs no more input.
    async fn run(&mut self, then: Then) -> Step {
        match then {
            Then::ExportServersPlain => self.export_file(None),
            Then::Call {
                server,
                method,
                params,
                done: msg,
            } => {
                let Some(client) = self.client(server) else {
                    return failed("Not connected.");
                };
                match ops::call(&client, method, &params).await {
                    Ok(_) => done(msg, true),
                    Err(e) => Step::Failed { message: e },
                }
            }
            Then::SendNow {
                server,
                method,
                value,
                prepare,
                done: msg,
                form,
            } => match self.send(server, method, value, prepare).await {
                Ok(()) => done(msg, true),
                Err(e) => {
                    let (mut pf, then) = *form;
                    pf.error = Some(e);
                    let view = form_view(&pf, &[]);
                    self.pending = Some(Pending::Form(Box::new(pf), then));
                    Step::Invalid { form: view }
                }
            },
            Then::SettingsNow { page, value } => self.save_settings_now(page, value).await,
            Then::DeleteNow {
                page,
                method,
                params,
            } => {
                let Some(client) = self.pages.get(&page).and_then(|p| self.client(p.server)) else {
                    return failed("Not connected.");
                };
                match ops::call(&client, method, &params).await {
                    Ok(_) => done("Rule deleted", true),
                    Err(e) => failed(e),
                }
            }
            Then::Restart { page } => {
                let Some(client) = self.pages.get(&page).and_then(|p| self.client(p.server)) else {
                    return failed("Not connected.");
                };
                let pause = || tokio::time::sleep(Duration::from_secs(1));
                match checks::restart_and_wait(&client, pause, 90).await {
                    Ok(()) => done("The VPN Server service restarted.", true),
                    Err(e) => failed(e),
                }
            }
            Then::SetupApply {
                server, steps, hub, ..
            } => {
                let Some(client) = self.client(server) else {
                    return failed("Not connected.");
                };
                for (i, s) in steps.iter().enumerate() {
                    if let Err(e) = ops::call(&client, s.method, &s.params).await {
                        let before = if i > 0 {
                            format!(" The {i} step(s) before it were applied.")
                        } else {
                            String::new()
                        };
                        return failed(format!("{} failed: {e}{before}", s.label));
                    }
                }
                Step::Done {
                    message: "Easy setup finished".into(),
                    reload: true,
                    go_to: None,
                    open: self.scope(&server.to_string(), ScopeKind::Hub { name: hub }),
                }
            }
            Then::Trust {
                server,
                fingerprint,
                password,
            } => {
                if connect_flow::pin(&mut self.profiles, server, &fingerprint).is_none() {
                    return failed("This server is no longer in the list.");
                }
                if let Err(e) = self.save() {
                    return failed(e);
                }
                self.connect(&server.to_string(), Some(password)).await
            }
            Then::ServerDelete { id } => {
                if let Some(p) = self.profiles.get(id).cloned() {
                    connect_flow::forget_secrets(&p, self.store.as_ref());
                }
                self.profiles.remove(id);
                self.disconnect(&id.to_string());
                self.proxy_passwords.remove(&id);
                match self.save() {
                    Ok(()) => done("", true),
                    Err(e) => failed(e),
                }
            }
            Then::Ipsec { server } => {
                self.mark_ipsec(server).await;
                Step::Done {
                    message: String::new(),
                    reload: false,
                    go_to: Some("IPsec / L2TP".into()),
                    open: None,
                }
            }
            // The rest need a form first.
            _ => Step::Idle,
        }
    }

    async fn mark_ipsec(&self, server: Uuid) {
        if let Some(client) = self.client(server) {
            let _ = ops::call(&client, "Debug", &checks::ipsec_flag_set()).await;
        }
    }

    async fn send(
        &self,
        server: Uuid,
        method: &str,
        value: Value,
        prepare: Option<spec::PrepareFn>,
    ) -> Result<(), String> {
        let client = self.client(server).ok_or("Not connected.")?;
        let value = match prepare {
            Some(f) => f(&value)?,
            None => value,
        };
        ops::call(&client, method, &value).await.map(|_| ())
    }

    async fn export(&self, then: Then, values: Value) -> Flow {
        let Then::Export {
            server,
            method,
            params,
            build,
            label,
        } = then
        else {
            return Flow::Next(Step::Idle);
        };
        let Some(client) = self.client(server) else {
            return Flow::Retry("Not connected.".into());
        };
        let files = match ops::call(&client, method, &params).await {
            Ok(r) => build(&r, &values),
            Err(e) => Err(e),
        };
        match files {
            Ok(files) => Flow::Next(Step::SaveFiles {
                files: files
                    .into_iter()
                    .map(|(name, data)| FileOut { name, data })
                    .collect(),
            }),
            Err(e) => Flow::Retry(format!("{label}: {e}")),
        }
    }

    /// The answer to the last `Confirm`.
    pub async fn answer(&mut self, yes: bool) -> Step {
        let Some(Pending::Confirm(then)) = self.pending.take() else {
            return Step::Idle;
        };
        if yes {
            return self.run(then).await;
        }
        match then {
            Then::Ipsec { server } => self.mark_ipsec(server).await,
            // "Cancel" on "Are you sure?" goes back to the form.
            Then::SendNow { form, .. } | Then::SetupApply { form, .. } => {
                let (pf, then) = *form;
                let view = form_view(&pf, &[]);
                self.pending = Some(Pending::Form(Box::new(pf), then));
                return Step::Form { form: view };
            }
            _ => {}
        }
        Step::Idle
    }

    /// Closes the open form.
    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// The values of the open form, one per field.
    pub async fn submit(&mut self, values: Vec<InputValue>) -> Step {
        let Some(Pending::Form(pf, then)) = self.pending.take() else {
            return failed("There is no form to submit.");
        };
        let mut pf = *pf;
        if values.len() != pf.fields.len() {
            return failed("The form does not match; open it again.");
        }
        let inputs: Vec<Input> = values.into_iter().map(to_input).collect();
        pf.inputs = Some(inputs.clone());
        pf.error = None;
        let value = match spec::apply(&pf.fields, &pf.base, &inputs, pf.editing) {
            Ok(v) => v,
            Err(errors) => {
                let view = form_view(&pf, &errors);
                self.pending = Some(Pending::Form(Box::new(pf), then));
                return Step::Invalid { form: view };
            }
        };
        let keep = then.clone();
        match self.after_form(&pf, value, then).await {
            Flow::Next(step) => step,
            Flow::Retry(e) => {
                pf.error = Some(e);
                let view = form_view(&pf, &[]);
                self.pending = Some(Pending::Form(Box::new(pf), keep));
                Step::Invalid { form: view }
            }
        }
    }

    async fn after_form(&mut self, pf: &PendingForm, value: Value, then: Then) -> Flow {
        match then {
            Then::Send {
                server,
                ctx,
                method,
                prepare,
                ask,
                done: msg,
            } => {
                if let Some(q) = ask.and_then(|a| a(&ctx, &value)) {
                    let back = Then::Send {
                        server,
                        ctx,
                        method,
                        prepare,
                        ask,
                        done: msg.clone(),
                    };
                    self.pending = Some(Pending::Confirm(Then::SendNow {
                        server,
                        method,
                        value,
                        prepare,
                        done: msg,
                        form: Box::new((pf.clone(), back)),
                    }));
                    let mut step = confirm("Are you sure?", &q, "Continue", true);
                    if let Step::Confirm { cancel_label, .. } = &mut step {
                        *cancel_label = "Back".into();
                    }
                    return Flow::Next(step);
                }
                match self.send(server, method, value, prepare).await {
                    Ok(()) => Flow::Next(done(msg, true)),
                    Err(e) => Flow::Retry(e),
                }
            }
            t @ Then::Export { .. } => self.export(t, value).await,
            Then::Item { page, index } => {
                let Some(st) = self.pages.get_mut(&page) else {
                    return Flow::Next(failed("This page is closed."));
                };
                match index {
                    Some(i) if i < st.rows.len() => st.rows[i] = value,
                    Some(_) => return Flow::Next(failed("That item is gone.")),
                    None => st.rows.push(value),
                }
                st.dirty = true;
                Flow::Next(done("", false))
            }
            Then::AddNow { page, method, key } => {
                let Some(st) = self.pages.get(&page) else {
                    return Flow::Next(failed("This page is closed."));
                };
                let params = st.ctx.hub_params(json!({ key: [value] }));
                match self.send(st.server, method, params, None).await {
                    Ok(()) => Flow::Next(done("Rule added", true)),
                    Err(e) => Flow::Retry(e),
                }
            }
            Then::Setup { server, bridge } => {
                let Some(client) = self.client(server) else {
                    return Flow::Retry("Not connected.".into());
                };
                let hubs = ops::call(&client, "EnumHub", &json!({})).await.map(|r| {
                    ops::rows(&r, "HubList")
                        .iter()
                        .map(|h| spec::get_str(h, "HubName_str"))
                        .collect::<Vec<_>>()
                });
                match hubs.and_then(|h| setup::plan(&value, &h, bridge)) {
                    Ok(steps) => {
                        let deletes = steps.iter().any(|s| s.method == "DeleteHub");
                        let mut text = "These changes will be made, in this order:".to_string();
                        for s in &steps {
                            text.push_str("\n•  ");
                            text.push_str(&s.label);
                        }
                        let hub = setup::hub_of(&value, bridge);
                        let form = Box::new((pf.clone(), Then::Setup { server, bridge }));
                        self.pending = Some(Pending::Confirm(Then::SetupApply {
                            server,
                            steps,
                            hub,
                            form,
                        }));
                        let mut step = confirm("Review easy setup", &text, "Apply", deletes);
                        if let Step::Confirm { cancel_label, .. } = &mut step {
                            *cancel_label = "Back".into();
                        }
                        Flow::Next(step)
                    }
                    Err(e) => Flow::Retry(e),
                }
            }
            Then::Password { server } => {
                let pw = spec::get_str(&value, "password");
                Flow::Next(self.connect(&server.to_string(), Some(pw)).await)
            }
            Then::ServerSave { base } => {
                let p = match server_form::form_to_profile(&value, *base) {
                    Ok(p) => p,
                    Err(e) => return Flow::Retry(e),
                };
                if !p.save_password {
                    let _ = self.store.delete(p.id);
                }
                self.save_proxy_password(&p, &spec::get_str(&value, "proxy_password"));
                self.profiles.upsert(p);
                match self.save() {
                    Ok(()) => Flow::Next(done("", true)),
                    Err(e) => Flow::Retry(e),
                }
            }
            Then::Certgen => {
                let req = match certgen::request(&value) {
                    Ok(r) => r,
                    Err(e) => return Flow::Retry(e),
                };
                let p12 = spec::get_u64(&value, "format") == 1;
                let password = spec::get_str(&value, "p12_password");
                if p12 && password.is_empty() {
                    return Flow::Retry("Enter a password for the PKCS#12 file.".into());
                }
                let name = certgen::file_stem(&req.common_name);
                let g = match certgen::generate(&req) {
                    Ok(g) => g,
                    Err(e) => return Flow::Retry(e),
                };
                let files = if p12 {
                    match g.pkcs12(&password, &name) {
                        Ok(b) => vec![(format!("{name}.p12"), b)],
                        Err(e) => return Flow::Retry(e),
                    }
                } else {
                    g.pem_files(&name)
                };
                Flow::Next(Step::SaveFiles {
                    files: files
                        .into_iter()
                        .map(|(name, data)| FileOut { name, data })
                        .collect(),
                })
            }
            Then::ExportServers => {
                let password = spec::get_str(&value, "password");
                if password != spec::get_str(&value, "repeat") {
                    return Flow::Retry("The two passwords are not the same.".into());
                }
                if password.is_empty() {
                    self.pending = Some(Pending::Confirm(Then::ExportServersPlain));
                    return Flow::Next(confirm(
                        "Save without a password?",
                        "The file will hold every server's password in plain text. Anyone \
                         who gets the file, or the cloud storage it is kept in, can read them.",
                        "Save unprotected",
                        true,
                    ));
                }
                Flow::Next(self.export_file(Some(&password)))
            }
            Then::ImportServers { data } => {
                let password = spec::get_str(&value, "password");
                match backup::decode(&data, Some(&password)) {
                    Ok(entries) => Flow::Next(self.import_entries(entries)),
                    Err(e @ backup::BackupError::WrongPassword) => Flow::Retry(e.to_string()),
                    Err(e) => Flow::Next(failed(e.to_string())),
                }
            }
            other => Flow::Next(self.run(other).await),
        }
    }

    // ----- settings and items -----

    /// Save on a settings page: check, ask if the page asks, then write.
    pub async fn save_settings(&mut self, page: u64, values: Vec<InputValue>) -> Step {
        let Some(st) = self.pages.get(&page) else {
            return failed("This page is closed.");
        };
        let Some(Page::Settings(p)) = &st.page else {
            return failed("This page has nothing to save.");
        };
        if p.set.is_none() || st.base.is_null() {
            return failed("This page has nothing to save.");
        }
        if values.len() != p.fields.len() {
            return failed("The form does not match; reload the page.");
        }
        let inputs: Vec<Input> = values.into_iter().map(to_input).collect();
        let mut pf = plain_form(p.title, "Save", p.fields.clone(), st.base.clone(), true);
        pf.picks = st.picks.clone();
        pf.inputs = Some(inputs.clone());
        let value = match spec::apply(&p.fields, &st.base, &inputs, true) {
            Ok(v) => spec::merge(v, &(p.params)(&st.ctx, &Value::Null)),
            Err(errors) => {
                return Step::Invalid {
                    form: form_view(&pf, &errors),
                };
            }
        };
        if let Some(msg) = p.validate.and_then(|f| f(&value)) {
            pf.error = Some(msg.into());
            return Step::Invalid {
                form: form_view(&pf, &[]),
            };
        }
        if let Some(q) = p.confirm {
            self.pending = Some(Pending::Confirm(Then::SettingsNow { page, value }));
            return confirm("Are you sure?", q, "Save", true);
        }
        self.save_settings_now(page, value).await
    }

    async fn save_settings_now(&mut self, page: u64, value: Value) -> Step {
        let Some(st) = self.pages.get(&page) else {
            return failed("This page is closed.");
        };
        let Some(Page::Settings(p)) = &st.page else {
            return Step::Idle;
        };
        let Some(set) = p.set else {
            return Step::Idle;
        };
        match self.send(st.server, set, value, None).await {
            Ok(()) => done("Saved", true),
            Err(e) => failed(e),
        }
    }

    /// Add, edit, duplicate, delete or move an item of an items page; or
    /// add or delete a rule on the server at once.
    pub async fn item(&mut self, page: u64, op: ItemOp, row: Option<u32>) -> Step {
        let Some(st) = self.pages.get_mut(&page) else {
            return failed("This page is closed.");
        };
        let Some(Page::Array(p)) = st.page.clone() else {
            return failed("This page has no items.");
        };
        let index = match row {
            Some(r) if (r as usize) < st.rows.len() => Some(r as usize),
            Some(_) => return failed("That item is gone; reload the page."),
            None => None,
        };
        let needs_row = !matches!(op, ItemOp::Add | ItemOp::AddNow);
        if needs_row && index.is_none() {
            return failed("Choose an item first.");
        }
        if matches!(op, ItemOp::Add | ItemOp::Delete | ItemOp::Duplicate) && !p.can_add_delete {
            return failed(format!("{} has a fixed set of items.", p.title));
        }
        if matches!(op, ItemOp::AddNow | ItemOp::DeleteNow) && st.dirty {
            return failed("Save or discard your changes on this page first.");
        }
        let (server, ctx) = (st.server, st.ctx.clone());
        match op {
            ItemOp::Add | ItemOp::Edit => {
                let base = match index {
                    Some(i) if op == ItemOp::Edit => st.rows[i].clone(),
                    _ => p.new_item.clone(),
                };
                let editing = op == ItemOp::Edit;
                let pf = plain_form(
                    p.item_form.title,
                    "OK",
                    p.item_form.fields.clone(),
                    base,
                    editing,
                );
                let then = Then::Item {
                    page,
                    index: if editing { index } else { None },
                };
                let Some(client) = self.client(server) else {
                    return failed("Not connected.");
                };
                self.show_form_with_picks(pf, then, &client, &ctx).await
            }
            ItemOp::Duplicate => {
                let i = index.unwrap_or_default();
                let copy = ops::duplicate(&st.rows[i]);
                st.rows.insert(i + 1, copy);
                st.dirty = true;
                done("", false)
            }
            ItemOp::Delete => {
                st.rows.remove(index.unwrap_or_default());
                st.dirty = true;
                done("", false)
            }
            ItemOp::Up | ItemOp::Down => {
                let delta = if op == ItemOp::Up { -1 } else { 1 };
                if spec::move_item(
                    &mut st.rows,
                    index.unwrap_or_default(),
                    delta,
                    p.priority_key,
                ) {
                    st.dirty = true;
                }
                done("", false)
            }
            ItemOp::AddNow => {
                let Some((method, key)) = p.add_now else {
                    return Step::Idle;
                };
                let pf = plain_form(
                    "Add rule now",
                    "Add",
                    p.item_form.fields.clone(),
                    p.new_item.clone(),
                    false,
                );
                let Some(client) = self.client(server) else {
                    return failed("Not connected.");
                };
                self.show_form_with_picks(pf, Then::AddNow { page, method, key }, &client, &ctx)
                    .await
            }
            ItemOp::DeleteNow => {
                let Some((method, id)) = p.delete_now else {
                    return Step::Idle;
                };
                let item = &st.rows[index.unwrap_or_default()];
                let params = json!({ "HubName_str": ctx.hub(), id: item.get(id).cloned().unwrap_or_default() });
                self.pending = Some(Pending::Confirm(Then::DeleteNow {
                    page,
                    method,
                    params,
                }));
                confirm(
                    "Delete rule now",
                    "Delete this rule on the server immediately?",
                    "Delete",
                    true,
                )
            }
        }
    }

    /// Writes the items back, as the desktop's Save.
    pub async fn save_items(&mut self, page: u64) -> Step {
        let Some(st) = self.pages.get(&page) else {
            return failed("This page is closed.");
        };
        let Some(Page::Array(p)) = &st.page else {
            return failed("This page has no items.");
        };
        if st.base.is_null() {
            return failed("The page is not loaded yet.");
        }
        let value = ops::with_array(&st.base, p.array, &st.rows);
        match self.send(st.server, p.set, value, None).await {
            Ok(()) => {
                if let Some(st) = self.pages.get_mut(&page) {
                    st.dirty = false;
                }
                done("Saved", true)
            }
            // Keep the edits so they can be fixed and saved again.
            Err(e) => failed(e),
        }
    }

    /// Drops unsaved item edits; the next load reads the server's.
    pub fn discard_items(&mut self, page: u64) {
        if let Some(st) = self.pages.get_mut(&page) {
            st.dirty = false;
        }
    }

    /// The notice's restart button.
    pub fn restart(&mut self, page: u64) -> Step {
        if !self.pages.contains_key(&page) {
            return Step::Idle;
        }
        self.pending = Some(Pending::Confirm(Then::Restart { page }));
        confirm(
            "Restart the VPN Server service",
            "After installing WinPcap, the VPN Server service must restart before local bridges \
             work. It takes a short time, but every VPN session is disconnected, and so is this \
             management session until the server is back.\n\nRestart the service now?",
            "Restart",
            true,
        )
    }

    // ----- dashboard, setup, tools -----

    pub async fn dashboard(&mut self, id: &str) -> Option<DashboardView> {
        let server = parse_id(id)?;
        let s = self.sessions.get(&server)?;
        let client = s.client.clone();
        let kind = s.kind;
        let hub_admin = s.hub_admin().is_some();
        let ctx = Ctx {
            hub: None,
            in_vm: s.caps.has("b_is_in_vm"),
            local: checks::is_local(&s.profile.host),
        };
        let commands = if hub_admin {
            vec![]
        } else {
            pages::server_commands()
        };
        // The commands run through a page of their own, kept per server.
        let page = match self
            .pages
            .iter()
            .find(|(_, p)| p.server == server && p.page.is_none())
        {
            Some((id, _)) => *id,
            None => self.add_page(PageState {
                server,
                ctx,
                title: "Dashboard".into(),
                page: None,
                actions: commands.clone(),
                rows: vec![],
                rows_version: 0,
                base: Value::Null,
                dirty: false,
                notice: None,
                error: None,
                picks: HashMap::new(),
            }),
        };
        let mut error = None;
        let info = match ops::call(&client, "GetServerInfo", &json!({})).await {
            Ok(v) => pairs(dashboard::info_rows(&v, kind.label())),
            Err(e) => {
                error = Some(e);
                vec![]
            }
        };
        let status = match ops::call(&client, "GetServerStatus", &json!({})).await {
            Ok(v) => pairs(dashboard::status_rows(&v)),
            Err(e) => {
                error = Some(e);
                vec![]
            }
        };
        let message = match ops::call(&client, "GetAdminMsg", &json!({})).await {
            Ok(m) => String::from_utf8_lossy(&spec::get_bin(&m, "Msg_bin"))
                .trim()
                .to_string(),
            Err(_) => String::new(),
        };
        Some(DashboardView {
            page,
            kind: kind.label().into(),
            info,
            status,
            message,
            commands: action_views(&commands),
            // As in the official manager: only for a server administrator,
            // and not on a cluster, whose hubs are managed differently.
            easy_setup: !hub_admin && matches!(kind, ServerKind::Standalone | ServerKind::Bridge),
            error,
        })
    }

    pub async fn start_setup(&mut self, id: &str) -> Step {
        let Some(server) = parse_id(id) else {
            return Step::Idle;
        };
        let Some(s) = self.sessions.get(&server) else {
            return failed("Not connected.");
        };
        let bridge = s.kind == ServerKind::Bridge;
        let client = s.client.clone();
        let pf = plain_form(
            "Easy setup",
            "Review…",
            setup::fields(bridge),
            setup::defaults(bridge),
            false,
        );
        self.show_form_with_picks(pf, Then::Setup { server, bridge }, &client, &Ctx::default())
            .await
    }

    /// The certificate tool, without the smart card output.
    pub fn certgen(&mut self) -> Step {
        let fields = certgen::fields()
            .into_iter()
            .filter(|f| f.key != "card_name")
            .map(|f| match f.key {
                "format" => Field::choice("format", f.label, CERT_FORMATS),
                _ => f,
            })
            .collect();
        let pf = plain_form(
            "Create new certificate",
            "Create",
            fields,
            certgen::defaults(),
            false,
        );
        self.show_form(pf, Then::Certgen)
    }

    // ----- server list file -----

    /// Asks for a file password, then saves the servers and passwords.
    pub fn export_servers(&mut self) -> Step {
        if self.profiles.servers.is_empty() {
            return failed("There are no servers to export.");
        }
        let fields = vec![
            Field::password("password", "File password").help(
                "Protects the file, which holds every server's password. There is no way \
                 to read the file if you forget it. Leave empty to save it unprotected.",
            ),
            Field::password("repeat", "Repeat the file password"),
        ];
        let pf = plain_form("Export servers", "Export", fields, json!({}), false);
        self.show_form(pf, Then::ExportServers)
    }

    fn export_file(&self, password: Option<&str>) -> Step {
        let entries = backup::entries(&self.profiles.servers, self.store.as_ref());
        match backup::encode(&entries, password) {
            Ok(data) => Step::SaveFiles {
                files: vec![FileOut {
                    name: backup::file_name_now(),
                    data,
                }],
            },
            Err(e) => failed(format!("Could not write the file: {e}")),
        }
    }

    /// Reads a server list file: asks for its password if it has one.
    pub fn import_servers(&mut self, data: Vec<u8>) -> Step {
        if backup::is_encrypted(&data) {
            let fields = vec![Field::password("password", "File password").required()];
            let pf = plain_form("Import servers", "Import", fields, json!({}), false);
            return self.show_form(pf, Then::ImportServers { data });
        }
        match backup::decode(&data, None) {
            Ok(entries) => self.import_entries(entries),
            Err(e) => failed(e.to_string()),
        }
    }

    fn import_entries(&mut self, entries: Vec<backup::Entry>) -> Step {
        let r = backup::import(&mut self.profiles, entries, self.store.as_ref());
        match self.save() {
            Ok(()) => done(r.message(), true),
            Err(e) => failed(e),
        }
    }

    pub fn about(&self) -> AboutView {
        AboutView {
            rows: vec![
                Pair {
                    label: "Version".into(),
                    value: env!("CARGO_PKG_VERSION").into(),
                },
                Pair {
                    label: "What it does".into(),
                    value: "Manages SoftEther VPN Server and VPN Bridge over their JSON-RPC API."
                        .into(),
                },
                Pair {
                    label: "Counterpart of".into(),
                    value: "the official SoftEther VPN Server Manager (vpnsmgr) for Windows".into(),
                },
                Pair {
                    label: "Independent project".into(),
                    value: "Its own implementation of vpnsmgr, written from scratch. Not related \
                            to, made or endorsed by the University of Tsukuba (Japan) or the \
                            SoftEther VPN Project."
                        .into(),
                },
                Pair {
                    label: "Icons and pictures".into(),
                    value: "from SoftEther VPN, © SoftEther VPN Project at University of \
                            Tsukuba, Apache License 2.0"
                        .into(),
                },
            ],
            check_updates: self.profiles.check_updates,
        }
    }

    pub fn set_check_updates(&mut self, on: bool) {
        if self.profiles.check_updates != on {
            self.profiles.check_updates = on;
            let _ = self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use softether_api::test_util::{MockServer, mock_rpc};
    use std::sync::Mutex;
    use vpnsmgr_core::secrets::MemoryStore;

    type Calls = Arc<Mutex<Vec<(String, Value)>>>;

    fn table(extra: Vec<(&'static str, Value)>) -> HashMap<&'static str, Value> {
        let mut t: HashMap<&'static str, Value> = [
            (
                "GetServerInfo",
                json!({"ServerProductName_str": "SoftEther VPN Server (64 bit)", "ServerType_u32": 0}),
            ),
            ("GetCaps", json!({"CapsList": []})),
        ]
        .into();
        t.extend(extra);
        t
    }

    fn texts(form: &FormView) -> Vec<InputValue> {
        form.fields.iter().map(|f| f.value.clone()).collect()
    }

    fn set_text(values: &mut [InputValue], form: &FormView, key: &str, text: &str) {
        let i = form.fields.iter().position(|f| f.key == key).unwrap();
        values[i] = InputValue::Text { text: text.into() };
    }

    /// A model with one saved server pointing at `server`, trusted or not.
    fn model(server: &MockServer, trusted: bool, dir: &tempfile::TempDir) -> (Model, String) {
        let path = dir.path().join("servers.toml");
        let mut profiles = Profiles::default();
        let mut p = ServerProfile::new("127.0.0.1");
        p.name = "Test".into();
        p.port = server.port;
        if trusted {
            p.pinned_fingerprint = Some(server.fingerprint.clone());
        }
        let id = p.id.to_string();
        profiles.upsert(p);
        profiles.save(&path).unwrap();
        let m = Model::new(
            path,
            Arc::new(MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        (m, id)
    }

    async fn connected(
        extra: Vec<(&'static str, Value)>,
    ) -> (Model, String, Calls, tempfile::TempDir) {
        let (s, calls) = mock_rpc(table(extra)).await;
        let dir = tempfile::tempdir().unwrap();
        let (mut m, id) = model(&s, true, &dir);
        let step = m.connect(&id, Some("pw".into())).await;
        assert!(matches!(step, Step::Open { .. }), "{step:?}");
        (m, id, calls, dir)
    }

    fn methods(calls: &Calls) -> Vec<String> {
        calls.lock().unwrap().iter().map(|c| c.0.clone()).collect()
    }

    fn page_index(m: &Model, id: &str, scope: ScopeKind, title: &str) -> u32 {
        m.scope(id, scope)
            .unwrap()
            .pages
            .iter()
            .find(|p| p.title == title)
            .unwrap_or_else(|| panic!("no page {title}"))
            .index
    }

    #[tokio::test]
    async fn a_new_server_is_saved_and_a_bad_one_keeps_what_was_typed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("servers.toml");
        let mut m = Model::new(
            path.clone(),
            Arc::new(MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let Step::Form { form } = m.edit_server(None) else {
            panic!()
        };
        assert_eq!(form.title, "New server");
        let mut v = texts(&form);
        set_text(&mut v, &form, "host", "vpn.example.com");
        // No name: refused, and the host stays.
        let Step::Invalid { form: bad } = m.submit(v.clone()).await else {
            panic!()
        };
        let name = bad.fields.iter().find(|f| f.key == "name").unwrap();
        assert_eq!(name.error.as_deref(), Some("Required"));
        let host = bad.fields.iter().find(|f| f.key == "host").unwrap();
        assert_eq!(
            host.value,
            InputValue::Text {
                text: "vpn.example.com".into()
            }
        );
        set_text(&mut v, &form, "name", "Office");
        let step = m.submit(v).await;
        assert!(matches!(step, Step::Done { reload: true, .. }), "{step:?}");
        let s = m.servers();
        assert_eq!(
            (s[0].name.as_str(), s[0].host.as_str()),
            ("Office", "vpn.example.com")
        );
        assert_eq!(Profiles::load(&path).unwrap().servers.len(), 1);
        // Deleting asks first.
        assert!(matches!(
            m.delete_server(&s[0].id),
            Step::Confirm {
                dangerous: true,
                ..
            }
        ));
        m.answer(true).await;
        assert!(m.servers().is_empty());
    }

    #[tokio::test]
    async fn a_new_certificate_is_trusted_after_asking() {
        let (s, _) = mock_rpc(table(vec![])).await;
        let dir = tempfile::tempdir().unwrap();
        let (mut m, id) = model(&s, false, &dir);
        let Step::Confirm { title, text, .. } = m.connect(&id, Some("pw".into())).await else {
            panic!()
        };
        assert_eq!(title, "Trust this server?");
        assert!(text.contains(&s.fingerprint));
        let Step::Open { scope } = m.answer(true).await else {
            panic!()
        };
        assert_eq!(scope.scope, ScopeKind::Server);
        assert!(scope.dashboard);
        assert!(scope.pages.iter().any(|p| p.title == "Hubs"));
        assert!(m.servers()[0].connected);
        let path = dir.path().join("servers.toml");
        let saved = Profiles::load(&path).unwrap();
        assert_eq!(
            saved.servers[0].pinned_fingerprint.as_deref(),
            Some(s.fingerprint.as_str())
        );
    }

    #[tokio::test]
    async fn no_saved_password_asks_for_one() {
        let (s, _) = mock_rpc(table(vec![])).await;
        let dir = tempfile::tempdir().unwrap();
        let (mut m, id) = model(&s, true, &dir);
        let Step::Form { form } = m.connect(&id, None).await else {
            panic!()
        };
        assert_eq!(form.title, "Connect to Test");
        assert_eq!(form.fields[0].kind, FieldKind::Password);
        let mut v = texts(&form);
        v[0] = InputValue::Text { text: "pw".into() };
        assert!(matches!(m.submit(v).await, Step::Open { .. }));
    }

    #[tokio::test]
    async fn deleting_a_user_asks_then_calls_and_reloads() {
        let users = json!({"UserList": [{"Name_str": "alice"}, {"Name_str": "bob"}]});
        let (mut m, id, calls, _d) =
            connected(vec![("EnumUser", users), ("DeleteUser", json!({}))]).await;
        let hub = ScopeKind::Hub { name: "H".into() };
        let ix = page_index(&m, &id, hub.clone(), "Users");
        let page = m.open_page(&id, hub, ix);
        let view = m.load_page(page).await.unwrap();
        assert_eq!(view.table.rows[1][0], "bob");
        let del = view
            .actions
            .iter()
            .find(|a| a.label == "Delete")
            .unwrap()
            .index;
        let Step::Confirm { dangerous, .. } =
            m.start_action(page, del, Some(1), view.rows_version).await
        else {
            panic!()
        };
        assert!(dangerous);
        assert!(matches!(
            m.answer(true).await,
            Step::Done { reload: true, .. }
        ));
        let (method, params) = calls.lock().unwrap().last().cloned().unwrap();
        assert_eq!(method, "DeleteUser");
        assert_eq!(params["Name_str"], "bob");
        assert_eq!(params["HubName_str"], "H");
    }

    #[tokio::test]
    async fn a_row_chosen_from_an_older_list_is_refused() {
        let users = json!({"UserList": [{"Name_str": "alice"}, {"Name_str": "bob"}]});
        let (mut m, id, calls, _d) =
            connected(vec![("EnumUser", users), ("DeleteUser", json!({}))]).await;
        let hub = ScopeKind::Hub { name: "H".into() };
        let ix = page_index(&m, &id, hub.clone(), "Users");
        let page = m.open_page(&id, hub, ix);
        let first = m.load_page(page).await.unwrap();
        // The same rows again: the version stays.
        let again = m.load_page(page).await.unwrap();
        assert_eq!(first.rows_version, again.rows_version);
        let del = first
            .actions
            .iter()
            .find(|a| a.label == "Delete")
            .unwrap()
            .index;
        let step = m
            .start_action(page, del, Some(1), first.rows_version.wrapping_sub(1))
            .await;
        let Step::Failed { message } = step else {
            panic!("{step:?}")
        };
        assert!(message.contains("list changed"), "{message}");
        assert!(!methods(&calls).contains(&"DeleteUser".to_string()));
    }

    #[tokio::test]
    async fn back_on_the_easy_setup_review_keeps_what_was_typed() {
        let hubs = json!({"HubList": [{"HubName_str": "DEFAULT"}]});
        let (mut m, id, calls, _d) = connected(vec![("EnumHub", hubs)]).await;
        let Step::Form { form } = m.start_setup(&id).await else {
            panic!()
        };
        let mut values = texts(&form);
        set_text(&mut values, &form, "hub", "OFFICE");
        let step = m.submit(values).await;
        let Step::Confirm { cancel_label, .. } = step else {
            panic!("{step:?}")
        };
        assert_eq!(cancel_label, "Back");
        let Step::Form { form } = m.answer(false).await else {
            panic!("back to the form")
        };
        let hub = form.fields.iter().find(|f| f.key == "hub").unwrap();
        assert_eq!(
            hub.value,
            InputValue::Text {
                text: "OFFICE".into()
            }
        );
        assert!(!methods(&calls).contains(&"CreateHub".to_string()));
        // And the form can still be sent.
        assert!(matches!(m.submit(texts(&form)).await, Step::Confirm { .. }));
    }

    #[tokio::test]
    async fn a_settings_page_offers_the_servers_hubs() {
        let caps = json!({"CapsList": [{"CapsName_str": "b_support_ipsec", "CapsValue_u32": 1}]});
        let hubs = json!({"HubList": [{"HubName_str": "VPN"}, {"HubName_str": "DEFAULT"}]});
        let ipsec = json!({"L2TP_Raw_bool": false, "L2TP_IPsec_bool": true, "EtherIP_IPsec_bool": false,
            "IPsec_Secret_str": "vpn", "L2TP_DefaultHub_str": "DEFAULT"});
        let (mut m, id, _, _d) = connected(vec![
            ("GetCaps", caps),
            ("EnumHub", hubs),
            ("GetIPsecServices", ipsec),
        ])
        .await;
        let ix = page_index(&m, &id, ScopeKind::Server, "IPsec / L2TP");
        let page = m.open_page(&id, ScopeKind::Server, ix);
        let view = m.load_page(page).await.unwrap();
        let form = view.form.expect("a settings form");
        let hub = form
            .fields
            .iter()
            .find(|f| f.key == "L2TP_DefaultHub_str")
            .unwrap();
        let names: Vec<_> = hub.picks.iter().map(|p| p.value.as_str()).collect();
        assert_eq!(names, ["DEFAULT", "VPN"]);
    }

    #[tokio::test]
    async fn a_refused_create_keeps_the_form_open_with_the_error() {
        // CreateUser is not in the table: the mock answers with an error.
        let (mut m, id, _, _d) = connected(vec![("EnumUser", json!({"UserList": []}))]).await;
        let hub = ScopeKind::Hub { name: "H".into() };
        let ix = page_index(&m, &id, hub.clone(), "Users");
        let page = m.open_page(&id, hub, ix);
        let view = m.load_page(page).await.unwrap();
        let create = view
            .actions
            .iter()
            .find(|a| a.label == "Create")
            .unwrap()
            .index;
        let Step::Form { form } = m.start_action(page, create, None, view.rows_version).await
        else {
            panic!()
        };
        let mut v = texts(&form);
        set_text(&mut v, &form, "Name_str", "carol");
        let Step::Invalid { form: again } = m.submit(v).await else {
            panic!()
        };
        assert!(again.error.is_some());
        let name = again.fields.iter().find(|f| f.key == "Name_str").unwrap();
        assert_eq!(
            name.value,
            InputValue::Text {
                text: "carol".into()
            }
        );
        // Still open: cancel closes it.
        m.cancel();
        assert!(matches!(m.submit(vec![]).await, Step::Failed { .. }));
    }

    #[tokio::test]
    async fn settings_are_checked_then_saved() {
        let keep = json!({"UseKeepConnect_bool": true, "KeepConnectHost_str": "keepalive.softether.org",
            "KeepConnectPort_u32": 80, "KeepConnectProtocol_u32": 1, "KeepConnectInterval_u32": 50});
        let (mut m, id, calls, _d) =
            connected(vec![("GetKeep", keep), ("SetKeep", json!({}))]).await;
        let ix = page_index(&m, &id, ScopeKind::Server, "Keep-alive");
        let page = m.open_page(&id, ScopeKind::Server, ix);
        let view = m.load_page(page).await.unwrap();
        assert_eq!(view.kind, PageKind::Settings);
        let form = view.form.unwrap();
        let mut v = texts(&form);
        set_text(&mut v, &form, "KeepConnectInterval_u32", "3");
        let Step::Invalid { form: bad } = m.save_settings(page, v.clone()).await else {
            panic!()
        };
        let f = bad
            .fields
            .iter()
            .find(|f| f.key == "KeepConnectInterval_u32")
            .unwrap();
        assert_eq!(f.error.as_deref(), Some("Enter a number from 5 to 600"));
        set_text(&mut v, &form, "KeepConnectInterval_u32", "60");
        assert!(matches!(
            m.save_settings(page, v).await,
            Step::Done { reload: true, .. }
        ));
        let (method, params) = calls.lock().unwrap().last().cloned().unwrap();
        assert_eq!(method, "SetKeep");
        assert_eq!(params["KeepConnectInterval_u32"], 60);
        assert_eq!(params["KeepConnectHost_str"], "keepalive.softether.org");
    }

    #[tokio::test]
    async fn items_are_edited_locally_then_saved_whole() {
        let rules = json!({"HubName_str": "H", "AccessList": [
            {"Id_u32": 1, "Priority_u32": 1, "Note_utf": "first", "Active_bool": true},
            {"Id_u32": 2, "Priority_u32": 2, "Note_utf": "second", "Active_bool": true}]});
        let (mut m, id, calls, _d) =
            connected(vec![("EnumAccess", rules), ("SetAccessList", json!({}))]).await;
        let hub = ScopeKind::Hub { name: "H".into() };
        let ix = page_index(&m, &id, hub.clone(), "Access list");
        let page = m.open_page(&id, hub, ix);
        let view = m.load_page(page).await.unwrap();
        assert_eq!(view.kind, PageKind::Items);
        m.item(page, ItemOp::Down, Some(0)).await;
        let view = m.page_view(page).unwrap();
        assert!(view.items.unwrap().dirty);
        assert_eq!(view.table.rows[0][3], "second");
        // Rules applied at once are refused while edits are unsaved.
        assert!(matches!(
            m.item(page, ItemOp::AddNow, None).await,
            Step::Failed { .. }
        ));
        // A reload keeps the edits.
        let view = m.load_page(page).await.unwrap();
        assert_eq!(view.table.rows[0][3], "second");
        assert!(matches!(
            m.save_items(page).await,
            Step::Done { reload: true, .. }
        ));
        let (method, params) = calls.lock().unwrap().last().cloned().unwrap();
        assert_eq!(method, "SetAccessList");
        assert_eq!(params["AccessList"][0]["Note_utf"], "second");
        assert_eq!(params["AccessList"][0]["Priority_u32"], 1);
        assert_eq!(params["HubName_str"], "H");
        assert!(!m.page_view(page).unwrap().items.unwrap().dirty);
    }

    #[tokio::test]
    async fn opening_a_hub_from_the_hub_list() {
        let hubs = json!({"HubList": [{"HubName_str": "DEFAULT"}]});
        let (mut m, id, _, _d) = connected(vec![("EnumHub", hubs)]).await;
        let ix = page_index(&m, &id, ScopeKind::Server, "Hubs");
        let page = m.open_page(&id, ScopeKind::Server, ix);
        let view = m.load_page(page).await.unwrap();
        let open = view.default_action.unwrap();
        let Step::Open { scope } = m.start_action(page, open, Some(0), view.rows_version).await
        else {
            panic!()
        };
        assert_eq!(
            scope.scope,
            ScopeKind::Hub {
                name: "DEFAULT".into()
            }
        );
        assert!(scope.pages.iter().any(|p| p.title == "Users"));
    }

    #[tokio::test]
    async fn the_dashboard_and_its_commands() {
        let status = json!({"NumSessionsTotal_u32": 3});
        let (mut m, id, calls, _d) = connected(vec![
            ("GetServerStatus", status),
            ("GetAdminMsg", json!({"Msg_bin": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b"hello")})),
        ])
        .await;
        let d = m.dashboard(&id).await.unwrap();
        assert_eq!(d.message, "hello");
        assert!(d.easy_setup);
        assert!(
            d.status
                .iter()
                .any(|p| p.label == "Sessions" && p.value.starts_with('3'))
        );
        assert!(!d.commands.is_empty());
        // The same page serves the commands each time.
        assert_eq!(m.dashboard(&id).await.unwrap().page, d.page);
        assert!(methods(&calls).contains(&"GetAdminMsg".to_string()));
    }

    #[tokio::test]
    async fn certificates_are_made_as_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = Model::new(
            dir.path().join("s.toml"),
            Arc::new(MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let Step::Form { form } = m.certgen() else {
            panic!()
        };
        assert!(!form.fields.iter().any(|f| f.key == "card_name"));
        let format = form.fields.iter().find(|f| f.key == "format").unwrap();
        let FieldKind::Choice { options } = &format.kind else {
            panic!()
        };
        assert_eq!(options.len(), 2);
        let mut v = texts(&form);
        set_text(&mut v, &form, "cn", "vpn.example.com");
        let Step::SaveFiles { files } = m.submit(v).await else {
            panic!()
        };
        let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["vpn.example.com.cer", "vpn.example.com.key"]);
        assert!(String::from_utf8_lossy(&files[0].data).contains("BEGIN CERTIFICATE"));
    }

    #[tokio::test]
    async fn servers_go_to_a_protected_file_and_come_back_on_another_device() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(MemoryStore::default());
        let mut p = ServerProfile::new("vpn.example.com");
        p.name = "Office".into();
        store.set(p.id, "admin-pw").unwrap();
        let mut profiles = Profiles::default();
        profiles.upsert(p.clone());
        profiles.save(&dir.path().join("a.toml")).unwrap();
        let mut a = Model::new(
            dir.path().join("a.toml"),
            store,
            tokio::runtime::Handle::current(),
        );

        // Two different passwords: the form stays open.
        let Step::Form { form } = a.export_servers() else {
            panic!()
        };
        let mut v = texts(&form);
        set_text(&mut v, &form, "password", "one");
        set_text(&mut v, &form, "repeat", "two");
        let Step::Invalid { form } = a.submit(v).await else {
            panic!()
        };
        assert_eq!(
            form.error.as_deref(),
            Some("The two passwords are not the same.")
        );
        let mut v = texts(&form);
        set_text(&mut v, &form, "password", "file-pw");
        set_text(&mut v, &form, "repeat", "file-pw");
        let Step::SaveFiles { files } = a.submit(v).await else {
            panic!()
        };
        assert!(files[0].name.ends_with(".vpnsmgr"));
        let data = files[0].data.clone();
        assert!(!String::from_utf8_lossy(&data).contains("admin-pw"));

        // The other device: wrong password keeps the form, the right one imports.
        let store_b = Arc::new(MemoryStore::default());
        let mut b = Model::new(
            dir.path().join("b.toml"),
            store_b.clone(),
            tokio::runtime::Handle::current(),
        );
        let Step::Form { form } = b.import_servers(data) else {
            panic!()
        };
        let mut v = texts(&form);
        set_text(&mut v, &form, "password", "nope");
        let Step::Invalid { form } = b.submit(v).await else {
            panic!()
        };
        assert_eq!(
            form.error.as_deref(),
            Some("Wrong password, or the file was changed.")
        );
        let mut v = texts(&form);
        set_text(&mut v, &form, "password", "file-pw");
        let Step::Done { message, .. } = b.submit(v).await else {
            panic!()
        };
        assert_eq!(message, "1 server added.");
        assert_eq!(b.servers()[0].name, "Office");
        assert_eq!(store_b.get(p.id).unwrap().as_deref(), Some("admin-pw"));
        assert_eq!(
            Profiles::load(&dir.path().join("b.toml"))
                .unwrap()
                .servers
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn an_unprotected_export_asks_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut profiles = Profiles::default();
        profiles.upsert(ServerProfile::new("h"));
        profiles.save(&dir.path().join("a.toml")).unwrap();
        let mut a = Model::new(
            dir.path().join("a.toml"),
            Arc::new(MemoryStore::default()),
            tokio::runtime::Handle::current(),
        );
        let Step::Form { form } = a.export_servers() else {
            panic!()
        };
        let Step::Confirm { dangerous, .. } = a.submit(texts(&form)).await else {
            panic!()
        };
        assert!(dangerous);
        let Step::SaveFiles { files } = a.answer(true).await else {
            panic!()
        };
        assert!(
            String::from_utf8_lossy(&files[0].data).starts_with("format = \"vpnsmgr-servers\"")
        );
        assert!(matches!(
            a.import_servers(b"junk".to_vec()),
            Step::Failed { .. }
        ));
    }
}
