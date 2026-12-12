//! The gpui interface. Screens are drawn from the specs in `pages.rs`.

pub mod actions;
pub mod app;
pub mod art;
pub mod certgen;
pub mod dashboard;
pub mod files;
pub mod form;
pub mod page;
pub mod server;
pub mod setup;
pub mod smartcard;
pub mod table;

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Danger,
    Plain,
}

#[derive(Clone)]
pub struct ModalButton {
    pub label: SharedString,
    pub kind: ButtonKind,
    pub on_click: Callback,
}

/// One modal: a title, any view as content, and a row of buttons.
pub struct Modal {
    pub title: SharedString,
    pub content: AnyView,
    pub buttons: Vec<ModalButton>,
    pub width: Pixels,
    /// Shown above the buttons, in red (e.g. the server refused the change).
    pub error: Option<SharedString>,
    pub busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Error,
}

/// Modals (a stack, the top one is shown) and short messages, drawn on top
/// of the whole window by the app.
#[derive(Default)]
pub struct ModalHost {
    pub stack: Vec<Modal>,
    pub toasts: Vec<(u64, SharedString, ToastKind, Instant)>,
    next_toast: u64,
}

pub const TOAST_TIME: Duration = Duration::from_secs(6);

impl ModalHost {
    pub fn open(&mut self, m: Modal, cx: &mut Context<Self>) {
        self.stack.push(m);
        cx.notify();
    }
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.stack.pop();
        cx.notify();
    }
    pub fn set_error(&mut self, e: Option<String>, cx: &mut Context<Self>) {
        if let Some(m) = self.stack.last_mut() {
            m.error = e.map(Into::into);
            m.busy = false;
        }
        cx.notify();
    }
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        if let Some(m) = self.stack.last_mut() {
            m.busy = busy;
            if busy {
                m.error = None;
            }
        }
        cx.notify();
    }
    pub fn toast(
        &mut self,
        text: impl Into<SharedString>,
        kind: ToastKind,
        cx: &mut Context<Self>,
    ) {
        self.next_toast += 1;
        let id = self.next_toast;
        self.toasts.push((id, text.into(), kind, Instant::now()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_TIME).await;
            let _ = this.update(cx, |h, cx| {
                h.toasts.retain(|t| t.0 != id);
                cx.notify();
            });
        })
        .detach();
    }
}

/// A view that is just text (messages in modals).
pub struct TextBlock(pub Vec<SharedString>);

impl Render for TextBlock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut c = v_flex().gap_2().text_sm().text_color(cx.theme().foreground);
        for p in &self.0 {
            c = c.child(div().child(p.clone()));
        }
        c
    }
}

/// Label/value pairs (details of a session, a connection, a status…).
pub struct DetailsBlock(pub Vec<(String, String)>);

impl Render for DetailsBlock {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut c = v_flex().gap_1().text_sm();
        for (k, v) in &self.0 {
            c = c.child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(px(240.))
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .child(k.clone()),
                    )
                    .child(div().flex_1().text_color(theme.foreground).child(v.clone())),
            );
        }
        div()
            .id("details")
            .max_h(px(520.))
            .overflow_y_scroll()
            .child(c)
    }
}

