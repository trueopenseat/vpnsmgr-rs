//! One screen from `spec::Page`: a list with actions, a settings form, or an
//! editable array.

use super::actions::{self, Env};
use super::form::FormView;
use super::table::Rows;
use super::{ButtonKind, Modal, ModalButton, ToastKind, toast, tool_button};
use crate::loadable::{Loadable, RefreshPolicy};
use crate::ops;
use crate::spec::{Action, ArrayPage, Page, move_item};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::table::{DataTable, TableEvent, TableState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub struct PageView {
    page: Page,
    env: Env,
    data: Loadable<Value>,
    table: Entity<TableState<Rows>>,
    form: Option<Entity<FormView>>,
    /// Array pages: the items being edited and whether they differ from the server.
    items: Vec<Value>,
    dirty: bool,
    /// The next load replaces local edits (after Save or an explicit discard).
    discard_edits: bool,
    last_load: Option<Instant>,
    /// List pages: the warning from `ListPage::notice`, once loaded.
    notice: Option<crate::spec::NoticeView>,
    /// Waiting for the restarted server to answer again.
    restarting: bool,
    /// An installed `hamcore.se2` holding the WinPcap installer.
    installer: Option<std::path::PathBuf>,
    /// The navigation entry that opened the page: picks its icon and pictures.
    pub nav_title: &'static str,
    policy: RefreshPolicy,
    window: AnyWindowHandle,
    _subs: Vec<Subscription>,
}

impl PageView {
    pub fn new(page: Page, env: Env, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns = match &page {
            Page::List(p) => p.columns.clone(),
            Page::Array(p) => p.columns.clone(),
            Page::Settings(_) => vec![],
        };
        let icon = match &page {
            Page::List(p) => crate::art::row_icon(p.method),
            Page::Array(p) => crate::art::row_icon(p.get),
            Page::Settings(_) => None,
        };
        let table = cx.new(|cx| {
            TableState::new(
                Rows {
                    columns,
                    rows: vec![],
                    icon,
                },
                window,
                cx,
            )
        });
        let sub = cx.subscribe_in(&table, window, |this, _, ev: &TableEvent, window, cx| {
            if let TableEvent::DoubleClickedRow(_) = ev {
                this.default_action(window, cx);
            }
            cx.notify();
        });
        let mut v = PageView {
            page,
            env,
            data: Loadable::Idle,
            table,
            form: None,
            items: vec![],
            dirty: false,
            discard_edits: false,
            last_load: None,
            notice: None,
            restarting: false,
            installer: None,
            nav_title: "",
            policy: RefreshPolicy::default(),
            window: window.window_handle(),
            _subs: vec![sub],
        };
        // Actions refresh this page when they finish.
        let weak = cx.weak_entity();
        v.env.refresh = Rc::new(move |cx| {
            let _ = weak.update(cx, |p, cx| p.reload(cx));
        });
        v.reload(cx);
        if v.live() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let Ok(()) = this.update(cx, |p, cx| {
                        let loading = p.data.is_loading();
                        if p.policy.should_refresh(
                            p.last_load
                                .unwrap_or(Instant::now() - Duration::from_secs(3600)),
                            Instant::now(),
                            true,
                            loading,
                        ) {
                            p.reload(cx);
                        }
                    }) else {
                        return;
                    };
                }
            })
            .detach();
        }
        v
    }

    fn live(&self) -> bool {
        match &self.page {
            Page::List(p) => p.live,
            // Only read-only settings refresh by themselves: never reset a form being edited.
            Page::Settings(p) => p.live && p.set.is_none(),
            Page::Array(_) => false,
        }
    }

    fn get_call(&self) -> (&'static str, Value) {
        match &self.page {
            Page::List(p) => (p.method, (p.params)(&self.env.ctx, &Value::Null)),
            Page::Settings(p) => (p.get, (p.params)(&self.env.ctx, &Value::Null)),
            Page::Array(p) => (p.get, (p.params)(&self.env.ctx, &Value::Null)),
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.data.is_loading() {
            return;
        }
        self.data.start();
        cx.notify();
        let (method, params) = self.get_call();
        let client = self.env.client.clone();
        let ctx = self.env.ctx.clone();
        let notice = match &self.page {
            Page::List(p) => p.notice,
            _ => None,
        };
        cx.spawn(async move |this, cx| {
            let r = ops::call(&client, method, &params).await;
            let _ = this.update(cx, |p, cx| p.loaded(r, cx));
            if let Some(n) = notice {
                let text = ops::call(&client, n.method, &serde_json::json!({}))
                    .await
                    .ok()
                    .and_then(|v| (n.text)(&ctx, &v));
                let installer = match &text {
                    Some(t) if t.winpcap => {
                        cx.background_executor()
                            .spawn(async {
                                crate::hamcore::find_winpcap_installer(
                                    &crate::hamcore::candidates(),
                                )
                                .map(|(p, _)| p)
                            })
                            .await
                    }
                    _ => None,
                };
                let _ = this.update(cx, |p, cx| {
                    p.notice = text;
                    p.installer = installer;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn loaded(&mut self, r: Result<Value, String>, cx: &mut Context<Self>) {
        self.last_load = Some(Instant::now());
        if let Ok(v) = &r {
            match &self.page {
                Page::List(p) => {
                    let mut rows = ops::rows(v, p.rows);
                    if let Some(keep) = p.keep {
                        rows.retain(|r| keep(&self.env.ctx, r));
                    }
                    self.set_rows(rows, cx);
                }
                Page::Array(p) => {
                    // Edits not yet saved survive a reload, unless discarded.
                    if reload_replaces(self.dirty, self.discard_edits) {
                        self.items = ops::rows(v, p.array);
                        self.dirty = false;
                        let rows = self.items.clone();
                        self.set_rows(rows, cx);
                    }
                    self.discard_edits = false;
                }
                Page::Settings(p) => {
                    let fields = p.fields.clone();
                    let editing = p.set.is_some();
                    let v = v.clone();
                    let window = self.window;
                    let weak = cx.weak_entity();
                    let (client, ctx) = (self.env.client.clone(), self.env.ctx.clone());
                    // Building inputs needs a window.
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, cx| {
                            let form = cx.new(|cx| {
                                let mut f = FormView::new(fields, v, editing, window, cx);
                                if editing {
                                    f.load_lookups(&client, &ctx, window, cx);
                                }
                                f
                            });
                            let _ = weak.update(cx, |p, cx| {
                                p.form = Some(form);
                                cx.notify();
                            });
                        });
                    });
                }
            }
        }
        self.data.finish(r);
        cx.notify();
    }

    fn set_rows(&mut self, rows: Vec<Value>, cx: &mut Context<Self>) {
        self.table.update(cx, |t, cx| {
            let keep = t.selected_row().filter(|r| *r < rows.len());
            t.delegate_mut().rows = rows;
            t.refresh(cx);
            if let Some(r) = keep {
                t.set_selected_row(r, cx);
            }
        });
    }

    fn selected(&self, cx: &App) -> Option<Value> {
        let t = self.table.read(cx);
        t.selected_row()
            .and_then(|i| t.delegate().rows.get(i).cloned())
    }

    fn actions(&self) -> &[Action] {
        match &self.page {
            Page::List(p) => &p.actions,
            Page::Settings(p) => &p.actions,
            Page::Array(_) => &[],
        }
    }

    /// Double-click: open (hubs), edit, or details, whichever the page has.
    fn default_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Array(_) = self.page {
            self.edit_item(window, cx);
            return;
        }
        let pick = self
            .actions()
            .iter()
            .find(|a| matches!(a, Action::Open { .. }))
            .or_else(|| {
                self.actions()
                    .iter()
                    .find(|a| matches!(a, Action::Edit { .. }))
            })
            .or_else(|| {
                self.actions().iter().find(|a| {
                    matches!(
                        a,
                        Action::Details {
                            needs_row: true,
                            ..
                        }
                    )
                })
            })
            .cloned();
        if let (Some(a), Some(row)) = (pick, self.selected(cx)) {
            actions::run(&a, &row, &self.env, window, cx);
        }
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let Page::Settings(p) = &self.page else {
            return;
        };
        let (Some(set), Some(form)) = (p.set, self.form.clone()) else {
            return;
        };
        let validate = p.validate;
        let Some(value) = form.update(cx, |f, cx| f.submit(cx)) else {
            return;
        };
        if let Some(msg) = validate.and_then(|f| f(&value)) {
            toast(&self.env.host, msg, ToastKind::Error, cx);
            return;
        }
        let mut done = self.env.clone();
        let weak = cx.weak_entity();
        done.refresh = Rc::new(move |cx| {
            let _ = weak.update(cx, |p, cx| {
                p.data = Loadable::Idle;
                p.reload(cx)
            });
        });
        match p.confirm {
            None => actions::call_then_refresh(&done, set, value, "Saved", cx),
            Some(question) => {
                let host = self.env.host.clone();
                super::confirm(
                    &host,
                    "Are you sure?",
                    question,
                    "Save",
                    true,
                    Rc::new(move |_, cx| {
                        actions::call_then_refresh(&done, set, value.clone(), "Saved", cx)
                    }),
                    cx,
                );
            }
        }
    }

    // ----- array pages -----

    fn array(&self) -> Option<&ArrayPage> {
        match &self.page {
            Page::Array(p) => Some(p),
            _ => None,
        }
    }

    fn items_changed(&mut self, select: Option<usize>, cx: &mut Context<Self>) {
        self.dirty = true;
        let rows = self.items.clone();
        self.table.update(cx, |t, cx| {
            t.delegate_mut().rows = rows;
            t.refresh(cx);
            if let Some(r) = select {
                t.set_selected_row(r, cx);
            }
        });
        cx.notify();
    }

    fn edit_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.table.read(cx).selected_row() else {
            return;
        };
        self.open_item_form(Some(ix), window, cx);
    }

    fn open_item_form(&mut self, ix: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.array() else { return };
        let base = match ix {
            Some(i) => self.items[i].clone(),
            None => p.new_item.clone(),
        };
        let fields = p.item_form.fields.clone();
        let title = p.item_form.title;
        let (client, ctx) = (self.env.client.clone(), self.env.ctx.clone());
        let form = cx.new(|cx| {
            let mut f = FormView::new(fields, base, ix.is_some(), window, cx);
            f.load_lookups(&client, &ctx, window, cx);
            f
        });
        let host = self.env.host.clone();
        let (h1, h2, f2) = (host.clone(), host.clone(), form.clone());
        let weak = cx.weak_entity();
        host.update(cx, |m, cx| {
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
                            label: "OK".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |_, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                h2.update(cx, |m, cx| m.close(cx));
                                let _ = weak.update(cx, |p, cx| {
                                    let at = match ix {
                                        Some(i) => {
                                            p.items[i] = v;
                                            i
                                        }
                                        None => {
                                            p.items.push(v);
                                            p.items.len() - 1
                                        }
                                    };
                                    p.items_changed(Some(at), cx);
                                });
                            }),
                        },
                    ],
                    width: px(720.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    fn duplicate_item(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.table.read(cx).selected_row() else {
            return;
        };
        let Some(item) = self.items.get(ix) else {
            return;
        };
        self.items.insert(ix + 1, crate::ops::duplicate(item));
        self.items_changed(Some(ix + 1), cx);
    }

    fn delete_item(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.table.read(cx).selected_row() else {
            return;
        };
        if ix < self.items.len() {
            self.items.remove(ix);
            let sel = (!self.items.is_empty()).then(|| ix.min(self.items.len() - 1));
            self.items_changed(sel, cx);
        }
    }

    fn move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(ix) = self.table.read(cx).selected_row() else {
            return;
        };
        let key = self.array().and_then(|p| p.priority_key);
        if move_item(&mut self.items, ix, delta, key) {
            self.items_changed(Some((ix as isize + delta) as usize), cx);
        }
    }

    fn save_array(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.array() else { return };
        let Some(base) = self.data.value().cloned() else {
            return;
        };
        let mut base = base;
        // The get result carries the hub name; make sure the set does too.
        if let Some(o) = (p.params)(&self.env.ctx, &Value::Null).as_object() {
            for (k, v) in o {
                base[k] = v.clone();
            }
        }
        let value = ops::with_array(&base, p.array, &self.items);
        let set = p.set;
        let client = self.env.client.clone();
        let host = self.env.host.clone();
        cx.spawn(async move |this, cx| {
            let r = ops::call(&client, set, &value).await;
            let _ = this.update(cx, |p, cx| match r {
                Ok(_) => {
                    toast(&host, "Saved", ToastKind::Info, cx);
                    p.discard_edits = true;
                    p.reload(cx);
                }
                // Keep the edits so they can be fixed and saved again.
                Err(e) => toast(&host, e, ToastKind::Error, cx),
            });
        })
        .detach();
    }

    /// Changes applied on the server at once need the page saved first.
    fn refuse_if_dirty(&self, cx: &mut Context<Self>) -> bool {
        if self.dirty {
            toast(
                &self.env.host,
                "Save or discard your changes on this page first.",
                ToastKind::Error,
                cx,
            );
        }
        self.dirty
    }

    fn add_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.array() else { return };
        let Some((method, arr)) = p.add_now else {
            return;
        };
        if self.refuse_if_dirty(cx) {
            return;
        }
        let fields = p.item_form.fields.clone();
        let base = p.new_item.clone();
        let env = self.env.clone();
        let hub = self.env.ctx.hub().to_string();
        let form = cx.new(|cx| {
            let mut f = FormView::new(fields, base, false, window, cx);
            f.load_lookups(&env.client, &env.ctx, window, cx);
            f
        });
        let host = env.host.clone();
        let (h1, f2) = (host.clone(), form.clone());
        host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: "Add rule now".into(),
                    content: form.into(),
                    buttons: vec![
                        ModalButton {
                            label: "Cancel".into(),
                            kind: ButtonKind::Plain,
                            on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                        },
                        ModalButton {
                            label: "Add".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |_, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                env.host.update(cx, |m, cx| m.close(cx));
                                let params = json!({ "HubName_str": hub, arr: [v] });
                                actions::call_then_refresh(&env, method, params, "Rule added", cx);
                            }),
                        },
                    ],
                    width: px(720.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    fn delete_now(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.array() else { return };
        let Some((method, id)) = p.delete_now else {
            return;
        };
        if self.refuse_if_dirty(cx) {
            return;
        }
        let Some(ix) = self.table.read(cx).selected_row() else {
            return;
        };
        let Some(item) = self.items.get(ix) else {
            return;
        };
        let params = json!({ "HubName_str": self.env.ctx.hub(), id: item.get(id).cloned().unwrap_or_default() });
        let env = self.env.clone();
        super::confirm(
            &self.env.host,
            "Delete rule now",
            "Delete this rule on the server immediately?",
            "Delete",
            true,
            Rc::new(move |_, cx| {
                actions::call_then_refresh(&env, method, params.clone(), "Rule deleted", cx)
            }),
            cx,
        );
    }
}

