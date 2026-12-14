//! A file with the saved servers and their passwords, to move them to
//! another device or keep a copy (`.vpnsmgr`).
//!
//! The file is TOML. Without a file password it lists the servers in the
//! clear, passwords included. With one, the same TOML is encrypted with
//! AES-256-GCM under a key stretched from the password with Argon2id; the
//! cost settings, salt and nonce are kept beside it in the file.

use crate::config::{Profiles, ServerProfile};
use crate::secrets::SecretStore;
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rand::RngCore;
use serde::{Deserialize, Serialize};

/// File extension, without the dot.
pub const EXTENSION: &str = "vpnsmgr";

const PLAIN: &str = "vpnsmgr-servers";
const ENCRYPTED: &str = "vpnsmgr-servers-encrypted";
const VERSION: u32 = 1;

/// One server in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_password: Option<String>,
    #[serde(flatten)]
    pub profile: ServerProfile,
}

#[derive(Serialize, Deserialize)]
struct PlainFile {
    format: String,
    version: u32,
    #[serde(default)]
    servers: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct EncryptedFile {
    format: String,
    version: u32,
    kdf: String,
    /// Argon2id memory in KiB, passes and lanes.
    memory_kib: u32,
    passes: u32,
    lanes: u32,
    salt: String,
    cipher: String,
    nonce: String,
    data: String,
}

/// Argon2id cost. The default takes about half a second on a phone.
#[derive(Debug, Clone, Copy)]
pub struct Cost {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl Default for Cost {
    fn default() -> Self {
        Cost {
            memory_kib: 64 * 1024,
            passes: 3,
            lanes: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    #[error("This file is protected with a password.")]
    NeedsPassword,
    #[error("Wrong password, or the file was changed.")]
    WrongPassword,
    #[error("This is not a server list file from SoftEther Server Manager ({0}).")]
    NotABackup(String),
    #[error("This server list file is from a newer version of SoftEther Server Manager.")]
    TooNew,
}

/// The servers with their saved passwords, ready to write.
pub fn entries(servers: &[ServerProfile], store: &dyn SecretStore) -> Vec<Entry> {
    servers
        .iter()
        .map(|p| Entry {
            password: store.get(p.id).ok().flatten(),
            proxy_password: store.get(p.proxy_secret_id()).ok().flatten(),
            profile: p.clone(),
        })
        .collect()
}

/// The file's bytes. An empty or missing password leaves it unencrypted.
pub fn encode(entries: &[Entry], password: Option<&str>) -> Result<Vec<u8>, String> {
    encode_with(entries, password, Cost::default())
}

pub fn encode_with(
    entries: &[Entry],
    password: Option<&str>,
    cost: Cost,
) -> Result<Vec<u8>, String> {
    let plain = toml::to_string_pretty(&PlainFile {
        format: PLAIN.into(),
        version: VERSION,
        servers: entries.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    let Some(password) = password.filter(|p| !p.is_empty()) else {
        return Ok(plain.into_bytes());
    };
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce);
    let key = derive(password, &salt, cost)?;
    let data = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| e.to_string())?
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plain.as_bytes(),
                aad: ENCRYPTED.as_bytes(),
            },
        )
        .map_err(|e| e.to_string())?;
    let file = EncryptedFile {
        format: ENCRYPTED.into(),
        version: VERSION,
        kdf: "argon2id".into(),
        memory_kib: cost.memory_kib,
        passes: cost.passes,
        lanes: cost.lanes,
        salt: B64.encode(salt),
        cipher: "aes-256-gcm".into(),
        nonce: B64.encode(nonce),
        data: B64.encode(data),
    };
    toml::to_string_pretty(&file)
        .map(String::into_bytes)
        .map_err(|e| e.to_string())
}

fn derive(password: &str, salt: &[u8], cost: Cost) -> Result<[u8; 32], String> {
    let params = argon2::Params::new(cost.memory_kib, cost.passes, cost.lanes, Some(32))
        .map_err(|e| e.to_string())?;
    let mut key = [0u8; 32];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

/// Whether the file needs a password to read.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    header(bytes).is_ok_and(|h| h.format == ENCRYPTED)
}

fn header(bytes: &[u8]) -> Result<Header, BackupError> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| BackupError::NotABackup("not text".into()))?;
    let h: Header = toml::from_str(text).map_err(|e| BackupError::NotABackup(first_line(&e)))?;
    if h.format != PLAIN && h.format != ENCRYPTED {
        return Err(BackupError::NotABackup(format!("format \"{}\"", h.format)));
    }
    if h.version > VERSION {
        return Err(BackupError::TooNew);
    }
    Ok(h)
}

