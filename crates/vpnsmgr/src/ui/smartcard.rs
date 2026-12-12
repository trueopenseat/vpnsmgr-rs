//! The Smart Card Manager: pick a PKCS#11 module and card, log in, then list,
//! import, export and delete objects and change the PIN, as the official
//! manager's Smart Card Manager does. The certificate tool writes to a card
//! through `choose_card` too.

use super::form::FormView;
use super::table::Rows;
use super::{ButtonKind, Callback, Modal, ModalButton, ModalHost, ToastKind, confirm, toast};
use crate::smartcard::{self, Card, Kind};
use crate::spec::{Column, Field, get_bin, get_str};
use cryptoki::session::Session;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;

/// PKCS#11 modules start once per process: one card operation at a time.
static CARD_LOCK: Mutex<()> = Mutex::new(());

/// A card the user has logged in to.
#[derive(Clone)]
pub struct CardRef {
    pub module: PathBuf,
    pub slot: u64,
    pub label: String,
    pub pin: String,
}

/// Runs `f` on a logged-in session, off the UI thread.
pub fn with_card<T: Send + 'static>(
    card: &CardRef,
    f: impl FnOnce(&Session) -> Result<T, String> + Send + 'static,
    cx: &App,
) -> Task<Result<T, String>> {
    let card = card.clone();
    cx.background_executor().spawn(async move {
        let _g = CARD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let c = Card::open(&card.module)?;
        let s = c.login(card.slot, &card.pin)?;
        f(&s)
    })
}

fn tokens(module: PathBuf, cx: &App) -> Task<Result<Vec<smartcard::Token>, String>> {
    cx.background_executor().spawn(async move {
        let _g = CARD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        Card::open(&module)?.tokens()
    })
}

/// Keeps the module the user picked.
pub type RememberFn = Rc<dyn Fn(String, &mut App)>;

type AnswerFn = Rc<dyn Fn(Value, &mut App)>;

pub type ChosenFn = Rc<dyn Fn(CardRef, &mut Window, &mut App)>;

