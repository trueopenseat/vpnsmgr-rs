//! The Android app's screen model, through `Manager` as Kotlin calls it,
//! against a real SoftEther VPN Server: add and trust the server, the
//! dashboard, a hub with a user, an access list rule, settings, a download,
//! Easy setup and the certificate tool.
//!
//! `VPNSMGR_LIVE_PASSWORD=<password> cargo test -p vpnsmgr-mobile --test live_mobile -- --ignored --nocapture`

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use vpnsmgr_mobile::view::*;
use vpnsmgr_mobile::{Manager, SecretStorage};

const HUB: &str = "LIVEMOBILE";
const SETUP_HUB: &str = "LIVEMOBILESETUP";

#[derive(Default)]
struct Store(Mutex<HashMap<String, String>>);

impl SecretStorage for Store {
    fn get(&self, id: String) -> Option<String> {
        self.0.lock().unwrap().get(&id).cloned()
    }
    fn set(&self, id: String, password: String) -> bool {
        self.0.lock().unwrap().insert(id, password);
        true
    }
    fn delete(&self, id: String) {
        self.0.lock().unwrap().remove(&id);
    }
}

fn values(form: &FormView, set: &[(&str, &str)]) -> Vec<InputValue> {
    form.fields
        .iter()
        .map(|f| match set.iter().find(|(k, _)| *k == f.key) {
            Some((_, v)) => match f.kind {
                FieldKind::Bool => InputValue::Bool { value: *v == "yes" },
                FieldKind::Choice { .. } => InputValue::Choice {
                    value: v.parse().unwrap(),
                },
                _ => InputValue::Text {
                    text: v.to_string(),
                },
            },
            None => f.value.clone(),
        })
        .collect()
}

fn form(step: Step) -> FormView {
    match step {
        Step::Form { form } => form,
        other => panic!("expected a form, got {other:?}"),
    }
}

fn done(step: Step) {
    match step {
        Step::Done { .. } => {}
        other => panic!("expected done, got {other:?}"),
    }
}

/// Opens the page titled `title` of `scope` and loads it.
fn page(m: &Manager, id: &str, scope: ScopeKind, title: &str) -> PageView {
    let s = m.scope(id.into(), scope.clone()).unwrap();
    let entry = s
        .pages
        .iter()
        .find(|p| p.title == title)
        .unwrap_or_else(|| panic!("no page {title}"));
    let page = m.open_page(id.into(), scope, entry.index);
    let v = m.load_page(page).unwrap();
    assert_eq!(v.error, None, "{title}");
    v
}

fn action(v: &PageView, label: &str) -> u32 {
    v.actions
        .iter()
        .find(|a| a.label.trim_end_matches('…') == label)
        .unwrap_or_else(|| panic!("no action {label} on {}", v.title))
        .index
}

fn row(v: &PageView, first_cell: &str) -> Option<u32> {
    v.table
        .rows
        .iter()
        .position(|r| r[0] == first_cell)
        .map(|i| i as u32)
}

