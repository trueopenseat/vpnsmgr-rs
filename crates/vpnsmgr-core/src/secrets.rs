//! Admin passwords: OS keychain, or in-memory when no keychain exists.

use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("no system keychain is available: {0}")]
    Unavailable(String),
}

pub trait SecretStore: Send + Sync {
    fn get(&self, id: Uuid) -> Result<Option<String>, SecretError>;
    fn set(&self, id: Uuid, password: &str) -> Result<(), SecretError>;
    fn delete(&self, id: Uuid) -> Result<(), SecretError>;
}

/// The OS keychain (macOS Keychain, Windows Credential Manager, Secret Service).
#[cfg(feature = "keyring")]
pub struct KeyringStore;

#[cfg(feature = "keyring")]
const SERVICE: &str = "vpnsmgr";

#[cfg(feature = "keyring")]
impl KeyringStore {
    fn entry(id: Uuid) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(SERVICE, &id.to_string())
            .map_err(|e| SecretError::Unavailable(e.to_string()))
    }
}

#[cfg(feature = "keyring")]
impl SecretStore for KeyringStore {
    fn get(&self, id: Uuid) -> Result<Option<String>, SecretError> {
        match Self::entry(id)?.get_password() {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError::Unavailable(e.to_string())),
        }
    }
    fn set(&self, id: Uuid, password: &str) -> Result<(), SecretError> {
        Self::entry(id)?
            .set_password(password)
            .map_err(|e| SecretError::Unavailable(e.to_string()))
    }
    fn delete(&self, id: Uuid) -> Result<(), SecretError> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError::Unavailable(e.to_string())),
        }
    }
}

/// Keeps passwords for this run only.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<Uuid, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, id: Uuid) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(&id).cloned())
    }
    fn set(&self, id: Uuid, password: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().insert(id, password.to_string());
        Ok(())
    }
    fn delete(&self, id: Uuid) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_set_get_delete() {
        let s = MemoryStore::default();
        let id = Uuid::new_v4();
        assert_eq!(s.get(id).unwrap(), None);
        s.set(id, "pw").unwrap();
        assert_eq!(s.get(id).unwrap().as_deref(), Some("pw"));
        s.delete(id).unwrap();
        assert_eq!(s.get(id).unwrap(), None);
        s.delete(id).unwrap();
    }
}
