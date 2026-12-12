//! The first screen after connecting: what the server is and how busy it is.

use super::actions::{self, Env};
use super::tool_button;
use crate::loadable::RefreshPolicy;
use crate::ops;
use crate::spec::{Action, get_bin, get_str, get_u64};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub struct Dashboard {
    env: Env,
    kind_label: &'static str,
    info: Option<Value>,
    status: Option<Value>,
    message: String,
    error: Option<String>,
    loading: bool,
    last: Option<Instant>,
    commands: Vec<Action>,
    /// `Some(is_bridge)` when Easy setup is offered.
    easy_setup: Option<bool>,
}

/// Uptime text from a `GetServerStatus` result.
pub fn uptime(status: &Value) -> String {
    let start = softether_api::Dt(get_str(status, "StartTime_dt")).to_datetime();
    let now = softether_api::Dt(get_str(status, "CurrentTime_dt")).to_datetime();
    match (start, now) {
        (Some(s), Some(n)) if n >= s => {
            crate::format::duration((n - s).to_std().unwrap_or_default())
        }
        _ => "—".into(),
    }
}

pub fn status_rows(s: &Value) -> Vec<(&'static str, String)> {
    let n = |k| crate::format::count(get_u64(s, k));
    let b = |k| crate::format::bytes(get_u64(s, k));
    vec![
        ("Uptime", uptime(s)),
        (
            "Sessions",
            format!(
                "{} ({} local, {} remote)",
                n("NumSessionsTotal_u32"),
                n("NumSessionsLocal_u32"),
                n("NumSessionsRemote_u32")
            ),
        ),
        (
            "TCP connections",
            format!(
                "{} ({} local, {} remote)",
                n("NumTcpConnections_u32"),
                n("NumTcpConnectionsLocal_u32"),
                n("NumTcpConnectionsRemote_u32")
            ),
        ),
        (
            "Virtual hubs",
            format!(
                "{} ({} standalone, {} static, {} dynamic)",
                n("NumHubTotal_u32"),
                n("NumHubStandalone_u32"),
                n("NumHubStatic_u32"),
                n("NumHubDynamic_u32")
            ),
        ),
        ("Users", n("NumUsers_u32")),
        ("Groups", n("NumGroups_u32")),
        ("MAC address tables", n("NumMacTables_u32")),
        ("IP address tables", n("NumIpTables_u32")),
        (
            "Received",
            format!(
                "{} unicast, {} broadcast",
                b("Recv.UnicastBytes_u64"),
                b("Recv.BroadcastBytes_u64")
            ),
        ),
        (
            "Sent",
            format!(
                "{} unicast, {} broadcast",
                b("Send.UnicastBytes_u64"),
                b("Send.BroadcastBytes_u64")
            ),
        ),
        (
            "Memory",
            format!("{} used of {}", b("UsedMemory_u64"), b("TotalMemory_u64")),
        ),
        (
            "Physical memory",
            format!("{} used of {}", b("UsedPhys_u64"), b("TotalPhys_u64")),
        ),
    ]
}

pub fn info_rows(i: &Value, kind: &str) -> Vec<(&'static str, String)> {
    let s = |k| get_str(i, k);
    vec![
        ("Product", s("ServerProductName_str")),
        ("Version", s("ServerVersionString_str")),
        ("Build", s("ServerBuildInfoString_str")),
        ("Server type", kind.to_string()),
        ("Host name", s("ServerHostName_str")),
        (
            "Operating system",
            format!("{} {}", s("OsProductName_str"), s("OsVersion_str"))
                .trim()
                .to_string(),
        ),
        (
            "Kernel",
            format!("{} {}", s("KernelName_str"), s("KernelVersion_str"))
                .trim()
                .to_string(),
        ),
    ]
}