#[test]
#[ignore]
fn the_screen_model_manages_a_live_server() {
    let password = std::env::var("VPNSMGR_LIVE_PASSWORD").expect("VPNSMGR_LIVE_PASSWORD");
    let port = std::env::var("VPNSMGR_LIVE_PORT").unwrap_or_else(|_| "5555".into());
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::default());
    let m = Manager::new(
        dir.path().join("servers.toml").display().to_string(),
        store.clone(),
    );

    // Add the server, remembering the password.
    let f = form(m.edit_server(None));
    done(m.submit(values(
        &f,
        &[
            ("name", "live"),
            ("host", "127.0.0.1"),
            ("port", &port),
            ("save_password", "yes"),
        ],
    )));
    let id = m.servers()[0].id.clone();

    // A new certificate: asked, trusted, then connected.
    let step = m.connect(id.clone(), Some(password.clone()));
    let Step::Confirm { title, .. } = step else {
        panic!("expected the trust question, got {step:?}")
    };
    assert_eq!(title, "Trust this server?");
    let Step::Open { scope } = m.answer(true) else {
        panic!("expected the server")
    };
    assert!(scope.dashboard);
    assert!(store.get(id.clone()).is_some(), "password remembered");
    if let Step::Confirm { .. } = m.after_connect(id.clone()) {
        m.answer(false);
    }
    let d = m.dashboard(id.clone()).unwrap();
    assert_eq!(d.error, None);
    assert!(d.info.iter().any(|p| p.label == "Product"));

    // Reconnecting uses the saved password and the pinned certificate.
    m.disconnect(id.clone());
    assert!(matches!(m.connect(id.clone(), None), Step::Open { .. }));

    // Settings: change, check, restore; a bad value keeps the form.
    let v = page(&m, &id, ScopeKind::Server, "Keep-alive");
    let f = v.form.clone().unwrap();
    let Step::Invalid { .. } =
        m.save_settings(v.id, values(&f, &[("KeepConnectInterval_u32", "0")]))
    else {
        panic!("0 is out of range")
    };
    let before = f
        .fields
        .iter()
        .find(|x| x.key == "KeepConnectInterval_u32")
        .unwrap()
        .value
        .clone();
    done(m.save_settings(v.id, values(&f, &[("KeepConnectInterval_u32", "77")])));
    let again = m.load_page(v.id).unwrap().form.unwrap();
    let now = again
        .fields
        .iter()
        .find(|x| x.key == "KeepConnectInterval_u32")
        .unwrap();
    assert_eq!(now.value, InputValue::Text { text: "77".into() });
    let mut restore = values(&again, &[]);
    let i = again
        .fields
        .iter()
        .position(|x| x.key == "KeepConnectInterval_u32")
        .unwrap();
    restore[i] = before;
    done(m.save_settings(v.id, restore));

    // A hub, opened from the list.
    let hubs = page(&m, &id, ScopeKind::Server, "Hubs");
    for h in [HUB, SETUP_HUB] {
        if let Some(r) = row(&hubs, h) {
            m.start_action(hubs.id, action(&hubs, "Delete"), Some(r), hubs.rows_version);
            done(m.answer(true));
        }
    }
    let f = form(m.start_action(hubs.id, action(&hubs, "Create"), None, hubs.rows_version));
    done(m.submit(values(&f, &[("HubName_str", HUB)])));
    let hubs = m.load_page(hubs.id).unwrap();
    let r = row(&hubs, HUB).expect("hub created");
    let Step::Open { scope: hub } = m.start_action(
        hubs.id,
        hubs.default_action.unwrap(),
        Some(r),
        hubs.rows_version,
    ) else {
        panic!("expected the hub")
    };
    assert_eq!(hub.scope, ScopeKind::Hub { name: HUB.into() });

    // A user: created, edited, deleted after asking.
    let users = page(&m, &id, hub.scope.clone(), "Users");
    let f = form(m.start_action(users.id, action(&users, "Create"), None, users.rows_version));
    assert!(
        f.fields
            .iter()
            .any(|x| x.key == "GroupName_str" || !x.picks.is_empty())
    );
    done(m.submit(values(
        &f,
        &[
            ("Name_str", "alice"),
            ("Auth_Password_str", "pw"),
            ("Realname_utf", "Alice"),
        ],
    )));
    let users = m.load_page(users.id).unwrap();
    let r = row(&users, "alice").expect("user created");
    let f = form(m.start_action(
        users.id,
        action(&users, "Edit"),
        Some(r),
        users.rows_version,
    ));
    done(m.submit(values(&f, &[("Note_utf", "from android")])));
    let users = m.load_page(users.id).unwrap();
    assert!(users.table.rows[0].iter().any(|c| c == "from android"));
    let Step::Confirm { dangerous, .. } = m.start_action(
        users.id,
        action(&users, "Delete"),
        Some(0),
        users.rows_version,
    ) else {
        panic!("deleting asks")
    };
    assert!(dangerous);
    done(m.answer(true));
    assert!(m.load_page(users.id).unwrap().table.rows.is_empty());

    // An access list rule: added locally, saved, then deleted and saved.
    let acl = page(&m, &id, hub.scope.clone(), "Access list");
    let f = form(m.item(acl.id, ItemOp::Add, None));
    done(m.submit(values(&f, &[("Note_utf", "web")])));
    assert!(m.page_view(acl.id).unwrap().items.unwrap().dirty);
    done(m.save_items(acl.id));
    let acl = m.load_page(acl.id).unwrap();
    let r = acl
        .table
        .rows
        .iter()
        .position(|r| r.iter().any(|c| c == "web"))
        .expect("rule saved") as u32;
    done(m.item(acl.id, ItemOp::Delete, Some(r)));
    done(m.save_items(acl.id));
    let acl = m.load_page(acl.id).unwrap();
    assert!(!acl.table.rows.iter().any(|r| r.iter().any(|c| c == "web")));

    // A download.
    let cfg = page(&m, &id, ScopeKind::Server, "Configuration file");
    let save = cfg
        .actions
        .iter()
        .find(|a| a.label.starts_with("Save"))
        .expect("a save action")
        .index;
    let Step::SaveFiles { files } = m.start_action(cfg.id, save, None, cfg.rows_version) else {
        panic!("expected a file")
    };
    assert!(String::from_utf8_lossy(&files[0].data).contains("declare root"));

    // Easy setup: review, apply, then the new hub opens.
    let f = form(m.start_setup(id.clone()));
    let Step::Confirm { title, .. } = m.submit(values(
        &f,
        &[("hub", SETUP_HUB), ("user", "bob"), ("password", "pw")],
    )) else {
        panic!("expected the review")
    };
    assert_eq!(title, "Review easy setup");
    let Step::Done { open: Some(s), .. } = m.answer(true) else {
        panic!("expected the hub to open")
    };
    let users = page(&m, &id, s.scope, "Users");
    assert!(row(&users, "bob").is_some());

    // The certificate tool.
    let f = form(m.certgen());
    let Step::SaveFiles { files } = m.submit(values(&f, &[("cn", "live.example.com")])) else {
        panic!("expected files")
    };
    assert_eq!(files.len(), 2);

    // Clean up.
    let hubs = page(&m, &id, ScopeKind::Server, "Hubs");
    for h in [HUB, SETUP_HUB] {
        let r = row(&hubs, h).unwrap();
        m.start_action(hubs.id, action(&hubs, "Delete"), Some(r), hubs.rows_version);
        done(m.answer(true));
    }
    m.delete_server(id.clone());
    done(m.answer(true));
    assert!(m.servers().is_empty());
    assert!(store.get(id).is_none(), "password forgotten");
}
