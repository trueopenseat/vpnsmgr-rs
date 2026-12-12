//! The window: saved servers on the left, the connected server on the right.

use super::form::FormView;
use super::server::ServerView;
use super::{
    ButtonKind, Modal, ModalButton, ModalHost, ToastKind, alert, confirm, render_overlay, toast,
    tool_button,
};
use crate::config::{Profiles, ProxyType, ServerProfile};
use crate::connect_flow::{self, Outcome};
use crate::secrets::SecretStore;
use crate::session;
use crate::spec::{Field, get_bool, get_str, get_u64};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use uuid::Uuid;

pub struct AppView {
    profiles: Profiles,
    path: PathBuf,
    store: Arc<dyn SecretStore>,
    rt: tokio::runtime::Handle,
    host: Entity<ModalHost>,
    selected: Option<Uuid>,
    servers: HashMap<Uuid, Entity<ServerView>>,
    connecting: HashSet<Uuid>,
    /// Proxy passwords the keychain could not keep, for this run only.
    proxy_passwords: HashMap<Uuid, String>,
    /// Newer server builds found for connected servers, not yet dismissed.
    updates: HashMap<Uuid, (crate::updates::Target, softether_api::update::Update)>,
    sidebar_open: bool,
    _host_sub: Subscription,
}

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

impl AppView {
    pub fn new(
        profiles: Profiles,
        path: PathBuf,
        store: Arc<dyn SecretStore>,
        rt: tokio::runtime::Handle,
        cx: &mut Context<Self>,
    ) -> Self {
        let host = cx.new(|_| ModalHost::default());
        let sub = cx.observe(&host, |_, _, cx| cx.notify());
        let selected = profiles.servers.first().map(|p| p.id);
        super::art::set(profiles.show_pictures);
        AppView {
            profiles,
            path,
            store,
            rt,
            host,
            selected,
            servers: HashMap::new(),
            connecting: HashSet::new(),
            proxy_passwords: HashMap::new(),
            updates: HashMap::new(),
            sidebar_open: true,
            _host_sub: sub,
        }
    }

    fn save_profiles(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.profiles.save(&self.path) {
            toast(
                &self.host,
                format!("Couldn't save the server list: {e}"),
                ToastKind::Error,
                cx,
            );
        }
    }

    /// Remembers the PKCS#11 module the user picked, for next time.
    fn remember_module(&self, cx: &mut Context<Self>) -> super::smartcard::RememberFn {
        let me = cx.entity().downgrade();
        Rc::new(move |module, cx| {
            let _ = me.update(cx, |app, cx| {
                if app.profiles.smartcard_module != module {
                    app.profiles.smartcard_module = module;
                    app.save_profiles(cx);
                }
            });
        })
    }