impl PageView {
    /// As the official manager after installing WinPcap: restart the VPN
    /// Server service, then wait until it answers `Test` again.
    fn restart_server(&mut self, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        super::confirm(
            &self.env.host,
            "Restart the VPN Server service",
            "After installing WinPcap, the VPN Server service must restart before local bridges \
             work. It takes a short time, but every VPN session is disconnected, and so is this \
             management session until the server is back.\n\nRestart the service now?",
            "Restart",
            true,
            Rc::new(move |_, cx| {
                let _ = weak.update(cx, |p, cx| p.restart_and_wait(cx));
            }),
            cx,
        );
    }

    /// As the official manager: run the WinPcap installer that SoftEther
    /// ships in its `hamcore.se2`, then offer to restart the service.
    fn install_winpcap(&mut self, cx: &mut Context<Self>) {
        let Some(archive) = self.installer.clone() else {
            return;
        };
        let weak = cx.weak_entity();
        super::confirm(
            &self.env.host,
            "Install WinPcap",
            "Local bridges on this VPN Server need WinPcap, which is not installed on this \
             computer. WinPcap is free software that comes with SoftEther VPN.\n\nInstall \
             WinPcap now?",
            "Install",
            false,
            Rc::new(move |_, cx| {
                let archive = archive.clone();
                let _ = weak.update(cx, |p, cx| {
                    p.restarting = true;
                    cx.notify();
                    let task = cx
                        .background_executor()
                        .spawn(async move { run_winpcap_installer(&archive) });
                    cx.spawn(async move |this, cx| {
                        let r = task.await;
                        let _ = this.update(cx, |p, cx| {
                            p.restarting = false;
                            cx.notify();
                            match r {
                                Ok(()) => p.restart_server(cx),
                                Err(e) => toast(&p.env.host, e, ToastKind::Error, cx),
                            }
                        });
                    })
                    .detach();
                });
            }),
            cx,
        );
    }

