//! What happens after a connection attempt: connected, ask for a password,
//! ask to trust a certificate, warn that it changed, or show an error.

use crate::config::{Profiles, ServerProfile};
use crate::messages::user_message;
use crate::secrets::SecretStore;
use crate::session::Session;
use softether_api::ApiError;

#[derive(Debug)]
pub enum Outcome {
    Connected(Box<Session>),
    /// Ask for the password; `error` is set when one was just rejected.
    AskPassword {
        error: Option<String>,
    },
    /// First connection: the user decides whether to trust this certificate.
    Trust {
        fingerprint: String,
    },
    /// The pinned certificate does not match the one presented.
    CertChanged {
        pinned: String,
        presented: String,
    },
    Failed(String),
}

pub fn classify(r: Result<Session, ApiError>) -> Outcome {
    match r {
        Ok(s) => Outcome::Connected(Box::new(s)),
        Err(ApiError::AuthFailed) => Outcome::AskPassword {
            error: Some(user_message(&ApiError::AuthFailed)),
        },
        Err(ApiError::UntrustedCertificate { fingerprint }) => Outcome::Trust { fingerprint },
        Err(ApiError::CertificateChanged { pinned, presented }) => {
            Outcome::CertChanged { pinned, presented }
        }
        Err(e) => Outcome::Failed(user_message(&e)),
    }
}

/// The saved password to try first, if the profile keeps one. A keychain
/// that cannot be read is treated as "no saved password".
pub fn saved_password(profile: &ServerProfile, store: &dyn SecretStore) -> Option<String> {
    if !profile.save_password {
        return None;
    }
    store.get(profile.id).ok().flatten()
}

/// After a successful login: remember or forget the password as the profile
/// says. Returns a warning to show if the keychain refused.
pub fn remember_password(
    profile: &ServerProfile,
    password: &str,
    store: &dyn SecretStore,
) -> Option<String> {
    if !profile.save_password {
        // Nothing to save; a keychain that isn't there has nothing to forget.
        let _ = store.delete(profile.id);
        return None;
    }
    store.set(profile.id, password).err().map(|e| {
        format!("The password could not be saved ({e}). You will be asked for it next time.")
    })
}

/// Pins `fingerprint` on the profile with `id` (the user chose to trust it).
/// Removes a server's saved password and proxy password.
pub fn forget_secrets(profile: &ServerProfile, store: &dyn SecretStore) {
    let _ = store.delete(profile.id);
    let _ = store.delete(profile.proxy_secret_id());
}

pub fn pin(profiles: &mut Profiles, id: uuid::Uuid, fingerprint: &str) -> Option<ServerProfile> {
    let mut p = profiles.get(id)?.clone();
    p.pinned_fingerprint = Some(fingerprint.to_string());
    profiles.upsert(p.clone());
    Some(p)
}

/// Problems with a profile typed into the server dialog, by field.
pub fn validate(
    name: &str,
    host: &str,
    port: &str,
    hub_admin: bool,
    hub: &str,
) -> Vec<(&'static str, &'static str)> {
    let mut e = vec![];
    if name.trim().is_empty() {
        e.push(("name", "Enter a name for this server."));
    }
    let h = host.trim();
    if h.is_empty() {
        e.push(("host", "Enter a host name or IP address."));
    } else if h.contains(char::is_whitespace) || h.contains('/') {
        e.push((
            "host",
            "Enter only a host name or IP address, without spaces, scheme or path.",
        ));
    }
    match port.trim().parse::<u16>() {
        Ok(p) if p > 0 => {}
        _ => e.push(("port", "Enter a port from 1 to 65535.")),
    }
    if hub_admin && hub.trim().is_empty() {
        e.push(("hub", "Enter the virtual hub to administer."));
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::{MemoryStore, SecretError};
    use uuid::Uuid;

    struct Broken;
    impl SecretStore for Broken {
        fn get(&self, _: Uuid) -> Result<Option<String>, SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
        fn set(&self, _: Uuid, _: &str) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
        fn delete(&self, _: Uuid) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("locked".into()))
        }
    }

    #[test]
    fn classify_maps_each_error() {
        assert!(matches!(
            classify(Err(ApiError::AuthFailed)),
            Outcome::AskPassword { error: Some(_) }
        ));
        assert!(matches!(
            classify(Err(ApiError::UntrustedCertificate { fingerprint: "AA".into() })),
            Outcome::Trust { fingerprint } if fingerprint == "AA"
        ));
        assert!(matches!(
            classify(Err(ApiError::CertificateChanged { pinned: "A".into(), presented: "B".into() })),
            Outcome::CertChanged { pinned, presented } if pinned == "A" && presented == "B"
        ));
        assert!(
            matches!(classify(Err(ApiError::Timeout)), Outcome::Failed(m) if m.contains("in time"))
        );
    }

    #[test]
    fn password_saved_and_forgotten() {
        let store = MemoryStore::default();
        let mut p = ServerProfile::new("h");
        assert_eq!(saved_password(&p, &store), None);
        assert_eq!(remember_password(&p, "pw", &store), None);
        assert_eq!(saved_password(&p, &store).as_deref(), Some("pw"));
        p.save_password = false;
        assert_eq!(saved_password(&p, &store), None);
        assert_eq!(remember_password(&p, "pw", &store), None);
        p.save_password = true;
        assert_eq!(saved_password(&p, &store), None);
    }

    #[test]
    fn broken_keychain_warns_but_does_not_fail() {
        let mut p = ServerProfile::new("h");
        p.save_password = false;
        assert_eq!(remember_password(&p, "pw", &Broken), None);
        p.save_password = true;
        assert_eq!(saved_password(&p, &Broken), None);
        let w = remember_password(&p, "pw", &Broken).unwrap();
        assert!(w.contains("could not be saved"), "{w}");
    }

    #[test]
    fn pin_updates_profile() {
        let mut ps = Profiles::default();
        let p = ServerProfile::new("h");
        ps.upsert(p.clone());
        let pinned = pin(&mut ps, p.id, "AB:CD").unwrap();
        assert_eq!(pinned.pinned_fingerprint.as_deref(), Some("AB:CD"));
        assert_eq!(
            ps.get(p.id).unwrap().pinned_fingerprint.as_deref(),
            Some("AB:CD")
        );
        assert!(pin(&mut ps, Uuid::new_v4(), "x").is_none());
    }

    #[test]
    fn validate_fields() {
        assert!(validate("a", "vpn.example.com", "443", false, "").is_empty());
        assert!(validate("a", "::1", "5555", true, "HUB").is_empty());
        let e = validate("", "https://x/", "0", true, " ");
        let keys: Vec<_> = e.iter().map(|x| x.0).collect();
        assert_eq!(keys, ["name", "host", "port", "hub"]);
        assert_eq!(validate("a", "h", "70000", false, "")[0].0, "port");
    }

    #[test]
    fn forgetting_a_server_removes_both_secrets() {
        let store = MemoryStore::default();
        let p = ServerProfile::new("a");
        store.set(p.id, "pw").unwrap();
        store.set(p.proxy_secret_id(), "proxy").unwrap();
        forget_secrets(&p, &store);
        assert_eq!(store.get(p.id).unwrap(), None);
        assert_eq!(store.get(p.proxy_secret_id()).unwrap(), None);
    }
}
