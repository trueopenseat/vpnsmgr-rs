//! Saved server profiles (`servers.toml` in the OS config directory).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerProfile {
    pub id: Uuid,
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    /// `Some(hub)` = hub administrator login.
    #[serde(default)]
    pub hub: Option<String>,
    #[serde(default = "yes")]
    pub save_password: bool,
    #[serde(default)]
    pub pinned_fingerprint: Option<String>,
    /// How to reach the server: directly or through a proxy.
    #[serde(default)]
    pub proxy_type: ProxyType,
    #[serde(default)]
    pub proxy_host: String,
    #[serde(default = "default_proxy_port")]
    pub proxy_port: u16,
    /// Empty for no proxy authentication. The password lives in the keychain.
    #[serde(default)]
    pub proxy_user: String,
    /// Settings from a newer version, kept so a save doesn't drop them.
    #[serde(flatten, default)]
    pub extra: toml::Table,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyType {
    #[default]
    Direct,
    Http,
    Socks4,
    Socks5,
}

fn default_proxy_port() -> u16 {
    8080
}

fn default_port() -> u16 {
    443
}
fn yes() -> bool {
    true
}

impl ServerProfile {
    pub fn new(host: impl Into<String>) -> Self {
        let host = host.into();
        Self {
            id: Uuid::new_v4(),
            name: host.clone(),
            host,
            port: 443,
            hub: None,
            save_password: true,
            pinned_fingerprint: None,
            proxy_type: ProxyType::Direct,
            proxy_host: String::new(),
            proxy_port: default_proxy_port(),
            proxy_user: String::new(),
            extra: toml::Table::new(),
        }
    }

    /// The keychain entry holding the proxy password.
    pub fn proxy_secret_id(&self) -> Uuid {
        Uuid::from_u128(self.id.as_u128() ^ 0x0070_726f_7879)
    }