impl Dashboard {
    pub fn new(
        env: Env,
        kind_label: &'static str,
        commands: Vec<Action>,
        easy_setup: Option<bool>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut d = Dashboard {
            env,
            kind_label,
            info: None,
            status: None,
            message: String::new(),
            error: None,
            loading: false,
            last: None,
            commands,
            easy_setup,
        };
        let weak = cx.weak_entity();
        d.env.refresh = std::rc::Rc::new(move |cx| {
            let _ = weak.update(cx, |d, cx| d.reload(cx));
        });
        d.reload(cx);
        cx.spawn(async move |this, cx| {
            let policy = RefreshPolicy::default();
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(()) = this.update(cx, |d, cx| {
                    if policy.should_refresh(
                        d.last.unwrap_or(Instant::now() - Duration::from_secs(3600)),
                        Instant::now(),
                        true,
                        d.loading,
                    ) {
                        d.reload(cx);
                    }
                }) else {
                    return;
                };
            }
        })
        .detach();
        d
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        let client = self.env.client.clone();
        let need_info = self.info.is_none();
        cx.spawn(async move |this, cx| {
            let info = if need_info {
                Some(ops::call(&client, "GetServerInfo", &json!({})).await)
            } else {
                None
            };
            let status = ops::call(&client, "GetServerStatus", &json!({})).await;
            let msg = ops::call(&client, "GetAdminMsg", &json!({})).await;
            let _ = this.update(cx, |d, cx| {
                d.loading = false;
                d.last = Some(Instant::now());
                d.error = None;
                if let Some(i) = info {
                    match i {
                        Ok(v) => d.info = Some(v),
                        Err(e) => d.error = Some(e),
                    }
                }
                match status {
                    Ok(v) => d.status = Some(v),
                    Err(e) => d.error = Some(e),
                }
                if let Ok(m) = msg {
                    d.message = String::from_utf8_lossy(&get_bin(&m, "Msg_bin"))
                        .trim()
                        .to_string();
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn card(title: &'static str, rows: Vec<(&'static str, String)>, cx: &App) -> Div {
    let theme = cx.theme();
    let mut c = v_flex()
        .gap_1()
        .p_4()
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .min_w(px(320.))
        .flex_1()
        .flex_basis(px(360.))
        .overflow_hidden()
        .child(
            div()
                .pb_2()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground)
                .child(title),
        );
    for (k, v) in rows {
        c = c.child(
            h_flex()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(k),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(theme.foreground)
                        .child(v),
                ),
        );
    }
    c
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut bar = h_flex().gap_2().flex_wrap();
        if let Some(bridge) = self.easy_setup {
            bar = bar.child(tool_button("easy-setup", "Easy setup…", true).on_click(
                cx.listener(move |d, _, w, cx| super::setup::open(&d.env, bridge, w, cx)),
            ));
        }
        for (i, a) in self.commands.iter().enumerate() {
            let a2 = a.clone();
            bar = bar.child(
                tool_button(("cmd", i), a.label(), true).on_click(cx.listener(
                    move |d, _, w, cx| {
                        actions::run(&a2, &Value::Null, &d.env, w, cx);
                    },
                )),
            );
        }
        let mut col = v_flex()
            .id("dashboard")
            .size_full()
            .overflow_y_scroll()
            .gap_4()
            .p_4()
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .children(super::art::icon(crate::art::Art::VpnServer, 32.))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child("Server status"),
                    )
                    .child(div().flex_1())
                    .child(
                        tool_button("dash-refresh", "Refresh", !self.loading)
                            .on_click(cx.listener(|d, _, _, cx| d.reload(cx))),
                    ),
            );
        if !self.commands.is_empty() || self.easy_setup.is_some() {
            col = col.child(bar);
        }
        if let Some(e) = &self.error {
            col = col.child(div().text_sm().text_color(theme.danger).child(e.clone()));
        }
        if !self.message.is_empty() {
            col = col.child(
                div()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.muted)
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(self.message.clone()),
            );
        }
        let mut cards = h_flex().gap_4().flex_wrap().items_start();
        if let Some(i) = &self.info {
            cards = cards.child(card("Server", info_rows(i, self.kind_label), cx));
        }
        if let Some(s) = &self.status {
            cards = cards.child(card("Activity", status_rows(s), cx));
        }
        col.child(cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[std::prelude::v1::test]
    fn uptime_from_status() {
        let s = json!({"StartTime_dt": "2026-12-10T00:00:00.000Z", "CurrentTime_dt": "2026-12-12T01:02:03.000Z"});
        assert_eq!(
            uptime(&s),
            crate::format::duration(Duration::from_secs(2 * 86400 + 3723))
        );
        assert_eq!(uptime(&json!({})), "—");
    }

    #[std::prelude::v1::test]
    fn status_rows_render() {
        let s = json!({"NumSessionsTotal_u32": 3, "NumSessionsLocal_u32": 2, "NumSessionsRemote_u32": 1});
        let r = status_rows(&s);
        assert_eq!(r[1], ("Sessions", "3 (2 local, 1 remote)".to_string()));
    }
}
