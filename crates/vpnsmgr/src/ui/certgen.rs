//! The "Create new certificate" dialog: generates a certificate and key, then
//! asks where to save them.

use super::form::FormView;
use super::{ButtonKind, Modal, ModalButton, ModalHost, ToastKind, toast};
use crate::certgen::{self, Generated};
use crate::spec::{get_str, get_u64};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// `module` and `remember` are for the "write to a smart card" format.
pub fn open(
    host: &Entity<ModalHost>,
    module: String,
    remember: super::smartcard::RememberFn,
    window: &mut Window,
    cx: &mut App,
) {
    let form =
        cx.new(|cx| FormView::new(certgen::fields(), certgen::defaults(), false, window, cx));
    let (h_cancel, h_ok, form_ok) = (host.clone(), host.clone(), form.clone());
    host.update(cx, |m, cx| {
        m.open(
            Modal {
                title: "Create new certificate".into(),
                content: form.into(),
                buttons: vec![
                    ModalButton {
                        label: "Cancel".into(),
                        kind: ButtonKind::Plain,
                        on_click: Rc::new(move |_, cx| h_cancel.update(cx, |m, cx| m.close(cx))),
                    },
                    ModalButton {
                        label: "Create and save…".into(),
                        kind: ButtonKind::Primary,
                        on_click: Rc::new(move |window, cx| {
                            let Some(v) = form_ok.update(cx, |f, cx| f.submit(cx)) else {
                                return;
                            };
                            if get_u64(&v, "format") == 2 {
                                to_card(&h_ok, v, &module, remember.clone(), window, cx);
                            } else {
                                create(&h_ok, v, cx);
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

fn create(host: &Entity<ModalHost>, v: serde_json::Value, cx: &mut App) {
    let req = match certgen::request(&v) {
        Ok(r) => r,
        Err(e) => return host.update(cx, |m, cx| m.set_error(Some(e), cx)),
    };
    let p12 = get_u64(&v, "format") == 1;
    let password = get_str(&v, "p12_password");
    if p12 && password.is_empty() {
        return host.update(cx, |m, cx| {
            m.set_error(Some("Enter a password for the PKCS#12 file.".into()), cx)
        });
    }
    let host = host.clone();
    host.update(cx, |m, cx| m.set_busy(true, cx));
    let name = file_stem(&req.common_name);
    let task = cx
        .background_executor()
        .spawn(async move { certgen::generate(&req) });
    cx.spawn(async move |cx| {
        let generated = task.await;
        let g = match generated {
            Ok(g) => g,
            Err(e) => {
                cx.update(|cx| {
                    host.update(cx, |m, cx| {
                        m.set_busy(false, cx);
                        m.set_error(Some(e), cx);
                    })
                });
                return;
            }
        };
        let files: Vec<(String, Vec<u8>)> = if p12 {
            match g.pkcs12(&password, &name) {
                Ok(b) => vec![(format!("{name}.p12"), b)],
                Err(e) => {
                    cx.update(|cx| {
                        host.update(cx, |m, cx| {
                            m.set_busy(false, cx);
                            m.set_error(Some(e), cx);
                        })
                    });
                    return;
                }
            }
        } else {
            pem_files(&g, &name)
        };
        let mut saved = Vec::new();
        let mut dir = default_dir();
        for (file, data) in files {
            match super::files::save(cx, &dir, &file, &data).await {
                Ok(Some(path)) => {
                    dir = path.parent().map(Path::to_path_buf).unwrap_or(dir);
                    saved.push(path);
                }
                Ok(None) => break,
                Err(e) => {
                    cx.update(|cx| {
                        host.update(cx, |m, cx| {
                            m.set_busy(false, cx);
                            m.set_error(Some(e), cx);
                        })
                    });
                    return;
                }
            }
        }
        cx.update(|cx| {
            host.update(cx, |m, cx| m.set_busy(false, cx));
            if saved.is_empty() {
                return;
            }
            host.update(cx, |m, cx| m.close(cx));
            let list: Vec<_> = saved.iter().map(|p| p.display().to_string()).collect();
            toast(
                &host,
                format!("Saved {}", list.join(", ")),
                ToastKind::Info,
                cx,
            );
        });
    })
    .detach();
}

/// Generates the certificate, asks for a card, and writes both parts there
/// under one name, as the official tool's "write to a smart card" does.
fn to_card(
    host: &Entity<ModalHost>,
    v: serde_json::Value,
    module: &str,
    remember: super::smartcard::RememberFn,
    window: &mut Window,
    cx: &mut App,
) {
    let req = match certgen::request(&v) {
        Ok(r) => r,
        Err(e) => return host.update(cx, |m, cx| m.set_error(Some(e), cx)),
    };
    let name = match get_str(&v, "card_name").trim() {
        "" => req.common_name.clone(),
        n => n.to_string(),
    };
    let h = host.clone();
    let then: super::smartcard::ChosenFn = Rc::new(move |card, _, cx| {
        let (host, name, req) = (h.clone(), name.clone(), req.clone());
        host.update(cx, |m, cx| m.set_busy(true, cx));
        let task = super::smartcard::with_card(
            &card,
            move |s| {
                let g = certgen::generate(&req)?;
                crate::smartcard::write_cert(s, &name, &g.cert_der)?;
                crate::smartcard::write_key(s, &name, &g.key_pkcs8_der)?;
                Ok(name)
            },
            cx,
        );
        let label = card.label.clone();
        cx.spawn(async move |cx| {
            let r = task.await;
            cx.update(|cx| {
                host.update(cx, |m, cx| m.set_busy(false, cx));
                match r {
                    Ok(name) => {
                        host.update(cx, |m, cx| m.close(cx));
                        toast(
                            &host,
                            format!("Wrote the certificate and key \"{name}\" to {label}."),
                            ToastKind::Info,
                            cx,
                        );
                    }
                    Err(e) => host.update(cx, |m, cx| m.set_error(Some(e), cx)),
                }
            });
        })
        .detach();
    });
    super::smartcard::choose_card(host, module, remember, then, window, cx);
}

fn pem_files(g: &Generated, name: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (format!("{name}.cer"), g.cert_pem().into_bytes()),
        (format!("{name}.key"), g.key_pem().into_bytes()),
    ]
}

fn default_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(|d| d.to_path_buf()))
        .unwrap_or_else(super::files::downloads_dir)
}

/// A file name from the common name: letters, digits, `-`, `_` and `.`.
pub fn file_stem(cn: &str) -> String {
    let s: String = cn
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('.').to_string();
    if s.is_empty() {
        "certificate".into()
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[std::prelude::v1::test]
    fn file_names_from_common_names() {
        assert_eq!(file_stem("vpn.example.com"), "vpn.example.com");
        assert_eq!(file_stem("Alice Smith/IT"), "Alice_Smith_IT");
        assert_eq!(file_stem(".."), "certificate");
    }
}
