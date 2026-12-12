#![cfg_attr(windows, windows_subsystem = "windows")]

use gpui_kit::*;
use std::sync::Arc;
use vpnsmgr::config::Profiles;
use vpnsmgr::runtime::Runtime;
use vpnsmgr::secrets::KeyringStore;
use vpnsmgr::ui::app::AppView;

fn main() {
    let rt = Runtime::new().expect("start the network runtime");
    let handle = rt.handle();
    let path = Profiles::default_path();
    let profiles = Profiles::load(&path).unwrap_or_else(|e| {
        eprintln!("vpnsmgr: couldn't read {}: {e}", path.display());
        Profiles::default()
    });
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("SoftEther VPN Server Manager".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(780.)),
                    cx,
                ))),
                window_min_size: Some(size(px(480.), px(360.))),
                app_id: Some("org.trueopenseat.vpnsmgr".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |_, cx| {
                cx.new(|cx| AppView::new(profiles, path, Arc::new(KeyringStore), handle, cx))
            })
            .detach_and_log_err(cx);
        });
    drop(rt);
}