    fn restart_and_wait(&mut self, cx: &mut Context<Self>) {
        self.restarting = true;
        cx.notify();
        let client = self.env.client.clone();
        let host = self.env.host.clone();
        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let pause = || executor.timer(Duration::from_secs(1));
            let msg = crate::checks::restart_and_wait(&client, pause, 90)
                .await
                .map(|()| "The VPN Server service restarted.".to_string());
            let _ = this.update(cx, |p, cx| {
                p.restarting = false;
                match msg {
                    Ok(m) => toast(&host, m, ToastKind::Info, cx),
                    Err(e) => toast(&host, e, ToastKind::Error, cx),
                }
                p.reload(cx);
            });
        })
        .detach();
    }
}

/// Writes the installer from `archive` to a temporary file, runs it (asking
/// for administrator rights) and waits for it, then deletes it.
fn run_winpcap_installer(archive: &std::path::Path) -> Result<(), String> {
    let data = std::fs::read(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let exe = crate::hamcore::read(&data, crate::hamcore::WINPCAP_INSTALLER)?
        .ok_or("The WinPcap installer is missing from SoftEther's files.")?;
    let path = std::env::temp_dir().join(crate::hamcore::WINPCAP_INSTALLER);
    std::fs::write(&path, exe).map_err(|e| format!("{}: {e}", path.display()))?;
    let r = run_and_wait(&path);
    let _ = std::fs::remove_file(&path);
    r
}

#[cfg(windows)]
fn run_and_wait(path: &std::path::Path) -> Result<(), String> {
    // Start-Process goes through the shell, which asks for administrator
    // rights when the installer needs them, waits, and passes on its exit
    // code (`cmd /C start /WAIT` always reports success).
    let quoted = path.display().to_string().replace('\'', "''");
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "$p = Start-Process -FilePath '{quoted}' -Wait -PassThru; exit $p.ExitCode"
        ))
        .status()
        .map_err(|e| format!("The installer did not start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("The installer did not finish.".into())
    }
}

