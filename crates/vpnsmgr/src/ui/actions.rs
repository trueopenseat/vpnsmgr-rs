//! Runs a `spec::Action`: forms, edits, deletes, calls, details, downloads.

use super::form::FormView;
use super::{ButtonKind, DetailsBlock, Modal, ModalButton, ModalHost, ToastKind, confirm, toast};
use crate::ops;
use crate::spec::{Action, Ctx, Field, Target};
use gpui_kit::*;
use serde_json::Value;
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
            open_form(
                env,
                form.title,
                form.fields.clone(),
                base,
                false,
                method,
                &format!("{label}: done"),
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
                        open_form(&env, title, fields, obj, true, set, "Saved", window, cx)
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
                let dir = directories::UserDirs::new()
                    .and_then(|u| u.download_dir().map(|d| d.to_path_buf()))
                    .unwrap_or_else(std::env::temp_dir);
                let rx = cx.update(|cx| cx.prompt_for_new_path(&dir, Some(&name)));
                let Ok(Ok(Some(path))) = rx.await else { return };
                let msg = match std::fs::write(&path, &data) {
                    Ok(()) => (format!("Saved {}", path.display()), ToastKind::Info),
                    Err(e) => (
                        format!("Couldn't save {}: {e}", path.display()),
                        ToastKind::Error,
                    ),
                };
                cx.update(|cx| toast(&env.host, msg.0, msg.1, cx));
            })
            .detach();
        }
        Action::Open { target, .. } => (env.on_open)(*target, row, window, cx),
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
    let form = cx.new(|cx| FormView::new(fields, base, editing, window, cx));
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
                            submit(&env_ok, method, value, done.clone(), cx);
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

fn submit(env: &Env, method: &'static str, value: Value, done: String, cx: &mut App) {
    let env = env.clone();
    env.host.update(cx, |m, cx| m.set_busy(true, cx));
    cx.spawn(async move |cx| {
        let r = ops::call(&env.client, method, &value).await;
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