    /// Smart Card Manager: pick a card, then list, write and delete objects.
    fn smart_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.host.clone();
        let then: super::smartcard::ChosenFn = Rc::new(move |card, window, cx| {
            super::smartcard::open_manager(&host, card, window, cx)
        });
        let remember = self.remember_module(cx);
        let module = self.profiles.smartcard_module.clone();
        super::smartcard::choose_card(&self.host, &module, remember, then, window, cx);
    }

    fn open_certgen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let module = self.profiles.smartcard_module.clone();
        let remember = self.remember_module(cx);
        super::certgen::open(&self.host, module, remember, window, cx)
    }

    fn edit_server(&mut self, id: Option<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let base = id
            .and_then(|i| self.profiles.get(i).cloned())
            .unwrap_or_else(|| {
                let mut p = ServerProfile::new("");
                p.name.clear();
                p
            });
        let editing = id.is_some();
        let proxy_password = self
            .store
            .get(base.proxy_secret_id())
            .ok()
            .flatten()
            .unwrap_or_default();
        let initial = profile_to_form(&base, &proxy_password);
        let form = cx.new(|cx| FormView::new(server_fields(), initial, false, window, cx));
        let (h1, f2) = (self.host.clone(), form.clone());
        let weak = cx.weak_entity();
        self.host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: if editing { "Edit server" } else { "New server" }.into(),
                    content: form.into(),
                    buttons: vec![
                        ModalButton {
                            label: "Cancel".into(),
                            kind: ButtonKind::Plain,
                            on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                        },
                        ModalButton {
                            label: "Save".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |_, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                let base = base.clone();
                                let _ =
                                    weak.update(cx, |app, cx| match form_to_profile(&v, base) {
                                        Ok(p) => {
                                            app.host.update(cx, |m, cx| m.close(cx));
                                            app.selected = Some(p.id);
                                            if !p.save_password {
                                                let _ = app.store.delete(p.id);
                                            }
                                            app.save_proxy_password(
                                                &p,
                                                &get_str(&v, "proxy_password"),
                                                cx,
                                            );
                                            app.profiles.upsert(p);
                                            app.save_profiles(cx);
                                            cx.notify();
                                        }
                                        Err(e) => {
                                            app.host.update(cx, |m, cx| m.set_error(Some(e), cx))
                                        }
                                    });
                            }),
                        },
                    ],
                    width: px(560.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    fn delete_server(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(p) = self.profiles.get(id) else {
            return;
        };
        let weak = cx.weak_entity();
        confirm(
            &self.host,
            "Delete server",
            &format!(
                "Remove \"{}\" from the list? Its saved password is deleted too.",
                p.name
            ),
            "Delete",
            true,
            Rc::new(move |_, cx| {
                let _ = weak.update(cx, |app, cx| {
                    if let Some(p) = app.profiles.get(id).cloned() {
                        connect_flow::forget_secrets(&p, app.store.as_ref());
                    }
                    app.profiles.remove(id);
                    app.servers.remove(&id);
                    app.updates.remove(&id);
                    app.proxy_passwords.remove(&id);
                    app.selected = app.profiles.servers.first().map(|p| p.id);
                    app.save_profiles(cx);
                    cx.notify();
                });
            }),
            cx,
        );
    }

    /// Shows a message in the window.
    pub fn alert(&self, title: &str, text: &str, cx: &mut App) {
        alert(&self.host, title, text, cx);
    }

    fn disconnect(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.servers.remove(&id);
        self.updates.remove(&id);
        cx.notify();
    }

    /// Asks SoftEther's update service about `t`; quiet when it cannot.
    fn check_update(&mut self, id: Uuid, t: crate::updates::Target, cx: &mut Context<Self>) {
        if !self.profiles.check_updates {
            return;
        }
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            use softether_api::update;
            // Debug builds can point the check at a test service.
            let (url, pin) = match (
                cfg!(debug_assertions),
                std::env::var("VPNSMGR_UPDATE_URL"),
                std::env::var("VPNSMGR_UPDATE_SHA1"),
            ) {
                (true, Ok(u), Ok(p)) => (u, vec![p]),
                _ => (
                    update::URL_GLOBAL.to_string(),
                    update::CERT_SHA1.iter().map(|s| s.to_string()).collect(),
                ),
            };
            let pins: Vec<&str> = pin.iter().map(String::as_str).collect();
            let found = update::check(&url, &pins, &t.family, &t.software, t.build, &rt).await;
            let Ok(Some(u)) = found else { return };
            let _ = this.update(cx, |app, cx| {
                if app.servers.contains_key(&id)
                    && crate::updates::should_tell(&app.profiles, &t, &u)
                {
                    app.updates.insert(id, (t, u));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn dismiss_update(&mut self, id: Uuid, forever: bool, cx: &mut Context<Self>) {
        if let Some((t, u)) = self.updates.remove(&id)
            && forever
        {
            self.profiles.ignored_updates.insert(t.key(), u.build);
            self.save_profiles(cx);
        }
        cx.notify();
    }

    fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = vec![
            Field::read_only("version", "Version"),
            Field::read_only("about", "What it does"),
            Field::read_only("source", "Counterpart of"),
            Field::read_only("independent", "Independent project"),
            Field::read_only("artwork", "Icons and pictures"),
            Field::bool("check_updates", "Check connected servers for newer builds"),
            Field::bool(
                "show_pictures",
                "Show icons and pictures like the official manager",
            ),
        ];
        let base = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "about": "Manages SoftEther VPN Server and VPN Bridge over their JSON-RPC API.",
            "source": "the official SoftEther VPN Server Manager (vpnsmgr) for Windows",
            "independent": "Its own implementation of vpnsmgr, written from scratch. Not related to, made or endorsed by the University of Tsukuba (Japan) or the SoftEther VPN Project.",
            "artwork": "from SoftEther VPN, © SoftEther VPN Project at University of Tsukuba, Apache License 2.0",
            "check_updates": self.profiles.check_updates,
            "show_pictures": self.profiles.show_pictures,
        });
        let form = cx.new(|cx| FormView::new(fields, base, false, window, cx));
        let (h1, f2) = (self.host.clone(), form.clone());
        let weak = cx.weak_entity();
        self.host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: "About SoftEther VPN Server Manager".into(),
                    content: super::art::with_picture(crate::art::Art::AboutBox, form.into(), cx),
                    buttons: vec![ModalButton {
                        label: "Close".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |_, cx| {
                            let v = f2.update(cx, |f, cx| f.submit(cx));
                            let on = v.as_ref().map(|v| get_bool(v, "check_updates"));
                            let pictures = v.as_ref().map(|v| get_bool(v, "show_pictures"));
                            let _ = weak.update(cx, |app, cx| {
                                if let Some(p) = pictures {
                                    app.set_pictures(p, cx);
                                }
                                if let Some(on) = on
                                    && on != app.profiles.check_updates
                                {
                                    app.profiles.check_updates = on;
                                    if !on {
                                        app.updates.clear();
                                    }
                                    app.save_profiles(cx);
                                }
                            });
                            h1.update(cx, |m, cx| m.close(cx));
                        }),
                    }],
                    width: px(560.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    /// Turns the official icons and pictures on or off everywhere.
    fn set_pictures(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.profiles.show_pictures {
            return;
        }
        self.profiles.show_pictures = on;
        super::art::set(on);
        self.save_profiles(cx);
        cx.refresh_windows();
    }

    fn pictures_checkbox(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Checkbox::new("show-pictures")
            .checked(self.profiles.show_pictures)
            .label("Show icons and pictures like the official manager")
            .on_click(cx.listener(|app, v: &bool, _, cx| app.set_pictures(*v, cx)))
    }

    /// Keeps the proxy password in the keychain, or removes it when unused.
    fn save_proxy_password(&mut self, p: &ServerProfile, pw: &str, cx: &mut Context<Self>) {
        let id = p.proxy_secret_id();
        let used = p.proxy_type != ProxyType::Direct && !p.proxy_user.is_empty() && !pw.is_empty();
        if !used {
            let _ = self.store.delete(id);
        } else if let Err(e) = self.store.set(id, pw) {
            self.proxy_passwords.insert(p.id, pw.to_string());
            toast(
                &self.host,
                format!("Could not save the proxy password in the keychain: {e}"),
                ToastKind::Error,
                cx,
            );
            return;
        }
        self.proxy_passwords.remove(&p.id);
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

    /// Connects with `password`, the saved one, or after asking.
    fn connect(
        &mut self,
        id: Uuid,
        password: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.profiles.get(id).cloned() else {
            return;
        };
        let password =
            password.or_else(|| connect_flow::saved_password(&profile, self.store.as_ref()));
        let Some(password) = password else {
            self.ask_password(id, None, window, cx);
            return;
        };
        let proxy_password = self.proxy_password(&profile);
        self.connecting.insert(id);
        cx.notify();
        let rt = self.rt.clone();
        let window_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let r = session::connect(&profile, &password, &proxy_password, rt).await;
            let _ = cx.update_window(window_handle, |_, window, cx| {
                let _ = this.update(cx, |app, cx| {
                    app.connecting.remove(&id);
                    app.connected(id, password, connect_flow::classify(r), window, cx);
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// As the official manager, once per server (the server keeps the flag):
    /// offer to set up IPsec after connecting.
    fn offer_ipsec(
        &mut self,
        client: softether_api::Client,
        view: Entity<ServerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::checks;
        let host = self.host.clone();
        let w = window.window_handle();
        cx.spawn(async move |_, cx| {
            let r = crate::ops::call(&client, "Debug", &checks::ipsec_flag_get()).await;
            if checks::ipsec_already_asked(&r) {
                return;
            }
            let mark = Rc::new(move |cx: &mut App| {
                let client = client.clone();
                cx.spawn(async move |_| {
                    let _ = crate::ops::call(&client, "Debug", &checks::ipsec_flag_set()).await;
                })
                .detach();
            });
            let _ = w.update(cx, |_, _, cx| {
                let (h1, h2, m1, m2) = (host.clone(), host.clone(), mark.clone(), mark);
                let content = cx
                    .new(|_| {
                        super::TextBlock(
                            checks::IPSEC_QUESTION
                                .split("\n\n")
                                .map(|p| p.to_string().into())
                                .collect(),
                        )
                    })
                    .into();
                host.update(cx, |m, cx| {
                    m.open(
                        Modal {
                            title: "Set up IPsec?".into(),
                            content,
                            buttons: vec![
                                ModalButton {
                                    label: "Not now".into(),
                                    kind: ButtonKind::Plain,
                                    on_click: Rc::new(move |_, cx| {
                                        h1.update(cx, |m, cx| m.close(cx));
                                        m1(cx);
                                    }),
                                },
                                ModalButton {
                                    label: "Set up IPsec".into(),
                                    kind: ButtonKind::Primary,
                                    on_click: Rc::new(move |window, cx| {
                                        h2.update(cx, |m, cx| m.close(cx));
                                        m2(cx);
                                        view.update(cx, |v, cx| {
                                            v.show("IPsec / L2TP", window, cx);
                                        });
                                    }),
                                },
                            ],
                            width: px(560.),
                            error: None,
                            busy: false,
                        },
                        cx,
                    )
                });
            });
        })
        .detach();
    }

    fn connected(
        &mut self,
        id: Uuid,
        password: String,
        outcome: Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.profiles.get(id).is_none() {
            // Deleted while connecting: drop the result.
            return;
        }
        match outcome {
            Outcome::Connected(s) => {
                if let Some(w) =
                    connect_flow::remember_password(&s.profile, &password, self.store.as_ref())
                {
                    toast(&self.host, w, ToastKind::Error, cx);
                }
                // As the official manager: a server administrator's
                // connection checks the server's build for updates.
                let target = match s.hub_admin() {
                    Some(_) => None,
                    None => crate::updates::Target::new(
                        &s.info.server_family_name,
                        &s.info.server_product_name,
                        s.info.server_build_int,
                        s.kind == session::ServerKind::Bridge,
                        &s.profile.host,
                    ),
                };
                let ask_ipsec =
                    s.hub_admin().is_none() && crate::checks::ask_ipsec(&|c| s.caps.has(c));
                let client = s.client.clone();
                let host = self.host.clone();
                let view = cx.new(|cx| ServerView::new(*s, host, window, cx));
                self.servers.insert(id, view.clone());
                self.selected = Some(id);
                if ask_ipsec {
                    self.offer_ipsec(client, view, window, cx);
                }
                if let Some(t) = target {
                    self.check_update(id, t, cx);
                }
            }
            Outcome::AskPassword { error } => self.ask_password(id, error, window, cx),
            Outcome::Trust { fingerprint } => {
                let weak = cx.weak_entity();
                let fp = fingerprint.clone();
                confirm(
                    &self.host,
                    "Trust this server?",
                    &format!(
                        "This is the first connection to this server. Its certificate's SHA-256 fingerprint is:\n\n{fingerprint}\n\nCompare it with the server's certificate (Encryption page, or the server console) before trusting it. It is remembered for this server."
                    ),
                    "Trust and connect",
                    false,
                    Rc::new(move |w, cx| {
                        let _ =
                            weak.update(cx, |app, cx| app.trust(id, &fp, password.clone(), w, cx));
                    }),
                    cx,
                );
            }
            Outcome::CertChanged { pinned, presented } => {
                let weak = cx.weak_entity();
                let fp = presented.clone();
                confirm(
                    &self.host,
                    "The server's certificate has changed",
                    &format!(
                        "The certificate this server presented is not the one you trusted before.\n\nTrusted: {pinned}\nPresented: {presented}\n\nThis happens when the certificate was replaced or regenerated, but it can also mean someone is intercepting the connection. Only continue if you know the certificate was changed."
                    ),
                    "Trust the new certificate",
                    true,
                    Rc::new(move |w, cx| {
                        let _ =
                            weak.update(cx, |app, cx| app.trust(id, &fp, password.clone(), w, cx));
                    }),
                    cx,
                );
            }
            Outcome::Failed(msg) => alert(&self.host, "Couldn't connect", &msg, cx),
        }
    }

    fn trust(
        &mut self,
        id: Uuid,
        fingerprint: &str,
        password: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if connect_flow::pin(&mut self.profiles, id, fingerprint).is_some() {
            self.save_profiles(cx);
            self.connect(id, Some(password), window, cx);
        }
    }

    fn ask_password(
        &mut self,
        id: Uuid,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.profiles.get(id) else {
            return;
        };
        let who: &'static str = if p.hub.as_deref().is_some_and(|h| !h.is_empty()) {
            "The virtual hub's administrator password."
        } else {
            "The server administrator password."
        };
        let fields = vec![Field::password("password", "Password").required().help(who)];
        let form = cx.new(|cx| FormView::new(fields, json!({}), false, window, cx));
        let (h1, f2) = (self.host.clone(), form.clone());
        let weak = cx.weak_entity();
        let title = format!("Connect to {}", p.name);
        self.host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: title.into(),
                    content: form.into(),
                    buttons: vec![
                        ModalButton {
                            label: "Cancel".into(),
                            kind: ButtonKind::Plain,
                            on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                        },
                        ModalButton {
                            label: "Connect".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |w, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                let pw = get_str(&v, "password");
                                let _ = weak.update(cx, |app, cx| {
                                    app.host.update(cx, |m, cx| m.close(cx));
                                    app.connect(id, Some(pw), w, cx);
                                });
                            }),
                        },
                    ],
                    width: px(460.),
                    error: error.map(Into::into),
                    busy: false,
                },
                cx,
            )
        });
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut list = v_flex().gap_1();
        for p in &self.profiles.servers {
            let id = p.id;
            let active = self.selected == Some(id);
            let state = if self.servers.contains_key(&id) {
                Some(theme.success)
            } else if self.connecting.contains(&id) {
                Some(theme.warning)
            } else {
                None
            };
            let sub = match p.hub.as_deref().filter(|h| !h.is_empty()) {
                Some(h) => format!("{}:{} · hub {h}", p.host, p.port),
                None => format!("{}:{}", p.host, p.port),
            };
            list = list.child(
                h_flex()
                    .id(SharedString::from(format!("srv-{id}")))
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(active, |d| d.bg(theme.list_active))
                    .when(!active, |d| d.hover(|d| d.bg(theme.accent)))
                    .children(super::art::icon(
                        if self.servers.contains_key(&id) {
                            crate::art::Art::ServerOnline
                        } else {
                            crate::art::Art::ServerOffline
                        },
                        24.,
                    ))
                    .child(
                        div()
                            .size(px(8.))
                            .flex_none()
                            .rounded_full()
                            .bg(state.unwrap_or(theme.muted))
                            .border_1()
                            .border_color(theme.border),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.foreground)
                                    .truncate()
                                    .child(p.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(sub),
                            ),
                    )
                    .on_click(cx.listener(move |app, ev: &ClickEvent, w, cx| {
                        app.selected = Some(id);
                        if ev.click_count() >= 2 && !app.servers.contains_key(&id) {
                            app.connect(id, None, w, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        let sel = self.selected;
        v_flex()
            .w(px(240.))
            .flex_none()
            .h_full()
            .p_2()
            .gap_2()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .px_1()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child("Servers"),
                    )
                    .child(
                        tool_button("new-server", "New…", true)
                            .on_click(cx.listener(|app, _, w, cx| app.edit_server(None, w, cx))),
                    ),
            )
            .child(
                div()
                    .id("server-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(
                tool_button("new-cert", "Create certificate…", true)
                    .on_click(cx.listener(|app, _, w, cx| app.open_certgen(w, cx))),
            )
            .child(
                tool_button("smartcards", "Smart card manager…", true)
                    .on_click(cx.listener(|app, _, w, cx| app.smart_cards(w, cx))),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(tool_button("edit-server", "Edit…", sel.is_some()).on_click(
                        cx.listener(move |app, _, w, cx| {
                            if let Some(id) = app.selected {
                                app.edit_server(Some(id), w, cx)
                            }
                        }),
                    ))
                    .child(tool_button("del-server", "Delete", sel.is_some()).on_click(
                        cx.listener(move |app, _, _, cx| {
                            if let Some(id) = app.selected {
                                app.delete_server(id, cx)
                            }
                        }),
                    ))
                    .child(div().flex_1())
                    .child(
                        tool_button("about", "About…", true)
                            .on_click(cx.listener(|app, _, w, cx| app.about(w, cx))),
                    ),
            )
    }

    fn render_main(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(id) = self.selected else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .children(super::art::picture(crate::art::Art::ManagerLogo, 486.))
                .child(
                    div()
                        .text_xl()
                        .text_color(theme.foreground)
                        .child("SoftEther VPN Server Manager"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Add a VPN Server or VPN Bridge to manage it."),
                )
                .child(
                    Button::new("first-server")
                        .label("New server…")
                        .primary()
                        .on_click(cx.listener(|app, _, w, cx| app.edit_server(None, w, cx))),
                )
                .child(div().pt_4().child(self.pictures_checkbox(cx)))
                .into_any_element();
        };
        if let Some(view) = self.servers.get(&id) {
            return v_flex()
                .size_full()
                .child(
                    h_flex()
                        .px_3()
                        .py_1()
                        .gap_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child({
                                    let s = &view.read(cx).session;
                                    format!(
                                        "{} · {} · {}",
                                        s.profile.name,
                                        s.kind.label(),
                                        s.info.server_version_string
                                    )
                                }),
                        )
                        .child(
                            tool_button("disconnect", "Disconnect", true)
                                .on_click(cx.listener(move |app, _, _, cx| app.disconnect(id, cx))),
                        ),
                )
                .when_some(self.updates.get(&id).cloned(), |col, (_, u)| {
                    let url = u.url.clone();
                    col.child(
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .bg(theme.muted)
                            .child(div().flex_1().text_sm().text_color(theme.foreground).child(
                                format!(
                                    "A newer build of this server is available: {} (build {}, released {}).",
                                    u.version, u.build, u.date
                                ),
                            ))
                            .child(tool_button("upd-open", "Download…", true).on_click(
                                cx.listener(move |_, _, _, cx| cx.open_url(&url)),
                            ))
                            .child(tool_button("upd-ignore", "Don't remind me", true).on_click(
                                cx.listener(move |app, _, _, cx| app.dismiss_update(id, true, cx)),
                            ))
                            .child(tool_button("upd-close", "Close", true).on_click(
                                cx.listener(move |app, _, _, cx| app.dismiss_update(id, false, cx)),
                            )),
                    )
                })
                .child(div().flex_1().min_h_0().child(view.clone()))
                .into_any_element();
        }
        let Some(p) = self.profiles.get(id).cloned() else {
            return div().into_any_element();
        };
        let busy = self.connecting.contains(&id);
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .children(super::art::picture(crate::art::Art::ManagerLogo, 486.))
            .children(super::art::icon(crate::art::Art::VpnServer, 48.))
            .child(
                div()
                    .text_xl()
                    .text_color(theme.foreground)
                    .child(p.name.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!("{}:{}", p.host, p.port)),
            )
            .child(
                Button::new("connect")
                    .label(if busy { "Connecting…" } else { "Connect" })
                    .primary()
                    .disabled(busy)
                    .on_click(cx.listener(move |app, _, w, cx| app.connect(id, None, w, cx))),
            )
            .child(div().pt_4().child(self.pictures_checkbox(cx)))
            .into_any_element()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let narrow = window.viewport_size().width < px(720.);
        let show_sidebar = !narrow || self.sidebar_open;
        let mut root = div()
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground);
        let mut body = h_flex().size_full();
        if show_sidebar {
            body = body.child(self.render_sidebar(cx));
        }
        let main = self.render_main(cx);
        let mut main_col = v_flex().flex_1().min_w_0().h_full();
        if narrow {
            main_col = main_col.child(
                h_flex()
                    .p_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        tool_button(
                            "toggle-sidebar",
                            if self.sidebar_open {
                                "Hide servers"
                            } else {
                                "Servers"
                            },
                            true,
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.sidebar_open = !app.sidebar_open;
                            cx.notify();
                        })),
                    ),
            );
        }
        body = body.child(main_col.child(div().flex_1().min_h_0().child(main)));
        root = root.child(body);
        if let Some(o) = render_overlay(&self.host, cx) {
            root = root.child(o);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[std::prelude::v1::test]
    fn server_form_round_trips_a_profile() {
        let mut p = ServerProfile::new("vpn.example.com");
        p.port = 5555;
        p.hub = Some("HUB".into());
        p.pinned_fingerprint = Some("AA".into());
        let v = profile_to_form(&p, "");
        let back = form_to_profile(&v, p.clone()).unwrap();
        assert_eq!(back, p);
    }

    #[std::prelude::v1::test]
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

    #[std::prelude::v1::test]
    fn proxy_needs_a_host() {
        let p = ServerProfile::new("a");
        let mut v = profile_to_form(&p, "");
        v["proxy_type"] = json!(1);
        assert!(form_to_profile(&v, p).unwrap_err().contains("proxy host"));
    }

    #[std::prelude::v1::test]
    fn changing_host_forgets_the_pinned_certificate() {
        let mut p = ServerProfile::new("a");
        p.pinned_fingerprint = Some("AA".into());
        let mut v = profile_to_form(&p, "");
        v["host"] = json!("b");
        assert_eq!(form_to_profile(&v, p).unwrap().pinned_fingerprint, None);
    }

    #[std::prelude::v1::test]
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

    #[std::prelude::v1::test]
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
