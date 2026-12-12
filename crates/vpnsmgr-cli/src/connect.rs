//! Logging in: the saved server or `--host`, its password, its certificate.

use crate::Cli;
use std::io::{IsTerminal, Write};
use vpnsmgr_core::config::{Profiles, ServerProfile};
use vpnsmgr_core::connect_flow;
use vpnsmgr_core::secrets::{KeyringStore, SecretStore};
use vpnsmgr_core::session::{self, Session};

/// Asks `question` on the terminal; `--yes` answers yes. Without a terminal
/// and without `--yes` it refuses, so scripts never hang.
pub fn confirm(cli: &Cli, question: &str) -> Result<(), String> {
    if cli.yes {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        return Err(format!(
            "{question}\n(not a terminal: pass --yes to go ahead)"
        ));
    }
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
        Ok(())
    } else {
        Err("cancelled".into())
    }
}

/// The password from VPNSMGR_PASSWORD, else a prompt on a terminal, else
/// empty (a server without an admin password).
pub fn ask_password(what: &str) -> Result<String, String> {
    if let Ok(p) = std::env::var("VPNSMGR_PASSWORD") {
        return Ok(p);
    }
    if std::io::stdin().is_terminal() {
        return rpassword::prompt_password(format!("Password for {what}: "))
            .map_err(|e| e.to_string());
    }
    Ok(String::new())
}

pub fn find_saved<'a>(profiles: &'a Profiles, name: &str) -> Result<&'a ServerProfile, String> {
    crate::names::pick(&profiles.servers, |p| p.name.clone(), name, "saved server")
}

/// Connects as the command line says.
pub async fn connect(cli: &Cli, rt: tokio::runtime::Handle) -> Result<Session, String> {
    let path = Profiles::default_path();
    let mut profiles = Profiles::load(&path).unwrap_or_default();
    let (mut profile, saved) = match (&cli.server, &cli.host) {
        (Some(name), _) => (find_saved(&profiles, name)?.clone(), true),
        (None, Some(host)) => {
            let mut p = ServerProfile::new(host.clone());
            p.port = cli.port;
            p.hub = cli.login_hub.clone();
            p.save_password = false;
            (p, false)
        }
        (None, None) => match profiles.servers.as_slice() {
            [only] => (only.clone(), true),
            [] => return Err("no server: use --host HOST, or save one with `servers add`".into()),
            _ => return Err("several servers are saved: pick one with -s NAME".into()),
        },
    };
    let store = KeyringStore;
    let password = match std::env::var("VPNSMGR_PASSWORD") {
        Ok(p) => p,
        Err(_) => match connect_flow::saved_password(&profile, &store) {
            Some(p) => p,
            None => ask_password(&profile.name)?,
        },
    };
    let proxy_password = store
        .get(profile.proxy_secret_id())
        .ok()
        .flatten()
        .unwrap_or_default();
    loop {
        let r = session::connect(&profile, &password, &proxy_password, rt.clone()).await;
        match r {
            Ok(s) => return Ok(s),
            Err(softether_api::ApiError::UntrustedCertificate { fingerprint }) => {
                confirm(
                    cli,
                    &format!(
                        "{}:{} presents a certificate this computer has not seen before.\n\
                         SHA-256 {fingerprint}\nTrust it?",
                        profile.host, profile.port
                    ),
                )?;
                profile.pinned_fingerprint = Some(fingerprint.clone());
                if saved {
                    connect_flow::pin(&mut profiles, profile.id, &fingerprint);
                    profiles
                        .save(&path)
                        .map_err(|e| format!("saving the server list: {e}"))?;
                }
            }
            Err(e @ softether_api::ApiError::CertificateChanged { .. }) => {
                return Err(format!(
                    "{e}. If the server's certificate was replaced on purpose, remove the \
                     server with `servers remove` and add it again."
                ));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
