//! SoftEther VPN Server Manager for Android: the desktop app's screens as
//! data and steps, exported to Kotlin with UniFFI. Kotlin draws; this crate
//! decides, using the same page catalog as the desktop app and the
//! command-line tool.

pub mod model;
pub mod view;

use model::Model;
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use uuid::Uuid;
use view::*;
use vpnsmgr_core::secrets::{SecretError, SecretStore};

uniffi::setup_scaffolding!();

/// Where Android keeps passwords (encrypted with a key in the Android
/// Keystore). Ids are UUIDs.
#[uniffi::export(with_foreign)]
pub trait SecretStorage: Send + Sync {
    fn get(&self, id: String) -> Option<String>;
    /// False when it could not be kept.
    fn set(&self, id: String, password: String) -> bool;
    fn delete(&self, id: String);
}

struct Secrets(Arc<dyn SecretStorage>);

impl SecretStore for Secrets {
    fn get(&self, id: Uuid) -> Result<Option<String>, SecretError> {
        Ok(self.0.get(id.to_string()))
    }
    fn set(&self, id: Uuid, password: &str) -> Result<(), SecretError> {
        if self.0.set(id.to_string(), password.to_string()) {
            Ok(())
        } else {
            Err(SecretError::Unavailable(
                "the Android Keystore refused it".into(),
            ))
        }
    }
    fn delete(&self, id: Uuid) -> Result<(), SecretError> {
        self.0.delete(id.to_string());
        Ok(())
    }
}

type Job = Box<dyn FnOnce(&mut Model, &tokio::runtime::Runtime) + Send>;

/// The app's one entry point. Every call runs on the manager's own thread,
/// one at a time, and blocks until it is done: call it off the main thread.
#[derive(uniffi::Object)]
pub struct Manager {
    jobs: Mutex<mpsc::Sender<Job>>,
}

impl Manager {
    fn run<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Model, &tokio::runtime::Runtime) -> R + Send + 'static,
    ) -> R {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move |m, rt| {
            let _ = tx.send(f(m, rt));
        });
        self.jobs
            .lock()
            .expect("manager lock")
            .send(job)
            .expect("manager thread stopped");
        rx.recv().expect("manager call failed")
    }
}

#[uniffi::export]
impl Manager {
    /// `config_path` is the saved server list (a TOML file in the app's
    /// private files).
    #[uniffi::constructor]
    pub fn new(config_path: String, secrets: Arc<dyn SecretStorage>) -> Arc<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("vpnsmgr".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .expect("tokio runtime");
                let mut model = Model::new(
                    PathBuf::from(config_path),
                    Arc::new(Secrets(secrets)),
                    rt.handle().clone(),
                );
                for job in rx {
                    // A bug in one call must not take the whole app down.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        job(&mut model, &rt)
                    }));
                }
            })
            .expect("manager thread");
        Arc::new(Manager {
            jobs: Mutex::new(tx),
        })
    }

    pub fn take_load_warning(&self) -> Option<String> {
        self.run(|m, _| m.take_load_warning())
    }
    pub fn servers(&self) -> Vec<ServerItem> {
        self.run(|m, _| m.servers())
    }
    pub fn edit_server(&self, id: Option<String>) -> Step {
        self.run(move |m, _| m.edit_server(id.as_deref()))
    }
    pub fn delete_server(&self, id: String) -> Step {
        self.run(move |m, _| m.delete_server(&id))
    }
    pub fn connect(&self, id: String, password: Option<String>) -> Step {
        self.run(move |m, rt| rt.block_on(m.connect(&id, password)))
    }
    pub fn disconnect(&self, id: String) {
        self.run(move |m, _| m.disconnect(&id))
    }
    pub fn after_connect(&self, id: String) -> Step {
        self.run(move |m, rt| rt.block_on(m.after_connect(&id)))
    }
    pub fn check_update(&self, id: String) -> Option<UpdateView> {
        self.run(move |m, rt| rt.block_on(m.check_update(&id)))
    }
    pub fn dismiss_update(&self, id: String, forever: bool) {
        self.run(move |m, _| m.dismiss_update(&id, forever))
    }
    pub fn scope(&self, id: String, scope: ScopeKind) -> Option<ScopeView> {
        self.run(move |m, _| m.scope(&id, scope))
    }
    pub fn open_page(&self, id: String, scope: ScopeKind, index: u32) -> u64 {
        self.run(move |m, _| m.open_page(&id, scope, index))
    }
    pub fn close_page(&self, page: u64) {
        self.run(move |m, _| m.close_page(page))
    }
    pub fn load_page(&self, page: u64) -> Option<PageView> {
        self.run(move |m, rt| rt.block_on(m.load_page(page)))
    }
    pub fn page_view(&self, page: u64) -> Option<PageView> {
        self.run(move |m, _| m.page_view(page))
    }
    pub fn start_action(
        &self,
        page: u64,
        action: u32,
        row: Option<u32>,
        rows_version: u64,
    ) -> Step {
        self.run(move |m, rt| rt.block_on(m.start_action(page, action, row, rows_version)))
    }
    pub fn answer(&self, yes: bool) -> Step {
        self.run(move |m, rt| rt.block_on(m.answer(yes)))
    }
    pub fn submit(&self, values: Vec<InputValue>) -> Step {
        self.run(move |m, rt| rt.block_on(m.submit(values)))
    }
    pub fn cancel(&self) {
        self.run(|m, _| m.cancel())
    }
    pub fn save_settings(&self, page: u64, values: Vec<InputValue>) -> Step {
        self.run(move |m, rt| rt.block_on(m.save_settings(page, values)))
    }
    pub fn item(&self, page: u64, op: ItemOp, row: Option<u32>) -> Step {
        self.run(move |m, rt| rt.block_on(m.item(page, op, row)))
    }
    pub fn save_items(&self, page: u64) -> Step {
        self.run(move |m, rt| rt.block_on(m.save_items(page)))
    }
    pub fn discard_items(&self, page: u64) {
        self.run(move |m, _| m.discard_items(page))
    }
    pub fn restart(&self, page: u64) -> Step {
        self.run(move |m, _| m.restart(page))
    }
    pub fn dashboard(&self, id: String) -> Option<DashboardView> {
        self.run(move |m, rt| rt.block_on(m.dashboard(&id)))
    }
    pub fn start_setup(&self, id: String) -> Step {
        self.run(move |m, rt| rt.block_on(m.start_setup(&id)))
    }
    pub fn certgen(&self) -> Step {
        self.run(|m, _| m.certgen())
    }
    /// Saves the servers and their passwords to a file, after asking for a
    /// file password.
    pub fn export_servers(&self) -> Step {
        self.run(|m, _| m.export_servers())
    }
    /// Adds the servers in a file made by `export_servers`.
    pub fn import_servers(&self, data: Vec<u8>) -> Step {
        self.run(move |m, _| m.import_servers(data))
    }
    pub fn about(&self) -> AboutView {
        self.run(|m, _| m.about())
    }
    pub fn set_check_updates(&self, on: bool) {
        self.run(move |m, _| m.set_check_updates(on))
    }
}