fn first_line(e: &impl std::fmt::Display) -> String {
    e.to_string().lines().next().unwrap_or_default().to_string()
}

/// The servers in the file.
pub fn decode(bytes: &[u8], password: Option<&str>) -> Result<Vec<Entry>, BackupError> {
    let h = header(bytes)?;
    let text = std::str::from_utf8(bytes).expect("checked by header");
    let plain = if h.format == ENCRYPTED {
        let password = password
            .filter(|p| !p.is_empty())
            .ok_or(BackupError::NeedsPassword)?;
        let f: EncryptedFile =
            toml::from_str(text).map_err(|e| BackupError::NotABackup(first_line(&e)))?;
        if f.kdf != "argon2id" || f.cipher != "aes-256-gcm" {
            return Err(BackupError::TooNew);
        }
        let bad = |what: &str| BackupError::NotABackup(format!("bad {what}"));
        let salt = B64.decode(&f.salt).map_err(|_| bad("salt"))?;
        let nonce = B64.decode(&f.nonce).map_err(|_| bad("nonce"))?;
        let data = B64.decode(&f.data).map_err(|_| bad("data"))?;
        if nonce.len() != 12 {
            return Err(bad("nonce"));
        }
        let cost = Cost {
            memory_kib: f.memory_kib,
            passes: f.passes,
            lanes: f.lanes,
        };
        // Refuse costs no file of ours has, so a crafted file can't
        // make the app allocate gigabytes.
        if cost.memory_kib > 1024 * 1024 || cost.passes > 64 || cost.lanes > 16 {
            return Err(bad("cost"));
        }
        let key = derive(password, &salt, cost).map_err(|_| bad("cost"))?;
        let bytes = Aes256Gcm::new_from_slice(&key)
            .expect("32-byte key")
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &data,
                    aad: ENCRYPTED.as_bytes(),
                },
            )
            .map_err(|_| BackupError::WrongPassword)?;
        String::from_utf8(bytes).map_err(|_| bad("data"))?
    } else {
        text.to_string()
    };
    let f: PlainFile =
        toml::from_str(&plain).map_err(|e| BackupError::NotABackup(first_line(&e)))?;
    if f.format != PLAIN {
        return Err(BackupError::NotABackup(format!("format \"{}\"", f.format)));
    }
    Ok(f.servers)
}

/// What an import did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Imported {
    pub added: usize,
    pub updated: usize,
    /// Passwords the keychain refused, as messages.
    pub warnings: Vec<String>,
}

impl Imported {
    pub fn message(&self) -> String {
        let n = self.added + self.updated;
        let mut m = match (self.added, self.updated) {
            (0, 0) => "The file has no servers.".to_string(),
            (a, 0) => format!("{a} {} added.", plural(a)),
            (0, u) => format!("{u} {} updated.", plural(u)),
            (a, u) => format!("{n} servers imported: {a} added, {u} updated."),
        };
        for w in &self.warnings {
            m.push(' ');
            m.push_str(w);
        }
        m
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "server" } else { "servers" }
}