    /// The client proxy settings, or `None` for a direct connection.
    pub fn proxy(&self, password: &str) -> Option<softether_api::ProxyConfig> {
        use softether_api::ProxyKind;
        let kind = match self.proxy_type {
            ProxyType::Direct => return None,
            ProxyType::Http => ProxyKind::Http,
            ProxyType::Socks4 => ProxyKind::Socks4,
            ProxyType::Socks5 => ProxyKind::Socks5,
        };
        Some(softether_api::ProxyConfig {
            kind,
            host: self.proxy_host.clone(),
            port: self.proxy_port,
            username: self.proxy_user.clone(),
            password: password.to_string(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profiles {
    /// Ask SoftEther's update service about newer builds of connected
    /// servers. Opt-in: the request sends the server's hostname to
    /// update-check.softether-network.net, so it stays off until the user
    /// turns it on. The serialized name changed when this became opt-in, so
    /// configs written while it defaulted on do not count as consent.
    #[serde(default, rename = "check_updates_opt_in")]
    pub check_updates: bool,
    /// Builds the user said not to remind about, by update target key.
    #[serde(default)]
    pub ignored_updates: std::collections::BTreeMap<String, u32>,
    /// Show the official manager's icons and pictures.
    #[serde(default = "yes")]
    pub show_pictures: bool,
    /// The PKCS#11 module last used for smart cards.
    #[serde(default)]
    pub smartcard_module: String,
    #[serde(default)]
    pub servers: Vec<ServerProfile>,
    /// Settings from a newer version, kept so a save doesn't drop them.
    #[serde(flatten, default)]
    pub extra: toml::Table,
}

impl Default for Profiles {
    fn default() -> Self {
        Profiles {
            check_updates: false,
            show_pictures: true,
            ignored_updates: Default::default(),
            smartcard_module: String::new(),
            servers: vec![],
            extra: Default::default(),
        }
    }
}

impl Profiles {
    pub fn load(path: &Path) -> std::io::Result<Profiles> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut p: Profiles = toml::from_str(&text)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                // Pre-opt-in configs may carry check_updates = true written
                // by the old default; it is not consent, so drop it.
                p.extra.remove("check_updates");
                Ok(p)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::default()),
            Err(e) => Err(e),
        }
    }
    /// Loads the profiles. A file that can't be read is renamed to
    /// `<name>.bad` (so the next save can't overwrite it) and the returned
    /// message says so.
    pub fn load_or_set_aside(path: &Path) -> (Profiles, Option<String>) {
        match Profiles::load(path) {
            Ok(p) => (p, None),
            Err(e) => {
                let mut bad = path.as_os_str().to_owned();
                bad.push(".bad");
                let bad = std::path::PathBuf::from(bad);
                let kept = std::fs::rename(path, &bad);
                let msg = match kept {
                    Ok(()) => format!(
                        "The saved server list could not be read ({e}). It was kept as {} and an empty list started.",
                        bad.display()
                    ),
                    Err(re) => format!(
                        "The saved server list at {} could not be read ({e}) or set aside ({re}).",
                        path.display()
                    ),
                };
                (Profiles::default(), Some(msg))
            }
        }
    }

    /// Writes atomically (temp file + rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }
    /// `VPNSMGR_CONFIG` if set, else `servers.toml` in the system's
    /// configuration folder for the app.
    pub fn default_path() -> PathBuf {
        if let Some(p) = std::env::var_os("VPNSMGR_CONFIG") {
            return PathBuf::from(p);
        }
        directories::ProjectDirs::from("org", "trueopenseat", "vpnsmgr")
            .map(|d| d.config_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
            .join("servers.toml")
    }
    pub fn upsert(&mut self, p: ServerProfile) {
        match self.servers.iter_mut().find(|s| s.id == p.id) {
            Some(s) => *s = p,
            None => self.servers.push(p),
        }
    }
    pub fn remove(&mut self, id: Uuid) {
        self.servers.retain(|s| s.id != id);
    }
    pub fn get(&self, id: Uuid) -> Option<&ServerProfile> {
        self.servers.iter().find(|s| s.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_roundtrip_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/servers.toml");
        let mut p = Profiles::default();
        let mut s = ServerProfile::new("vpn.example.com");
        s.hub = Some("HUB1".into());
        s.pinned_fingerprint = Some("AA:BB".into());
        s.proxy_type = ProxyType::Socks5;
        s.proxy_host = "proxy.lan".into();
        s.proxy_user = "bob".into();
        p.upsert(s);
        p.save(&path).unwrap();
        assert_eq!(Profiles::load(&path).unwrap(), p);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.lines().any(|l| l.trim_start().starts_with("password")),
            "{text}"
        );
    }

    #[test]
    fn old_files_load_as_direct() {
        let p: Profiles = toml::from_str(
            "[[servers]]\nid = \"6f9619ff-8b86-d011-b42d-00c04fc964ff\"\nname = \"a\"\nhost = \"a\"\n",
        )
        .unwrap();
        let s = &p.servers[0];
        assert_eq!(s.proxy_type, ProxyType::Direct);
        assert_eq!(s.proxy_port, 8080);
        assert!(s.proxy("x").is_none());
        assert_ne!(s.proxy_secret_id(), s.id);
    }

    #[test]
    fn proxy_settings_reach_the_client() {
        let mut s = ServerProfile::new("a");
        s.proxy_type = ProxyType::Http;
        s.proxy_host = "p".into();
        s.proxy_port = 3128;
        let p = s.proxy("pw").unwrap();
        assert_eq!(p.kind, softether_api::ProxyKind::Http);
        assert_eq!(
            (p.host.as_str(), p.port, p.password.as_str()),
            ("p", 3128, "pw")
        );
    }

    #[test]
    fn unreadable_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("servers.toml");
        std::fs::write(&path, "not [valid toml").unwrap();
        let (p, warning) = Profiles::load_or_set_aside(&path);
        assert_eq!(p, Profiles::default());
        let w = warning.unwrap();
        assert!(w.contains("servers.toml.bad"), "{w}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("servers.toml.bad")).unwrap(),
            "not [valid toml"
        );
        assert!(!path.exists());
        // A good file loads without a warning.
        Profiles::default().save(&path).unwrap();
        assert!(Profiles::load_or_set_aside(&path).1.is_none());
    }

    #[test]
    fn update_settings_default_off_and_round_trip() {
        let p: Profiles = toml::from_str("").unwrap();
        assert!(!p.check_updates, "update checks are opt-in");
        assert!(p.show_pictures, "pictures are on by default");
        let mut p = p;
        p.check_updates = true;
        p.ignored_updates
            .insert("softether/vpnserver@h".into(), 9900);
        let back: Profiles = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn legacy_default_on_update_setting_is_not_consent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("servers.toml");
        std::fs::write(&path, "check_updates = true\n").unwrap();
        let p = Profiles::load(&path).unwrap();
        assert!(!p.check_updates);
        p.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("check_updates = true"), "{text}");
    }

    #[test]
    fn fields_from_a_newer_version_survive_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("servers.toml");
        std::fs::write(
            &path,
            "future_global = 1\n[[servers]]\nid = \"6f9619ff-8b86-d011-b42d-00c04fc964ff\"\nname = \"a\"\nhost = \"a\"\nfuture_option = \"x\"\n",
        )
        .unwrap();
        let p = Profiles::load(&path).unwrap();
        p.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("future_option = \"x\""), "{text}");
        assert!(text.contains("future_global = 1"), "{text}");
    }

    #[test]
    fn missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Profiles::load(&dir.path().join("none.toml")).unwrap(),
            Profiles::default()
        );
    }

    #[test]
    fn upsert_replaces_by_id() {
        let mut p = Profiles::default();
        let mut s = ServerProfile::new("a");
        p.upsert(s.clone());
        s.name = "renamed".into();
        p.upsert(s.clone());
        assert_eq!(p.servers.len(), 1);
        assert_eq!(p.servers[0].name, "renamed");
        p.remove(s.id);
        assert!(p.servers.is_empty());
    }

    #[test]
    fn default_path_ends_with_servers_toml() {
        assert!(Profiles::default_path().ends_with("servers.toml"));
    }
}