/// Asks for a module, then a card and its PIN; calls `then` once logged in
/// (both dialogs closed). `remember` keeps the module for next time.
pub fn choose_card(
    host: &Entity<ModalHost>,
    module: &str,
    remember: RememberFn,
    then: ChosenFn,
    window: &mut Window,
    cx: &mut App,
) {
    let fields = vec![
        Field::text("module", "PKCS#11 module file")
            .required()
            .help("The smart card's driver library (.dll, .so or .dylib), e.g. OpenSC's opensc-pkcs11."),
    ];
    let default = if module.is_empty() {
        smartcard::installed_modules()
            .first()
            .map(|m| m.path.display().to_string())
            .unwrap_or_default()
    } else {
        module.to_string()
    };
    let form = cx.new(|cx| {
        let mut f = FormView::new(fields, json!({ "module": default }), false, window, cx);
        let items = smartcard::installed_modules()
            .into_iter()
            .map(|m| (m.name, m.path.display().to_string()))
            .collect();
        f.offer("module", items, window, cx);
        f
    });
    let (h1, h2, f2) = (host.clone(), host.clone(), form.clone());
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: "Select a smart card".into(),
                content: super::art::with_picture(crate::art::Art::SecureBanner, form.into(), cx),
                buttons: vec![
                    cancel(&h1),
                    ModalButton {
                        label: "Next".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |window, cx| {
                            let w = window.window_handle();
                            let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            let module = PathBuf::from(get_str(&v, "module").trim());
                            let (host, remember, then) =
                                (h2.clone(), remember.clone(), then.clone());
                            host.update(cx, |m, cx| m.set_busy(true, cx));
                            let task = tokens(module.clone(), cx);
                            cx.spawn(async move |cx| {
                                let r = task.await;
                                cx.update(|cx| match r {
                                    Ok(t) if t.is_empty() => host.update(cx, |m, cx| {
                                        m.set_error(Some("No card is inserted.".into()), cx)
                                    }),
                                    Ok(t) => {
                                        host.update(cx, |m, cx| m.set_busy(false, cx));
                                        remember(module.display().to_string(), cx);
                                        let _ = w.update(cx, |_, window, cx| {
                                            log_in(
                                                &host,
                                                module.clone(),
                                                t,
                                                then.clone(),
                                                window,
                                                cx,
                                            )
                                        });
                                    }
                                    Err(e) => host.update(cx, |m, cx| m.set_error(Some(e), cx)),
                                });
                            })
                            .detach();
                        }),
                    },
                ],
                width: px(640.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

fn cancel(host: &Entity<ModalHost>) -> ModalButton {
    let h = host.clone();
    ModalButton {
        label: "Cancel".into(),
        kind: ButtonKind::Plain,
        on_click: Rc::new(move |_, cx| h.update(cx, |m, cx| m.close(cx))),
    }
}

fn token_name(t: &smartcard::Token) -> String {
    let what = [t.manufacturer.as_str(), t.model.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if what.is_empty() {
        t.label.clone()
    } else {
        format!("{} ({what})", t.label)
    }
}

fn log_in(
    host: &Entity<ModalHost>,
    module: PathBuf,
    tokens: Vec<smartcard::Token>,
    then: ChosenFn,
    window: &mut Window,
    cx: &mut App,
) {
    let fields = vec![
        Field::text("card", "Card").required(),
        Field::password("pin", "PIN").required(),
    ];
    let form = cx.new(|cx| {
        let mut f = FormView::new(
            fields,
            json!({ "card": tokens[0].label }),
            false,
            window,
            cx,
        );
        if tokens.len() > 1 {
            let items = tokens
                .iter()
                .map(|t| (token_name(t), t.label.clone()))
                .collect();
            f.offer("card", items, window, cx);
        }
        f
    });
    let (h1, h2, f2) = (host.clone(), host.clone(), form.clone());
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: "Log in to the smart card".into(),
                content: form.into(),
                buttons: vec![
                    cancel(&h1),
                    ModalButton {
                        label: "Log in".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |window, cx| {
                            let w = window.window_handle();
                            let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            let label = get_str(&v, "card");
                            let Some(t) = tokens.iter().find(|t| t.label == label) else {
                                return h2.update(cx, |m, cx| {
                                    m.set_error(
                                        Some(format!("There is no card named \"{label}\".")),
                                        cx,
                                    )
                                });
                            };
                            let card = CardRef {
                                module: module.clone(),
                                slot: t.slot,
                                label: t.label.clone(),
                                pin: get_str(&v, "pin"),
                            };
                            let (host, then) = (h2.clone(), then.clone());
                            host.update(cx, |m, cx| m.set_busy(true, cx));
                            let task = with_card(&card, |_| Ok(()), cx);
                            cx.spawn(async move |cx| {
                                let r = task.await;
                                cx.update(|cx| match r {
                                    Ok(()) => {
                                        // Close "log in" and "select".
                                        host.update(cx, |m, cx| {
                                            m.close(cx);
                                            m.close(cx);
                                        });
                                        let _ = w.update(cx, |_, window, cx| {
                                            then(card.clone(), window, cx)
                                        });
                                    }
                                    Err(e) => host.update(cx, |m, cx| m.set_error(Some(e), cx)),
                                });
                            })
                            .detach();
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

/// Certificates and keys get the official manager's icons.
fn object_icon(r: &Value) -> crate::art::Art {
    use crate::art::Art;
    match get_str(r, "kind").as_str() {
        "Certificate" => Art::Cert,
        "Private key" | "Public key" | "Secret key" => Art::Key,
        _ => Art::Secure,
    }
}

/// Opens the manager for a logged-in card.
pub fn open_manager(host: &Entity<ModalHost>, card: CardRef, window: &mut Window, cx: &mut App) {
    let title = format!("Smart card: {}", card.label);
    let view = cx.new(|cx| ManagerView::new(host.clone(), card, window, cx));
    let h = host.clone();
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.into(),
                content: view.into(),
                buttons: vec![ModalButton {
                    label: "Close".into(),
                    kind: ButtonKind::Primary,
                    on_click: Rc::new(move |_, cx| h.update(cx, |m, cx| m.close(cx))),
                }],
                width: px(760.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

fn columns() -> Vec<Column> {
    vec![
        Column::str("Name", "name", 300.),
        Column::str("Type", "kind", 160.),
        Column::str("Protected", "private", 120.),
    ]
}

struct ManagerView {
    host: Entity<ModalHost>,
    card: CardRef,
    objects: Vec<smartcard::Object>,
    table: Entity<TableState<Rows>>,
    error: Option<String>,
}

impl ManagerView {
    fn new(
        host: Entity<ModalHost>,
        card: CardRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let table = cx.new(|cx| {
            TableState::new(
                Rows {
                    columns: columns(),
                    rows: vec![],
                    icon: Some(object_icon),
                },
                window,
                cx,
            )
        });
        let mut v = ManagerView {
            host,
            card,
            objects: vec![],
            table,
            error: None,
        };
        v.reload(cx);
        v
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let task = with_card(&self.card, smartcard::list, cx);
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |v, cx| {
                match r {
                    Ok(objs) => {
                        v.error = None;
                        let rows = objs
                            .iter()
                            .map(|o| {
                                json!({
                                    "name": o.name,
                                    "kind": o.kind.label(),
                                    "private": if o.private { "Yes" } else { "No" },
                                })
                            })
                            .collect();
                        v.objects = objs;
                        v.table.update(cx, |t, cx| {
                            t.delegate_mut().rows = rows;
                            t.refresh(cx);
                        });
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn selected(&self, cx: &App) -> Option<smartcard::Object> {
        self.table
            .read(cx)
            .selected_row()
            .and_then(|i| self.objects.get(i).cloned())
    }

    /// Runs `op`, then reloads the list and tells how it went.
    fn apply(
        &mut self,
        done: &'static str,
        op: impl FnOnce(&Session) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let task = with_card(&self.card, op, cx);
        let host = self.host.clone();
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |v, cx| {
                match r {
                    Ok(()) => toast(&host, done, ToastKind::Info, cx),
                    Err(e) => toast(&host, e, ToastKind::Error, cx),
                }
                v.reload(cx);
            });
        })
        .detach();
    }

    /// A form whose values `op` writes to the card.
    fn import(&mut self, key: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (what, label) = if key {
            ("private key", "Private key file (PEM or DER)")
        } else {
            ("certificate", "Certificate file (PEM or DER)")
        };
        let fields = vec![
            Field::text("name", "Name on the card").required(),
            Field::file("file", label).required(),
        ];
        let weak = cx.weak_entity();
        ask(
            &self.host,
            &format!("Write a {what} to the card"),
            fields,
            "Write",
            Rc::new(move |v, cx| {
                let (name, data) = (get_str(&v, "name"), get_bin(&v, "file"));
                let _ = weak.update(cx, |m, cx| {
                    if key {
                        m.apply(
                            "Private key written",
                            move |s| smartcard::write_key(s, &name, &data),
                            cx,
                        )
                    } else {
                        m.apply(
                            "Certificate written",
                            move |s| smartcard::write_cert(s, &name, &data),
                            cx,
                        )
                    }
                });
            }),
            window,
            cx,
        );
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.selected(cx).filter(|o| o.kind == Kind::Certificate) else {
            return toast(
                &self.host,
                "Select a certificate first.",
                ToastKind::Error,
                cx,
            );
        };
        let name = o.name.clone();
        let task = with_card(&self.card, move |s| smartcard::read_cert(s, &name), cx);
        let host = self.host.clone();
        cx.spawn(async move |_, cx| {
            let r = match task.await {
                Ok(der) => {
                    let file = format!("{}.cer", super::certgen::file_stem(&o.name));
                    super::files::save(cx, &super::files::downloads_dir(), &file, &der).await
                }
                Err(e) => Err(e),
            };
            cx.update(|cx| match r {
                Ok(Some(p)) => toast(&host, format!("Saved {}", p.display()), ToastKind::Info, cx),
                Ok(None) => {}
                Err(e) => toast(&host, e, ToastKind::Error, cx),
            });
        })
        .detach();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.selected(cx) else {
            return toast(&self.host, "Select an object first.", ToastKind::Error, cx);
        };
        let weak = cx.weak_entity();
        let (name, kind) = (o.name.clone(), o.kind);
        let on_yes: Callback = Rc::new(move |_, cx| {
            let name = name.clone();
            let _ = weak.update(cx, |m, cx| {
                m.apply("Deleted", move |s| smartcard::delete(s, &name, kind), cx)
            });
        });
        confirm(
            &self.host,
            "Delete from the card",
            &format!(
                "Delete the {} \"{}\" from the smart card? This cannot be undone.",
                o.kind.label().to_lowercase(),
                o.name
            ),
            "Delete",
            true,
            on_yes,
            cx,
        );
    }

    fn change_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields = vec![
            Field::password("new", "New PIN").required(),
            Field::password("again", "New PIN again").required(),
        ];
        let weak = cx.weak_entity();
        ask(
            &self.host,
            "Change the PIN",
            fields,
            "Change",
            Rc::new(move |v, cx| {
                let (new, again) = (get_str(&v, "new"), get_str(&v, "again"));
                let _ = weak.update(cx, |m, cx| {
                    if new != again {
                        return toast(&m.host, "The two PINs differ.", ToastKind::Error, cx);
                    }
                    let old = m.card.pin.clone();
                    let n2 = new.clone();
                    m.apply(
                        "PIN changed",
                        move |s| smartcard::change_pin(s, &old, &n2),
                        cx,
                    );
                    m.card.pin = new;
                });
            }),
            window,
            cx,
        );
    }
}

/// A form that calls `ok` with its values and closes.
fn ask(
    host: &Entity<ModalHost>,
    title: &str,
    fields: Vec<Field>,
    ok_label: &str,
    ok: AnswerFn,
    window: &mut Window,
    cx: &mut App,
) {
    let form = cx.new(|cx| FormView::new(fields, json!({}), false, window, cx));
    let (h1, h2, f2) = (host.clone(), host.clone(), form.clone());
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content: form.into(),
                buttons: vec![
                    cancel(&h1),
                    ModalButton {
                        label: ok_label.to_string().into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |_, cx| {
                            let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            h2.update(cx, |m, cx| m.close(cx));
                            ok(v, cx);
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

impl Render for ManagerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let has = self.selected(cx).is_some();
        let btn = super::tool_button;
        let mut col = v_flex().gap_3().w_full().child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    btn("sc-cert", "Write certificate…", true)
                        .on_click(cx.listener(|m, _, w, cx| m.import(false, w, cx))),
                )
                .child(
                    btn("sc-key", "Write private key…", true)
                        .on_click(cx.listener(|m, _, w, cx| m.import(true, w, cx))),
                )
                .child(
                    btn("sc-export", "Export certificate…", has)
                        .on_click(cx.listener(|m, _, _, cx| m.export(cx))),
                )
                .child(
                    btn("sc-del", "Delete", has).on_click(cx.listener(|m, _, _, cx| m.delete(cx))),
                )
                .child(
                    btn("sc-pin", "Change PIN…", true)
                        .on_click(cx.listener(|m, _, w, cx| m.change_pin(w, cx))),
                )
                .child(
                    btn("sc-refresh", "Refresh", true)
                        .on_click(cx.listener(|m, _, _, cx| m.reload(cx))),
                ),
        );
        if let Some(e) = &self.error {
            col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()));
        }
        col.child(
            div()
                .h(px(300.))
                .child(DataTable::new(&self.table).stripe(true).bordered(true)),
        )
    }
}
