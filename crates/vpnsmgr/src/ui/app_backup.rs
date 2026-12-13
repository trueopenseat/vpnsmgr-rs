//! Export and import of the saved servers with their passwords
//! (`backup`), from the sidebar.

use super::{AppView, FormView};
use crate::backup;
use crate::spec::{Field, get_str};
use crate::ui::{ButtonKind, Modal, ModalButton, ToastKind, alert, confirm, toast};
use gpui_kit::*;
use serde_json::json;
use std::rc::Rc;

impl AppView {
    pub(super) fn export_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.profiles.servers.is_empty() {
            return alert(
                &self.host,
                "Export servers",
                "There are no servers to export.",
                cx,
            );
        }
        let fields = vec![
            Field::password("password", "File password").help(
                "Protects the file, which holds every server's password. There is no way to \
                 read the file if you forget it. Leave empty to save it unprotected.",
            ),
            Field::password("repeat", "Repeat the file password"),
        ];
        let form = cx.new(|cx| FormView::new(fields, json!({}), false, window, cx));
        let (h1, h2, f2) = (self.host.clone(), self.host.clone(), form.clone());
        let weak = cx.weak_entity();
        self.host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: "Export servers".into(),
                    content: form.into(),
                    buttons: vec![
                        ModalButton {
                            label: "Cancel".into(),
                            kind: ButtonKind::Plain,
                            on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                        },
                        ModalButton {
                            label: "Export…".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |_, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                let password = get_str(&v, "password");
                                if password != get_str(&v, "repeat") {
                                    return h2.update(cx, |m, cx| {
                                        m.set_error(
                                            Some("The two passwords are not the same.".into()),
                                            cx,
                                        )
                                    });
                                }
                                h2.update(cx, |m, cx| m.close(cx));
                                let weak = weak.clone();
                                if !password.is_empty() {
                                    let _ = weak
                                        .update(cx, |app, cx| app.write_export(Some(password), cx));
                                    return;
                                }
                                let host = h2.clone();
                                confirm(
                                    &host,
                                    "Save without a password?",
                                    "The file will hold every server's password in plain text. \
                                     Anyone who gets the file, or the cloud storage it is kept \
                                     in, can read them.",
                                    "Save unprotected",
                                    true,
                                    Rc::new(move |_, cx| {
                                        let _ =
                                            weak.update(cx, |app, cx| app.write_export(None, cx));
                                    }),
                                    cx,
                                );
                            }),
                        },
                    ],
                    width: px(520.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    fn write_export(&mut self, password: Option<String>, cx: &mut Context<Self>) {
        let entries = backup::entries(&self.profiles.servers, self.store.as_ref());
        let host = self.host.clone();
        // Stretching the password takes a moment.
        let task = cx
            .background_executor()
            .spawn(async move { backup::encode(&entries, password.as_deref()) });
        cx.spawn(async move |_, cx| {
            let data = match task.await {
                Ok(d) => d,
                Err(e) => {
                    cx.update(|cx| {
                        toast(
                            &host,
                            format!("Couldn't write the file: {e}"),
                            ToastKind::Error,
                            cx,
                        )
                    });
                    return;
                }
            };
            let dir = super::super::files::downloads_dir();
            let msg =
                match super::super::files::save(cx, &dir, &backup::file_name_now(), &data).await {
                    Ok(None) => return,
                    Ok(Some(p)) => (format!("Saved {}", p.display()), ToastKind::Info),
                    Err(e) => (e, ToastKind::Error),
                };
            cx.update(|cx| toast(&host, msg.0, msg.1, cx));
        })
        .detach();
    }

    pub(super) fn import_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match rx.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => None,
                _ => {
                    let _ = this.update(cx, |app, cx| {
                        alert(
                            &app.host,
                            "Import servers",
                            "No file chooser is available on this desktop (on Linux, install \
                             xdg-desktop-portal).",
                            cx,
                        )
                    });
                    None
                }
            };
            let Some(path) = path else { return };
            let _ = this.update_in(cx, |app, window, cx| match std::fs::read(&path) {
                Ok(data) => app.import_data(data, window, cx),
                Err(e) => alert(
                    &app.host,
                    "Import servers",
                    &format!("Couldn't read {}: {e}", path.display()),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn import_data(&mut self, data: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        if !backup::is_encrypted(&data) {
            match backup::decode(&data, None) {
                Ok(entries) => self.import_entries(entries, cx),
                Err(e) => alert(&self.host, "Import servers", &e.to_string(), cx),
            }
            return;
        }
        let fields = vec![Field::password("password", "File password").required()];
        let form = cx.new(|cx| FormView::new(fields, json!({}), false, window, cx));
        let (h1, h2, f2) = (self.host.clone(), self.host.clone(), form.clone());
        let weak = cx.weak_entity();
        let data = Rc::new(data);
        self.host.update(cx, |m, cx| {
            m.open(
                Modal {
                    title: "Import servers".into(),
                    content: form.into(),
                    buttons: vec![
                        ModalButton {
                            label: "Cancel".into(),
                            kind: ButtonKind::Plain,
                            on_click: Rc::new(move |_, cx| h1.update(cx, |m, cx| m.close(cx))),
                        },
                        ModalButton {
                            label: "Import".into(),
                            kind: ButtonKind::Primary,
                            on_click: Rc::new(move |_, cx| {
                                let Some(v) = f2.update(cx, |f, cx| f.submit(cx)) else {
                                    return;
                                };
                                let password = get_str(&v, "password");
                                match backup::decode(&data, Some(&password)) {
                                    Ok(entries) => {
                                        h2.update(cx, |m, cx| m.close(cx));
                                        let _ = weak
                                            .update(cx, |app, cx| app.import_entries(entries, cx));
                                    }
                                    Err(e) => {
                                        h2.update(cx, |m, cx| m.set_error(Some(e.to_string()), cx))
                                    }
                                }
                            }),
                        },
                    ],
                    width: px(460.),
                    error: None,
                    busy: false,
                },
                cx,
            )
        });
    }

    fn import_entries(&mut self, entries: Vec<backup::Entry>, cx: &mut Context<Self>) {
        let r = backup::import(&mut self.profiles, entries, self.store.as_ref());
        if self.selected.is_none() {
            self.selected = self.profiles.servers.first().map(|p| p.id);
        }
        self.save_profiles(cx);
        let kind = if r.warnings.is_empty() {
            ToastKind::Info
        } else {
            ToastKind::Error
        };
        toast(&self.host, r.message(), kind, cx);
        cx.notify();
    }
}
