//! A connected server: navigation on the left, the chosen screen on the right.
//! Opening a hub (or a layer 3 switch) pushes its pages; Back returns.

use super::ModalHost;
use super::actions::{Env, OpenFn};
use super::dashboard::Dashboard;
use super::page::PageView;
use crate::pages;
use crate::session::{ServerKind, Session};
use crate::spec::{Ctx, Page, Target, get_str};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Server,
    Hub(String),
    L3(String),
}

#[derive(Clone)]
enum Nav {
    Dashboard,
    Page(Box<Page>),
}

pub struct ServerView {
    pub session: Session,
    host: Entity<ModalHost>,
    stack: Vec<Scope>,
    nav: Vec<(&'static str, Nav)>,
    current: usize,
    content: Option<AnyView>,
}

/// The navigation entries for a scope.
pub fn nav_titles(session: &Session, scope: &Scope) -> Vec<&'static str> {
    nav_for(session, scope).into_iter().map(|n| n.0).collect()
}

fn nav_for(session: &Session, scope: &Scope) -> Vec<(&'static str, Nav)> {
    match scope {
        Scope::Server => {
            let mut v = vec![("Dashboard", Nav::Dashboard)];
            v.extend(
                pages::server_pages(session.kind, session.hub_admin().is_some(), &|c| {
                    session.caps.has(c)
                })
                .into_iter()
                .map(|(n, p)| (n, Nav::Page(Box::new(p)))),
            );
            v
        }
        Scope::Hub(_) => pages::hub_pages(session.kind, &|c| session.caps.has(c))
            .into_iter()
            .map(|(n, p)| (n, Nav::Page(Box::new(p))))
            .collect(),
        Scope::L3(_) => pages::l3_switch_pages()
            .into_iter()
            .map(|(n, p)| (n, Nav::Page(Box::new(p))))
            .collect(),
    }
}

impl ServerView {
    pub fn new(
        session: Session,
        host: Entity<ModalHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let root = match session.hub_admin() {
            Some(h) => Scope::Hub(h.to_string()),
            None => Scope::Server,
        };
        let mut v = ServerView {
            session,
            host,
            stack: vec![],
            nav: vec![],
            current: 0,
            content: None,
        };
        v.push(root, window, cx);
        v
    }

    fn scope(&self) -> &Scope {
        self.stack.last().unwrap_or(&Scope::Server)
    }

    fn push(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        self.nav = nav_for(&self.session, &scope);
        self.stack.push(scope);
        self.select(0, window, cx);
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stack.len() > 1 {
            let left = self.stack.pop();
            self.nav = nav_for(&self.session, self.scope());
            // Return to the list the hub/switch was opened from.
            let from = match left {
                Some(Scope::Hub(_)) => "Hubs",
                Some(Scope::L3(_)) => "Layer 3 switches",
                _ => "",
            };
            let ix = self.nav.iter().position(|n| n.0 == from).unwrap_or(0);
            self.select(ix, window, cx);
        }
    }

    fn env(&self, cx: &mut Context<Self>) -> Env {
        let ctx = match self.scope() {
            Scope::Server => Ctx::default(),
            Scope::Hub(h) | Scope::L3(h) => Ctx {
                hub: Some(h.clone()),
                ..Default::default()
            },
        };
        let ctx = Ctx {
            in_vm: self.session.caps.has("b_is_in_vm"),
            local: crate::checks::is_local(&self.session.profile.host),
            ..ctx
        };
        let weak = cx.weak_entity();
        let on_open: OpenFn = Rc::new(move |target, row, window, cx| {
            let scope = match target {
                Target::Hub => Scope::Hub(get_str(row, "HubName_str")),
                Target::L3Switch => Scope::L3(get_str(row, "Name_str")),
            };
            let _ = weak.update(cx, |v, cx| v.push(scope, window, cx));
        });
        Env {
            client: self.session.client.clone(),
            ctx,
            host: self.host.clone(),
            on_open,
            refresh: Rc::new(|_| {}),
        }
    }

    /// Opens the page titled `title` in the current scope, if there is one.
    pub fn show(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.nav.iter().position(|n| n.0 == title) {
            Some(ix) => {
                self.select(ix, window, cx);
                true
            }
            None => false,
        }
    }

    fn select(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, nav)) = self.nav.get(ix).cloned() else {
            return;
        };
        self.current = ix;
        let env = self.env(cx);
        self.content = Some(match nav {
            Nav::Dashboard => {
                let commands = if self.session.hub_admin().is_none() {
                    pages::server_commands()
                } else {
                    vec![]
                };
                let label = self.session.kind.label();
                // As in the official manager: only for a server administrator,
                // and not on a cluster, whose hubs are managed differently.
                let easy_setup = match self.session.kind {
                    _ if self.session.hub_admin().is_some() => None,
                    ServerKind::Standalone => Some(false),
                    ServerKind::Bridge => Some(true),
                    _ => None,
                };
                cx.new(|cx| Dashboard::new(env, label, commands, easy_setup, cx))
                    .into()
            }
            Nav::Page(p) => {
                let title = self.nav[ix].0;
                cx.new(|cx| {
                    let mut v = PageView::new(*p, env, window, cx);
                    v.nav_title = title;
                    v
                })
                .into()
            }
        });
        cx.notify();
    }
}

impl Render for ServerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let narrow = window.viewport_size().width < px(900.);
        let title = match self.scope() {
            Scope::Server => self.session.profile.name.clone(),
            Scope::Hub(h) => format!("Virtual hub: {h}"),
            Scope::L3(s) => format!("Layer 3 switch: {s}"),
        };
        let can_back = self.stack.len() > 1;

        let mut items = Vec::new();
        for (i, (name, _)) in self.nav.iter().enumerate() {
            let active = i == self.current;
            items.push(
                div()
                    .id(("nav", i))
                    .flex_none()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .text_sm()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(theme.list_active).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |d| d.hover(|d| d.bg(theme.accent)))
                    .text_color(theme.foreground)
                    .child(
                        h_flex()
                            .gap_2()
                            .children(
                                crate::art::page_icon(name).and_then(|a| super::art::icon(a, 16.)),
                            )
                            .child(*name),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.select(i, w, cx))),
            );
        }
        let back = can_back.then(|| {
            div()
                .id("back")
                .flex_none()
                .px_3()
                .py_1()
                .text_sm()
                .cursor_pointer()
                .text_color(theme.primary)
                .child("← Back")
                .on_click(cx.listener(|v, _, w, cx| v.back(w, cx)))
        });
        let heading = div()
            .flex_none()
            .px_3()
            .py_2()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .truncate()
            .child(title);

        let content = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .children(self.content.clone());
        if narrow {
            v_flex()
                .size_full()
                .child(
                    h_flex()
                        .id("nav-row")
                        .gap_1()
                        .p_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .overflow_x_scroll()
                        .children(back)
                        .children(items),
                )
                .child(content)
        } else {
            h_flex()
                .size_full()
                .child(
                    v_flex()
                        .id("nav-col")
                        .w(px(210.))
                        .flex_none()
                        .h_full()
                        .p_2()
                        .gap_1()
                        .border_r_1()
                        .border_color(theme.border)
                        .overflow_y_scroll()
                        .children(back)
                        .child(heading)
                        .children(items),
                )
                .child(content)
        }
    }
}