#[cfg(not(windows))]
fn run_and_wait(_: &std::path::Path) -> Result<(), String> {
    Err("The WinPcap installer runs only on Windows.".into())
}

/// Whether a reload replaces the page's items with the server's.
fn reload_replaces(dirty: bool, discard: bool) -> bool {
    !dirty || discard
}

impl Render for PageView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let selected = self.selected(cx);
        let has_row = selected.is_some();
        let description = match &self.page {
            Page::Settings(p) => p.description,
            Page::Array(p) => p.description,
            Page::List(p) => p.description,
        };

        let header = h_flex()
            .gap_3()
            .items_center()
            .children(crate::art::page_icon(self.nav_title).and_then(|a| super::art::icon(a, 32.)))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(self.page.title()),
            )
            .child(div().flex_1())
            .children(self.data.is_loading().then(|| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Loading…")
            }))
            .child(
                tool_button("refresh", "Refresh", !self.data.is_loading())
                    .on_click(cx.listener(|p, _, _, cx| {
                    if !p.dirty {
                        return p.reload(cx);
                    }
                    let weak = cx.weak_entity();
                    super::confirm(
                        &p.env.host,
                        "Discard changes",
                        "Discard your unsaved changes on this page and reload it from the server?",
                        "Discard",
                        true,
                        Rc::new(move |_, cx| {
                            let _ = weak.update(cx, |p, cx| {
                                p.discard_edits = true;
                                p.reload(cx)
                            });
                        }),
                        cx,
                    );
                })),
            );

        let mut col = v_flex().size_full().gap_3().p_4().child(header);
        if let Some(d) = description {
            col = col.child(div().text_sm().text_color(theme.muted_foreground).child(d));
        }
        let pictures: Vec<_> = crate::art::page_banners(self.nav_title)
            .iter()
            .filter_map(|a| super::art::picture(*a, 360.))
            .collect();
        if !pictures.is_empty() {
            col = col.child(h_flex().gap_4().flex_wrap().children(pictures));
        }
        if let Some(n) = self.notice.clone() {
            let mut buttons = h_flex().gap_2();
            if n.winpcap && self.installer.is_some() {
                buttons = buttons.child(
                    tool_button("notice-winpcap", "Install WinPcap…", !self.restarting)
                        .on_click(cx.listener(|p, _, _, cx| p.install_winpcap(cx))),
                );
            } else if let Some((label, url)) = n.link {
                buttons = buttons.child(
                    tool_button("notice-link", label, true)
                        .on_click(move |_, _, cx| cx.open_url(url)),
                );
            }
            if n.restart {
                let label = if self.restarting {
                    "Waiting for the server…"
                } else {
                    "Restart the VPN Server service…"
                };
                buttons = buttons.child(
                    tool_button("notice-restart", label, !self.restarting)
                        .on_click(cx.listener(|p, _, _, cx| p.restart_server(cx))),
                );
            }
            let mut boxed = v_flex()
                .gap_2()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(theme.warning)
                .text_sm()
                .text_color(theme.foreground)
                .child(n.text);
            if n.link.is_some() || n.restart {
                boxed = boxed.child(buttons);
            }
            col = col.child(boxed);
        }
        if let Some(e) = self.data.error() {
            col = col.child(
                h_flex()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.danger)
                    .text_sm()
                    .text_color(theme.danger)
                    .child(div().flex_1().child(e.to_string()))
                    .child(
                        tool_button("retry", "Retry", true)
                            .on_click(cx.listener(|p, _, _, cx| p.reload(cx))),
                    ),
            );
        }

        // Toolbar of actions.
        let mut bar = h_flex().gap_2().flex_wrap();
        for (i, a) in self.actions().iter().enumerate() {
            let enabled = !a.needs_row() || has_row;
            let a2 = a.clone();
            bar = bar.child(
                tool_button(("act", i), a.label(), enabled).on_click(cx.listener(
                    move |p, _, window, cx| {
                        let row = p.selected(cx).unwrap_or(Value::Null);
                        actions::run(&a2, &row, &p.env, window, cx);
                    },
                )),
            );
        }

        match &self.page {
            Page::List(_) => {
                col = col.child(bar).child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(DataTable::new(&self.table).stripe(true).bordered(true)),
                );
            }
            Page::Settings(p) => {
                let can_save = p.set.is_some() && self.form.is_some();
                let mut save = h_flex().gap_2().items_start();
                if can_save {
                    save = save.child(
                        Button::new("save")
                            .label("Save")
                            .primary()
                            .on_click(cx.listener(|p, _, _, cx| p.save_settings(cx))),
                    );
                }
                col = col.child(
                    div()
                        .id("settings-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(
                            v_flex()
                                .gap_4()
                                .max_w(px(860.))
                                .children(self.form.clone())
                                .child(save.child(bar)),
                        ),
                );
            }
            Page::Array(p) => {
                let mut abar = h_flex().gap_2().flex_wrap();
                if p.can_add_delete {
                    abar = abar.child(
                        tool_button("add", "Add…", true)
                            .on_click(cx.listener(|p, _, w, cx| p.open_item_form(None, w, cx))),
                    );
                }
                abar = abar.child(
                    tool_button("edit", "Edit…", has_row)
                        .on_click(cx.listener(|p, _, w, cx| p.edit_item(w, cx))),
                );
                if p.can_add_delete {
                    abar = abar.child(
                        tool_button("dup", "Duplicate", has_row)
                            .on_click(cx.listener(|p, _, _, cx| p.duplicate_item(cx))),
                    );
                    abar = abar.child(
                        tool_button("del", "Delete", has_row)
                            .on_click(cx.listener(|p, _, _, cx| p.delete_item(cx))),
                    );
                }
                if p.priority_key.is_some() {
                    abar = abar
                        .child(
                            tool_button("up", "Move up", has_row)
                                .on_click(cx.listener(|p, _, _, cx| p.move_selected(-1, cx))),
                        )
                        .child(
                            tool_button("down", "Move down", has_row)
                                .on_click(cx.listener(|p, _, _, cx| p.move_selected(1, cx))),
                        );
                }
                abar = abar.child(div().flex_1());
                if p.add_now.is_some() {
                    abar = abar.child(
                        tool_button("addnow", "Add now…", true)
                            .on_click(cx.listener(|p, _, w, cx| p.add_now(w, cx))),
                    );
                }
                if p.delete_now.is_some() {
                    abar = abar.child(
                        tool_button("delnow", "Delete now", has_row)
                            .on_click(cx.listener(|p, _, _, cx| p.delete_now(cx))),
                    );
                }
                let dirty = self.dirty;
                let save = h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        Button::new("save")
                            .label("Save")
                            .primary()
                            .disabled(!dirty || self.data.value().is_none())
                            .on_click(cx.listener(|p, _, _, cx| p.save_array(cx))),
                    )
                    .children(dirty.then(|| {
                        div()
                            .text_sm()
                            .text_color(theme.warning)
                            .child("Unsaved changes")
                    }));
                col = col
                    .child(abar)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(DataTable::new(&self.table).stripe(true).bordered(true)),
                    )
                    .child(save);
            }
        }
        col
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the installer out of an archive as the bridge page does, with a
    /// Windows tool standing in for WinPcap's: started, waited for, and its
    /// failure reported.
    #[cfg(windows)]
    fn archive_with(tool: &str) -> std::path::PathBuf {
        let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let exe = std::fs::read(std::path::Path::new(&sys).join("System32").join(tool)).unwrap();
        let data = crate::hamcore::write(&[(crate::hamcore::WINPCAP_INSTALLER, exe.as_slice())]);
        let path = std::env::temp_dir().join(format!("vpnsmgr-test-{tool}.se2"));
        std::fs::write(&path, data).unwrap();
        path
    }

    #[cfg(windows)]
    #[std::prelude::v1::test]
    fn the_installer_is_run_and_waited_for() {
        // whoami exits 0; where without arguments exits 2.
        assert_eq!(run_winpcap_installer(&archive_with("whoami.exe")), Ok(()));
        assert!(run_winpcap_installer(&archive_with("where.exe")).is_err());
        assert!(
            !std::env::temp_dir()
                .join(crate::hamcore::WINPCAP_INSTALLER)
                .exists()
        );
    }

    #[cfg(not(windows))]
    #[std::prelude::v1::test]
    fn the_installer_only_runs_on_windows() {
        let err = run_and_wait(std::path::Path::new("x.exe")).unwrap_err();
        assert!(err.contains("only on Windows"));
    }

    #[std::prelude::v1::test]
    fn reloads_keep_unsaved_edits() {
        assert!(reload_replaces(false, false));
        assert!(!reload_replaces(true, false));
        assert!(reload_replaces(true, true));
    }
}
