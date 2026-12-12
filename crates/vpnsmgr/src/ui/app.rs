//! The window: saved servers on the left, the connected server on the right.

use super::form::FormView;
use super::server::ServerView;
use super::{
    ButtonKind, Modal, ModalButton, ModalHost, ToastKind, alert, confirm, render_overlay, toast,
    tool_button,
};
use crate::config::{Profiles, ServerProfile};
use crate::connect_flow::{self, Outcome};
use crate::secrets::SecretStore;
use crate::session;
use crate::spec::{Field, get_bool, get_str, get_u64};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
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
    ]
}

pub fn profile_to_form(p: &ServerProfile) -> Value {
    json!({
        "name": p.name, "host": p.host, "port": p.port,
        "hub_admin": p.hub.as_deref().is_some_and(|h| !h.is_empty()),
        "hub": p.hub.clone().unwrap_or_default(),
        "save_password": p.save_password,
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
        AppView {
            profiles,
            path,
            store,
            rt,
            host,
            selected,
            servers: HashMap::new(),
            connecting: HashSet::new(),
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

    fn edit_server(&mut self, id: Option<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let base = id
            .and_then(|i| self.profiles.get(i).cloned())
            .unwrap_or_else(|| {
                let mut p = ServerProfile::new("");
                p.name.clear();
                p
            });
        let editing = id.is_some();
        let form =
            cx.new(|cx| FormView::new(server_fields(), profile_to_form(&base), false, window, cx));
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
                    app.profiles.remove(id);
                    app.servers.remove(&id);
                    let _ = app.store.delete(id);
                    app.selected = app.profiles.servers.first().map(|p| p.id);
                    app.save_profiles(cx);
                    cx.notify();
                });
            }),
            cx,
        );
    }

    fn disconnect(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.servers.remove(&id);
        cx.notify();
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
        self.connecting.insert(id);
        cx.notify();
        let rt = self.rt.clone();
        let window_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let r = session::connect(&profile, &password, rt).await;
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

    fn connected(
        &mut self,
        id: Uuid,
        password: String,
        outcome: Outcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match outcome {
            Outcome::Connected(s) => {
                if let Some(w) =
                    connect_flow::remember_password(&s.profile, &password, self.store.as_ref())
                {
                    toast(&self.host, w, ToastKind::Error, cx);
                }
                let host = self.host.clone();
                let view = cx.new(|cx| ServerView::new(*s, host, window, cx));
                self.servers.insert(id, view);
                self.selected = Some(id);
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
                    )),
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
        let v = profile_to_form(&p);
        let back = form_to_profile(&v, p.clone()).unwrap();
        assert_eq!(back, p);
    }

    #[std::prelude::v1::test]
    fn changing_host_forgets_the_pinned_certificate() {
        let mut p = ServerProfile::new("a");
        p.pinned_fingerprint = Some("AA".into());
        let mut v = profile_to_form(&p);
        v["host"] = json!("b");
        assert_eq!(form_to_profile(&v, p).unwrap().pinned_fingerprint, None);
    }

    #[std::prelude::v1::test]
    fn hub_admin_needs_a_hub() {
        let p = ServerProfile::new("a");
        let mut v = profile_to_form(&p);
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
        let keys: Vec<_> = server_fields().iter().map(|f| f.key).collect();
        let v = profile_to_form(&ServerProfile::new("a"));
        for k in keys {
            assert!(v.get(k).is_some(), "{k}");
        }
    }
}