/// Adds the servers to `profiles` and their passwords to `store`. A server
/// already in the list (same id, or same host, port and hub) is updated in
/// place and keeps its id.
pub fn import(profiles: &mut Profiles, entries: Vec<Entry>, store: &dyn SecretStore) -> Imported {
    let mut out = Imported::default();
    for e in entries {
        let mut p = e.profile;
        let same = profiles.servers.iter().find(|s| {
            s.id == p.id
                || (s.host.eq_ignore_ascii_case(&p.host) && s.port == p.port && s.hub == p.hub)
        });
        match same {
            Some(s) => {
                p.id = s.id;
                out.updated += 1;
            }
            None => out.added += 1,
        }
        let mut refused = false;
        if let Some(pw) = &e.password {
            p.save_password = true;
            refused |= store.set(p.id, pw).is_err();
        }
        if let Some(pw) = &e.proxy_password {
            refused |= store.set(p.proxy_secret_id(), pw).is_err();
        }
        if refused {
            out.warnings.push(format!(
                "The password for {} could not be saved; you will be asked for it.",
                p.name
            ));
        }
        profiles.upsert(p);
    }
    out
}

/// A file name for an export made now (UTC date).
pub fn file_name_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    file_name(
        chrono::DateTime::from_timestamp(secs, 0)
            .unwrap_or_default()
            .date_naive(),
    )
}

