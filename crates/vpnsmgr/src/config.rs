//! Saved server profiles (`servers.toml` in the OS config directory).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profiles {
    #[serde(default)]
    pub servers: Vec<ServerProfile>,
}

impl Profiles {
    pub fn load(path: &Path) -> std::io::Result<Profiles> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::default()),
            Err(e) => Err(e),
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
    pub fn default_path() -> PathBuf {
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
