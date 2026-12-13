//! The Easy setup dialog: a form, a review of the calls it will make, then
//! the calls in order. On success the configured hub opens.

use super::actions::Env;
use super::form::FormView;
use super::{ButtonKind, Modal, ModalButton, TextBlock, ToastKind, toast};
use crate::ops;
use crate::setup::{self, Step};
use crate::spec::Target;
use gpui_kit::*;
use serde_json::{Value, json};
use std::rc::Rc;

pub fn open(env: &Env, bridge: bool, window: &mut Window, cx: &mut App) {
    let form = cx.new(|cx| {
        let mut f = FormView::new(
            setup::fields(bridge),
            setup::defaults(bridge),
            false,
            window,
            cx,
        );
        f.load_lookups(&env.client, &env.ctx, window, cx);
        f
    });
    let (h_cancel, env_ok, form_ok) = (env.host.clone(), env.clone(), form.clone());
    env.host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: "Easy setup".into(),
                content: super::art::with_picture(crate::art::Art::ServerFigure, form.into(), cx),
                buttons: vec![
                    ModalButton {
                        label: "Cancel".into(),
                        kind: ButtonKind::Plain,
                        on_click: Rc::new(move |_, cx| h_cancel.update(cx, |m, cx| m.close(cx))),
                    },
                    ModalButton {
                        label: "Review…".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |_, cx| {
                            let Some(v) = form_ok.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            review(&env_ok, v, bridge, cx);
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

/// Reads the current hubs, builds the plan and shows it for confirmation.
fn review(env: &Env, v: Value, bridge: bool, cx: &mut App) {
    let env = env.clone();
    env.host.update(cx, |m, cx| m.set_busy(true, cx));
    cx.spawn(async move |cx| {
        let hubs = ops::call(&env.client, "EnumHub", &json!({}))
            .await
            .map(|r| {
                ops::rows(&r, "HubList")
                    .iter()
                    .map(|h| crate::spec::get_str(h, "HubName_str"))
                    .collect::<Vec<_>>()
            });
        cx.update(|cx| {
            env.host.update(cx, |m, cx| m.set_busy(false, cx));
            match hubs.and_then(|h| setup::plan(&v, &h, bridge)) {
                Ok(steps) => confirm_plan(&env, steps, setup::hub_of(&v, bridge), cx),
                Err(e) => env.host.update(cx, |m, cx| m.set_error(Some(e), cx)),
            }
        });
    })
    .detach();
}

fn confirm_plan(env: &Env, steps: Vec<Step>, hub: String, cx: &mut App) {
    let deletes = steps.iter().any(|s| s.method == "DeleteHub");
    let mut lines: Vec<SharedString> = vec!["These changes will be made, in this order:".into()];
    lines.extend(steps.iter().map(|s| format!("•  {}", s.label).into()));
    let content = cx.new(|_| TextBlock(lines)).into();
    let (h_back, env_ok) = (env.host.clone(), env.clone());
    let steps = Rc::new(steps);
    env.host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: "Review easy setup".into(),
                content,
                buttons: vec![
                    ModalButton {
                        label: "Back".into(),
                        kind: ButtonKind::Plain,
                        on_click: Rc::new(move |_, cx| h_back.update(cx, |m, cx| m.close(cx))),
                    },
                    ModalButton {
                        label: "Apply".into(),
                        kind: if deletes {
                            ButtonKind::Danger
                        } else {
                            ButtonKind::Primary
                        },
                        on_click: Rc::new(move |window, cx| {
                            apply(&env_ok, steps.clone(), hub.clone(), window, cx)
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

fn apply(env: &Env, steps: Rc<Vec<Step>>, hub: String, window: &mut Window, cx: &mut App) {
    let env = env.clone();
    let steps: Vec<Step> = (*steps).clone();
    let window_handle = window.window_handle();
    env.host.update(cx, |m, cx| m.set_busy(true, cx));
    cx.spawn(async move |cx| {
        let mut failed = None;
        for (i, s) in steps.iter().enumerate() {
            if let Err(e) = ops::call(&env.client, s.method, &s.params).await {
                failed = Some(format!(
                    "{} failed: {e}{}",
                    s.label,
                    if i > 0 {
                        format!(" The {i} step(s) before it were applied.")
                    } else {
                        String::new()
                    }
                ));
                break;
            }
        }
        let _ = cx.update_window(window_handle, |_, window, cx| match failed {
            Some(e) => {
                env.host.update(cx, |m, cx| {
                    m.set_busy(false, cx);
                    m.set_error(Some(e), cx);
                });
                (env.refresh)(cx);
            }
            None => {
                env.host.update(cx, |m, cx| {
                    m.close(cx);
                    m.close(cx);
                });
                toast(&env.host, "Easy setup finished", ToastKind::Info, cx);
                (env.refresh)(cx);
                (env.on_open)(Target::Hub, &json!({ "HubName_str": hub }), window, cx);
            }
        });
    })
    .detach();
}
