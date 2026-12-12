//! Runs a `spec::Action`: forms, edits, deletes, calls, details, downloads.

use super::form::FormView;
use super::{ButtonKind, DetailsBlock, Modal, ModalButton, ModalHost, ToastKind, confirm, toast};
use crate::ops;
use crate::spec::{Action, Ctx, Field, Target};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::*;
use serde_json::{Value, json};
use softether_api::Client;
use std::rc::Rc;

pub type OpenFn = Rc<dyn Fn(Target, &Value, &mut Window, &mut App)>;
pub type RefreshFn = Rc<dyn Fn(&mut App)>;

/// What an action needs from the screen it runs on.
#[derive(Clone)]
pub struct Env {
    pub client: Client,
    pub ctx: Ctx,
    pub host: Entity<ModalHost>,
    pub on_open: OpenFn,
    pub refresh: RefreshFn,
}

pub fn run(action: &Action, row: &Value, env: &Env, window: &mut Window, cx: &mut App) {
    match action {
        Action::Form {
            method,
            form,
            base,
            label,
            ..
        } => {
            let base = base(&env.ctx, row);
            open_form_with(
                env,
                form.title,
                form.fields.clone(),
                base,
                false,
                method,
                &format!("{label}: done"),
                form.prepare,
                form.confirm,
                window,
                cx,
            );
        }
        Action::Edit {
            get,
            set,
            form,
            key,
            ..
        } => {
            let env = env.clone();
            let (get, set, title, fields) = (*get, *set, form.title, form.fields.clone());
            let form = form.clone();
            let params = key(&env.ctx, row);
            let window_handle = window.window_handle();
            cx.spawn(async move |cx| {
                let r = ops::call(&env.client, get, &params).await;
                let _ = cx.update_window(window_handle, |_, window, cx| match r {
                    Ok(obj) => {
                        let obj = crate::spec::merge(form.with_defaults(obj), &params);
                        open_form_with(
                            &env,
                            title,
                            fields,
                            obj,
                            true,
                            set,
                            "Saved",
                            form.prepare,
                            form.confirm,
                            window,
                            cx,
                        )
                    }
                    Err(e) => toast(&env.host, e, ToastKind::Error, cx),
                });
            })
            .detach();
        }
        Action::Delete {
            method,
            key,
            confirm: text,
            label,
        } => {
            let env2 = env.clone();
            let (method, params) = (*method, key(&env.ctx, row));
            let label = *label;
            confirm(
                &env.host,
                label,
                text,
                label,
                true,
                Rc::new(move |_, cx| {
                    call_then_refresh(&env2, method, params.clone(), &format!("{label}: done"), cx)
                }),
                cx,
            );
        }
        Action::Call {
            method,
            params,
            confirm: text,
            label,
            ..
        } => {
            let (method, params) = (*method, params(&env.ctx, row));
            let label = *label;
            match text {
                Some(t) => {
                    let env2 = env.clone();
                    confirm(
                        &env.host,
                        label,
                        t,
                        label,
                        false,
                        Rc::new(move |_, cx| {
                            call_then_refresh(
                                &env2,
                                method,
                                params.clone(),
                                &format!("{label}: done"),
                                cx,
                            )
                        }),
                        cx,
                    )
                }
                None => call_then_refresh(env, method, params, &format!("{label}: done"), cx),
            }
        }
        Action::Details {
            method, key, label, ..
        } => {
            let env = env.clone();
            let (method, params, label) = (*method, key(&env.ctx, row), *label);
            cx.spawn(async move |cx| {
                let r = ops::call(&env.client, method, &params).await;
                cx.update(|cx| match r {
                    Ok(v) => show_details(&env.host, label, ops::details(&v), cx),
                    Err(e) => toast(&env.host, e, ToastKind::Error, cx),
                });
            })
            .detach();
        }
        Action::SaveFile {
            method,
            params,
            bin_key,
            file_name,
            chunked,
            ..
        } => {
            let env = env.clone();
            let (method, bin_key, chunked) = (*method, *bin_key, *chunked);
            let params = params(&env.ctx, row);
            let name = file_name(row);
            cx.spawn(async move |cx| {
                let data = if chunked {
                    ops::read_chunked(&env.client, method, &params, bin_key).await
                } else {
                    ops::read_bin(&env.client, method, &params, bin_key).await
                };
                let data = match data {
                    Ok(d) if d.is_empty() => {
                        cx.update(|cx| {
                            toast(
                                &env.host,
                                "The server returned an empty file.",
                                ToastKind::Error,
                                cx,
                            )
                        });
                        return;
                    }
                    Ok(d) => d,
                    Err(e) => {
                        cx.update(|cx| toast(&env.host, e, ToastKind::Error, cx));
                        return;
                    }
                };
                let dir = super::files::downloads_dir();
                let msg = match super::files::save(cx, &dir, &name, &data).await {
                    Ok(None) => return,
                    Ok(Some(path)) => (format!("Saved {}", path.display()), ToastKind::Info),
                    Err(e) => (e, ToastKind::Error),
                };
                cx.update(|cx| toast(&env.host, msg.0, msg.1, cx));
            })
            .detach();
        }
        Action::Open { target, .. } => (env.on_open)(*target, row, window, cx),
        Action::Export {
            method,
            params,
            form,
            build,
            label,
            ..
        } => {
            let params = params(&env.ctx, row);
            let (method, build, label) = (*method, *build, *label);
            match form {
                None => export(env, method, params, json!({}), build, label, cx),
                Some(form) => {
                    let view = cx
                        .new(|cx| FormView::new(form.fields.clone(), json!({}), false, window, cx));
                    let (h_cancel, h_ok, env_ok, view_ok) = (
                        env.host.clone(),
                        env.host.clone(),
                        env.clone(),
                        view.clone(),
                    );
                    env.host.update(cx, |m, cx| {
                        m.open(
                            Modal {
                                title: form.title.into(),
                                content: view.into(),
                                buttons: vec![
                                    ModalButton {
                                        label: "Cancel".into(),
                                        kind: ButtonKind::Plain,
                                        on_click: Rc::new(move |_, cx| {
                                            h_cancel.update(cx, |m, cx| m.close(cx))
                                        }),
                                    },
                                    ModalButton {
                                        label: "Save…".into(),
                                        kind: ButtonKind::Primary,
                                        on_click: Rc::new(move |_, cx| {
                                            let Some(values) =
                                                view_ok.update(cx, |f, cx| f.submit(cx))
                                            else {
                                                return;
                                            };
                                            h_ok.update(cx, |m, cx| m.close(cx));
                                            export(
                                                &env_ok,
                                                method,
                                                params.clone(),
                                                values,
                                                build,
                                                label,
                                                cx,
                                            );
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
        } => {
            let env = env.clone();
            let (method, rows_key, columns, keep) = (*method, *rows, *columns, *keep);
            let params = params(&env.ctx, row);
            let selected = row.clone();
            let title = title(row);
            let window_handle = window.window_handle();
            cx.spawn(async move |cx| {
                let r = ops::call(&env.client, method, &params).await;
                let _ = cx.update_window(window_handle, |_, window, cx| match r {
                    Ok(v) => {
                        let rows = crate::spec::related_rows(&v, rows_key, &selected, keep);
                        let icon = crate::art::row_icon(method);
                        show_table(&env.host, &title, columns(), rows, icon, window, cx);
                    }
                    Err(e) => toast(&env.host, e, ToastKind::Error, cx),
                });
            })
            .detach();
        }
    }
}

/// Calls `method`, shows `done` or the error, and refreshes the screen.
pub fn call_then_refresh(env: &Env, method: &'static str, params: Value, done: &str, cx: &mut App) {
    let env = env.clone();
    let done = done.to_string();
    cx.spawn(async move |cx| {
        let r = ops::call(&env.client, method, &params).await;
        cx.update(|cx| {
            match r {
                Ok(_) => toast(&env.host, done, ToastKind::Info, cx),
                Err(e) => toast(&env.host, e, ToastKind::Error, cx),
            }
            (env.refresh)(cx);
        });
    })
    .detach();
}

/// Calls `method`, builds files from the result and saves each.
fn export(
    env: &Env,
    method: &'static str,
    params: Value,
    values: Value,
    build: crate::spec::ExportFn,
    label: &str,
    cx: &mut App,
) {
    let env = env.clone();
    let label = label.trim_end_matches('…').to_string();
    cx.spawn(async move |cx| {
        let files = match ops::call(&env.client, method, &params).await {
            Ok(r) => {
                let task = cx
                    .background_executor()
                    .spawn(async move { build(&r, &values) });
                task.await
            }
            Err(e) => Err(e),
        };
        let files = match files {
            Ok(f) => f,
            Err(e) => {
                cx.update(|cx| toast(&env.host, format!("{label}: {e}"), ToastKind::Error, cx));
                return;
            }
        };
        let dir = super::files::downloads_dir();
        for (name, data) in files {
            let msg = match super::files::save(cx, &dir, &name, &data).await {
                Ok(None) => return,
                Ok(Some(p)) => (format!("Saved {}", p.display()), ToastKind::Info),
                Err(e) => (e, ToastKind::Error),
            };
            cx.update(|cx| toast(&env.host, msg.0, msg.1, cx));
        }
    })
    .detach();
}

/// A read-only table in a dialog.
pub fn show_table(
    host: &Entity<ModalHost>,
    title: &str,
    columns: Vec<crate::spec::Column>,
    rows: Vec<Value>,
    icon: Option<crate::art::RowIcon>,
    window: &mut Window,
    cx: &mut App,
) {
    let content = cx
        .new(|cx| TableBlock::new(columns, rows, icon, window, cx))
        .into();
    let h = host.clone();
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content,
                buttons: vec![ModalButton {
                    label: "Close".into(),
                    kind: ButtonKind::Primary,
                    on_click: Rc::new(move |_, cx| h.update(cx, |m, cx| m.close(cx))),
                }],
                width: px(860.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

struct TableBlock {
    table: Entity<TableState<super::table::Rows>>,
    empty: bool,
}

impl TableBlock {
    fn new(
        columns: Vec<crate::spec::Column>,
        rows: Vec<Value>,
        icon: Option<crate::art::RowIcon>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let empty = rows.is_empty();
        let table = cx.new(|cx| {
            TableState::new(
                super::table::Rows {
                    columns,
                    rows,
                    icon,
                },
                window,
                cx,
            )
        });
        TableBlock { table, empty }
    }
}

impl Render for TableBlock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.empty {
            return div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Nothing to show.")
                .into_any_element();
        }
        div()
            .h(px(360.))
            .child(DataTable::new(&self.table).stripe(true).bordered(true))
            .into_any_element()
    }
}

pub fn show_details(
    host: &Entity<ModalHost>,
    title: &str,
    rows: Vec<(String, String)>,
    cx: &mut App,
) {
    let content = cx.new(|_| DetailsBlock(rows)).into();
    let h = host.clone();
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content,
                buttons: vec![ModalButton {
                    label: "Close".into(),
                    kind: ButtonKind::Primary,
                    on_click: Rc::new(move |_, cx| h.update(cx, |m, cx| m.close(cx))),
                }],
                width: px(640.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

/// Opens a form; OK sends the edited object with `method`. The modal stays
/// open with the server's error if the call fails.
#[allow(clippy::too_many_arguments)]
pub fn open_form(
    env: &Env,
    title: &str,
    fields: Vec<Field>,
    base: Value,
    editing: bool,
    method: &'static str,
    done: &str,
    window: &mut Window,
    cx: &mut App,
) {
    open_form_with(
        env, title, fields, base, editing, method, done, None, None, window, cx,
    )
}

/// `open_form`, turning the values into the request with `prepare` first.
#[allow(clippy::too_many_arguments)]
pub fn open_form_with(
    env: &Env,
    title: &str,
    fields: Vec<Field>,
    base: Value,
    editing: bool,
    method: &'static str,
    done: &str,
    prepare: Option<crate::spec::PrepareFn>,
    ask: Option<crate::spec::ConfirmFn>,
    window: &mut Window,
    cx: &mut App,
) {
    let form = cx.new(|cx| {
        let mut f = FormView::new(fields, base, editing, window, cx);
        f.load_lookups(&env.client, &env.ctx, window, cx);
        f
    });
    let host = env.host.clone();
    let (h_cancel, env_ok, form_ok) = (host.clone(), env.clone(), form.clone());
    let done = done.to_string();
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content: form.into(),
                buttons: vec![
                    ModalButton {
                        label: "Cancel".into(),
                        kind: ButtonKind::Plain,
                        on_click: Rc::new(move |_, cx| h_cancel.update(cx, |m, cx| m.close(cx))),
                    },
                    ModalButton {
                        label: "OK".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |_, cx| {
                            let Some(value) = form_ok.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            match ask.and_then(|a| a(&env_ok.ctx, &value)) {
                                None => submit(&env_ok, method, value, prepare, done.clone(), cx),
                                Some(question) => {
                                    let (env2, done2) = (env_ok.clone(), done.clone());
                                    confirm(
                                        &env_ok.host,
                                        "Are you sure?",
                                        &question,
                                        "Continue",
                                        true,
                                        Rc::new(move |_, cx| {
                                            submit(
                                                &env2,
                                                method,
                                                value.clone(),
                                                prepare,
                                                done2.clone(),
                                                cx,
                                            )
                                        }),
                                        cx,
                                    );
                                }
                            }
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

fn submit(
    env: &Env,
    method: &'static str,
    value: Value,
    prepare: Option<crate::spec::PrepareFn>,
    done: String,
    cx: &mut App,
) {
    let env = env.clone();
    env.host.update(cx, |m, cx| m.set_busy(true, cx));
    let prepared = cx.background_executor().spawn(async move {
        match prepare {
            Some(f) => f(&value),
            None => Ok(value),
        }
    });
    cx.spawn(async move |cx| {
        let r = match prepared.await {
            Ok(value) => ops::call(&env.client, method, &value).await,
            Err(e) => Err(e),
        };
        cx.update(|cx| match r {
            Ok(_) => {
                env.host.update(cx, |m, cx| m.close(cx));
                toast(&env.host, done, ToastKind::Info, cx);
                (env.refresh)(cx);
            }
            Err(e) => env.host.update(cx, |m, cx| m.set_error(Some(e), cx)),
        });
    })
    .detach();
}