/// A file name for an export made on `today`.
pub fn file_name(today: chrono::NaiveDate) -> String {
    format!("vpnsmgr-servers-{}.{EXTENSION}", today.format("%Y-%m-%d"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::MemoryStore;

    const FAST: Cost = Cost {
        memory_kib: 64,
        passes: 1,
        lanes: 1,
    };

    fn sample() -> (Vec<ServerProfile>, MemoryStore) {
        let store = MemoryStore::default();
        let mut a = ServerProfile::new("vpn.example.com");
        a.name = "Office".into();
        a.pinned_fingerprint = Some("AA:BB".into());
        a.proxy_type = crate::config::ProxyType::Http;
        a.proxy_host = "proxy".into();
        a.proxy_user = "bob".into();
        store.set(a.id, "admin-pw").unwrap();
        store.set(a.proxy_secret_id(), "proxy-pw").unwrap();
        let mut b = ServerProfile::new("10.0.0.2");
        b.hub = Some("HUB".into());
        b.save_password = false;
        (vec![a, b], store)
    }

    #[test]
    fn a_plain_file_keeps_servers_and_passwords() {
        let (servers, store) = sample();
        let bytes = encode(&entries(&servers, &store), None).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.starts_with("format = \"vpnsmgr-servers\""), "{text}");
        assert!(text.contains("admin-pw") && text.contains("proxy-pw"));
        assert!(!is_encrypted(&bytes));
        let back = decode(&bytes, None).unwrap();
        assert_eq!(back, entries(&servers, &store));
        assert_eq!(back[0].password.as_deref(), Some("admin-pw"));
        assert_eq!(back[1].password, None);
    }

    #[test]
    fn an_encrypted_file_hides_everything_and_needs_its_password() {
        let (servers, store) = sample();
        let bytes = encode_with(&entries(&servers, &store), Some("s3cret"), FAST).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        for hidden in ["admin-pw", "proxy-pw", "vpn.example.com", "Office"] {
            assert!(!text.contains(hidden), "{hidden} in {text}");
        }
        assert!(is_encrypted(&bytes));
        assert_eq!(decode(&bytes, None), Err(BackupError::NeedsPassword));
        assert_eq!(decode(&bytes, Some("")), Err(BackupError::NeedsPassword));
        assert_eq!(
            decode(&bytes, Some("wrong")),
            Err(BackupError::WrongPassword)
        );
        assert_eq!(
            decode(&bytes, Some("s3cret")).unwrap(),
            entries(&servers, &store)
        );
    }

    #[test]
    fn a_changed_encrypted_file_is_refused() {
        let (servers, store) = sample();
        let bytes = encode_with(&entries(&servers, &store), Some("pw"), FAST).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let mut f: EncryptedFile = toml::from_str(&text).unwrap();
        let mut data = B64.decode(&f.data).unwrap();
        data[0] ^= 1;
        f.data = B64.encode(data);
        let changed = toml::to_string(&f).unwrap();
        assert_eq!(
            decode(changed.as_bytes(), Some("pw")),
            Err(BackupError::WrongPassword)
        );
    }

    #[test]
    fn the_default_cost_round_trips() {
        let (servers, store) = sample();
        let bytes = encode(&entries(&servers, &store), Some("pw")).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("memory_kib = 65536"));
        assert_eq!(decode(&bytes, Some("pw")).unwrap().len(), 2);
    }

    #[test]
    fn other_files_are_refused_plainly() {
        for junk in [
            &b"\xff\xfe"[..],
            b"hello",
            b"format = \"other\"\nversion = 1\n",
        ] {
            assert!(
                matches!(decode(junk, None), Err(BackupError::NotABackup(_))),
                "{junk:?}"
            );
        }
        assert_eq!(
            decode(b"format = \"vpnsmgr-servers\"\nversion = 9\n", None),
            Err(BackupError::TooNew)
        );
        let greedy = format!(
            "format = \"{ENCRYPTED}\"\nversion = 1\nkdf = \"argon2id\"\nmemory_kib = 99999999\npasses = 1\nlanes = 1\nsalt = \"AAAAAAAAAAAAAAAAAAAAAA==\"\ncipher = \"aes-256-gcm\"\nnonce = \"AAAAAAAAAAAAAAAA\"\ndata = \"AAAA\"\n"
        );
        assert!(matches!(
            decode(greedy.as_bytes(), Some("x")),
            Err(BackupError::NotABackup(_))
        ));
    }

    #[test]
    fn import_adds_new_servers_and_updates_known_ones() {
        let (servers, store) = sample();
        let file = entries(&servers, &store);
        // The other device: knows the second server by address, under another id.
        let mut profiles = Profiles::default();
        let mut known = ServerProfile::new("10.0.0.2");
        known.hub = Some("HUB".into());
        known.name = "old name".into();
        let known_id = known.id;
        profiles.upsert(known);
        let there = MemoryStore::default();
        let r = import(&mut profiles, file, &there);
        assert_eq!((r.added, r.updated), (1, 1));
        assert_eq!(r.message(), "2 servers imported: 1 added, 1 updated.");
        assert_eq!(profiles.servers.len(), 2);
        let b = profiles.get(known_id).unwrap();
        assert_eq!(b.name, "10.0.0.2");
        let a = profiles.get(servers[0].id).unwrap();
        assert_eq!(a.pinned_fingerprint.as_deref(), Some("AA:BB"));
        assert_eq!(there.get(a.id).unwrap().as_deref(), Some("admin-pw"));
        assert_eq!(
            there.get(a.proxy_secret_id()).unwrap().as_deref(),
            Some("proxy-pw")
        );
        // Importing again changes nothing but counts as updates.
        let again = import(&mut profiles, entries(&servers, &store), &there);
        assert_eq!((again.added, again.updated), (0, 2));
        assert_eq!(profiles.servers.len(), 2);
    }

    #[test]
    fn a_refusing_keychain_is_reported_not_fatal() {
        struct Locked;
        impl SecretStore for Locked {
            fn get(&self, _: uuid::Uuid) -> Result<Option<String>, crate::secrets::SecretError> {
                Ok(None)
            }
            fn set(&self, _: uuid::Uuid, _: &str) -> Result<(), crate::secrets::SecretError> {
                Err(crate::secrets::SecretError::Unavailable("locked".into()))
            }
            fn delete(&self, _: uuid::Uuid) -> Result<(), crate::secrets::SecretError> {
                Ok(())
            }
        }
        let (servers, store) = sample();
        let mut profiles = Profiles::default();
        let r = import(&mut profiles, entries(&servers, &store), &Locked);
        assert_eq!(r.added, 2);
        assert_eq!(r.warnings.len(), 1);
        assert!(
            r.message().contains("Office could not be saved") || r.message().contains("for Office")
        );
    }

    #[test]
    fn names_carry_the_date() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        assert_eq!(file_name(d), "vpnsmgr-servers-2026-12-13.vpnsmgr");
    }
}