/// Opens a message modal with one OK button.
pub fn alert(host: &Entity<ModalHost>, title: &str, text: &str, cx: &mut App) {
    let content = cx.new(|_| TextBlock(vec![text.to_string().into()])).into();
    let h = host.clone();
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content,
                buttons: vec![ModalButton {
                    label: "OK".into(),
                    kind: ButtonKind::Primary,
                    on_click: Rc::new(move |_, cx| h.update(cx, |m, cx| m.close(cx))),
                }],
                width: px(440.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

/// Opens a Yes/Cancel modal; `on_yes` runs after it closes.
pub fn confirm(
    host: &Entity<ModalHost>,
    title: &str,
    text: &str,
    yes: &str,
    danger: bool,
    on_yes: Callback,
    cx: &mut App,
) {
    let content = cx.new(|_| TextBlock(vec![text.to_string().into()])).into();
    let (h1, h2) = (host.clone(), host.clone());
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: title.to_string().into(),
                content,
                buttons: vec![
                    ModalButton {
                        label: "Cancel".into(),
                        kind: ButtonKind::Plain,
                        on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                    },
                    ModalButton {
                        label: yes.to_string().into(),
                        kind: if danger {
                            ButtonKind::Danger
                        } else {
                            ButtonKind::Primary
                        },
                        on_click: Rc::new(move |w, cx| {
                            h2.update(cx, |m, cx| m.close(cx));
                            on_yes(w, cx);
                        }),
                    },
                ],
                width: px(440.),
                error: None,
                busy: false,
            },
            cx,
        )
    });
}

pub fn toast(
    host: &Entity<ModalHost>,
    text: impl Into<SharedString>,
    kind: ToastKind,
    cx: &mut App,
) {
    let text = text.into();
    host.update(cx, |h, cx| h.toast(text, kind, cx));
}

/// Draws the modal stack's top and the toasts as an overlay layer.
pub fn render_overlay(host: &Entity<ModalHost>, cx: &mut App) -> Option<AnyElement> {
    let h = host.read(cx);
    if h.stack.is_empty() && h.toasts.is_empty() {
        return None;
    }
    let theme = cx.theme().clone();
    let mut layer = div().absolute().top_0().left_0().size_full();
    if let Some(m) = h.stack.last() {
        let mut buttons = h_flex().gap_2().justify_end();
        for (i, b) in m.buttons.iter().enumerate() {
            let cb = b.on_click.clone();
            let mut btn = Button::new(("modal-btn", i))
                .label(b.label.clone())
                .disabled(m.busy)
                .on_click(move |_, w, cx| cb(w, cx));
            btn = match b.kind {
                ButtonKind::Primary => btn.primary(),
                ButtonKind::Danger => btn.danger(),
                ButtonKind::Plain => btn,
            };
            buttons = buttons.child(btn);
        }
        let card = v_flex()
            .id("modal-card")
            .occlude()
            .w(m.width)
            .max_w(relative(0.95))
            .max_h(relative(0.9))
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded_lg()
            .shadow_lg()
            .p_5()
            .gap_4()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(m.title.clone()),
            )
            .child(
                div()
                    .id("modal-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(m.content.clone()),
            )
            .children(
                m.error
                    .clone()
                    .map(|e| div().text_sm().text_color(theme.danger).child(e)),
            )
            .children(m.busy.then(|| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Working…")
            }))
            .child(buttons);
        layer = layer.child(
            div()
                .id("modal-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(hsla(0., 0., 0., 0.45))
                .flex()
                .items_center()
                .justify_center()
                .child(card),
        );
    }
    if !h.toasts.is_empty() {
        let mut col = v_flex().absolute().bottom_4().right_4().gap_2().w(px(360.));
        for (id, text, kind, _) in &h.toasts {
            let host = host.clone();
            let id = *id;
            col = col.child(
                div()
                    .id(("toast", id as usize))
                    .occlude()
                    .p_3()
                    .rounded_md()
                    .shadow_md()
                    .border_1()
                    .border_color(if *kind == ToastKind::Error {
                        theme.danger
                    } else {
                        theme.border
                    })
                    .bg(theme.popover)
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(text.clone())
                    .on_click(move |_, _, cx| {
                        host.update(cx, |h, cx| {
                            h.toasts.retain(|t| t.0 != id);
                            cx.notify();
                        })
                    }),
            );
        }
        layer = layer.child(col);
    }
    Some(layer.into_any_element())
}

/// A small toolbar button.
pub fn tool_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Button {
    Button::new(id).label(label).compact().disabled(!enabled)
}
