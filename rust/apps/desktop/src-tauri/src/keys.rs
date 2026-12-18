//! Where the OpenRouter key lives.
//!
//! The key is stored in the system's credential store (service `autoessay`,
//! user `openrouter`) through the `keyring` crate: Credential Manager on
//! Windows, Keychain on macOS, the Secret Service (GNOME Keyring or KWallet)
//! on Linux. At run time it is looked up in this order: that store, then
//! `OPENROUTER_API_KEY` in the environment, then a `.env` file. No command
//! ever returns the key to the window; it only goes into the provider
//! registry's environment map.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

/// Credential Manager service name.
pub const SERVICE: &str = "autoessay";
/// Credential Manager user name.
pub const USER: &str = "openrouter";
/// The credential store's name, as people know it on this system.
#[cfg(target_os = "windows")]
pub const STORE_NAME: &str = "Windows Credential Manager";
/// The credential store's name, as people know it on this system.
#[cfg(target_os = "macos")]
pub const STORE_NAME: &str = "the macOS Keychain";
/// The credential store's name, as people know it on this system.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const STORE_NAME: &str = "the system keyring";

/// Environment variable the providers config reads.
pub const ENV_KEY: &str = "OPENROUTER_API_KEY";

/// A place to keep one secret. Tests use [`MemoryKeyStore`].
pub trait KeyStore: Send + Sync {
    /// The saved key, or `None` when nothing is saved.
    fn get(&self) -> Result<Option<String>, String>;
    /// Save or replace the key.
    fn set(&self, key: &str) -> Result<(), String>;
    /// Remove the key. Removing a key that isn't there is not an error.
    fn delete(&self) -> Result<(), String>;
}

/// The operating system's credential store (see [`STORE_NAME`]).
pub struct OsKeyStore;

impl OsKeyStore {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, USER).map_err(|e| e.to_string())
    }
}

impl KeyStore for OsKeyStore {
    fn get(&self) -> Result<Option<String>, String> {
        match Self::entry()?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn set(&self, key: &str) -> Result<(), String> {
        Self::entry()?.set_password(key).map_err(|e| e.to_string())
    }

    fn delete(&self) -> Result<(), String> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

/// An in-memory store for tests and for machines with no credential store.
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<Option<String>>);

impl KeyStore for MemoryKeyStore {
    fn get(&self) -> Result<Option<String>, String> {
        self.0.lock().map(|k| k.clone()).map_err(|e| e.to_string())
    }

    fn set(&self, key: &str) -> Result<(), String> {
        let mut slot = self.0.lock().map_err(|e| e.to_string())?;
        *slot = Some(key.to_string());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        let mut slot = self.0.lock().map_err(|e| e.to_string())?;
        *slot = None;
        Ok(())
    }
}

/// Where the active key came from. Settings shows this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    CredentialManager,
    Environment,
    DotEnv,
    None,
}

/// What the window may know about the key: whether one is set and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyStatus {
    pub present: bool,
    pub source: KeySource,
    /// Set when the credential store itself could not be read.
    pub store_error: Option<String>,
    /// The credential store's name on this system.
    pub store_name: &'static str,
    /// The `.env` file the app reads when the store can't be used.
    pub env_file: Option<String>,
}

/// The key and where it came from. Never serialized.
pub struct ResolvedKey {
    pub key: Option<String>,
    pub source: KeySource,
    pub store_error: Option<String>,
}

impl ResolvedKey {
    pub fn status(&self) -> KeyStatus {
        KeyStatus {
            present: self.key.is_some(),
            source: self.source,
            store_error: self.store_error.clone(),
            store_name: STORE_NAME,
            env_file: None,
        }
    }

    /// The environment map handed to `ProviderRegistry::load_with_env`.
    pub fn env_map(&self) -> HashMap<String, String> {
        let mut env = HashMap::new();
        if let Some(key) = &self.key {
            env.insert(ENV_KEY.to_string(), key.clone());
        }
        env
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Look the key up: credential store, then `env`, then the `.env` file at
/// `dotenv` (when given and present).
pub fn resolve_key(
    store: &dyn KeyStore,
    env: &HashMap<String, String>,
    dotenv: Option<&Path>,
) -> ResolvedKey {
    let (stored, store_error) = match store.get() {
        Ok(key) => (clean(key), None),
        Err(error) => (None, Some(error)),
    };
    if let Some(key) = stored {
        return ResolvedKey {
            key: Some(key),
            source: KeySource::CredentialManager,
            store_error,
        };
    }
    if let Some(key) = clean(env.get(ENV_KEY).cloned()) {
        return ResolvedKey {
            key: Some(key),
            source: KeySource::Environment,
            store_error,
        };
    }
    if let Some(path) = dotenv.filter(|p| p.is_file()) {
        if let Ok(iter) = dotenvy::from_path_iter(path) {
            for (name, value) in iter.flatten() {
                if name == ENV_KEY {
                    if let Some(key) = clean(Some(value)) {
                        return ResolvedKey {
                            key: Some(key),
                            source: KeySource::DotEnv,
                            store_error,
                        };
                    }
                }
            }
        }
    }
    ResolvedKey {
        key: None,
        source: KeySource::None,
        store_error,
    }
}

/// Basic shape check before saving: OpenRouter keys are one line with no
/// spaces. This catches a pasted sentence or an empty field, not a wrong key.
pub fn check_key_shape(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Paste your OpenRouter API key first.".into());
    }
    if key.chars().any(char::is_whitespace) || key.len() < 20 || key.len() > 512 {
        return Err("That doesn't look like an OpenRouter API key.".into());
    }
    Ok(key.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    const KEY: &str = "sk-or-v1-0000000000000000000000000000";

    #[test]
    fn credential_store_wins_over_env_and_dotenv() {
        let store = MemoryKeyStore::default();
        assert!(store.set(KEY).is_ok());
        let env = HashMap::from([(ENV_KEY.to_string(), "sk-env-key".to_string())]);
        let resolved = resolve_key(&store, &env, None);
        assert_eq!(resolved.source, KeySource::CredentialManager);
        assert_eq!(
            resolved.env_map().get(ENV_KEY).map(String::as_str),
            Some(KEY)
        );
    }

    #[test]
    fn env_then_dotenv_then_none() {
        let store = MemoryKeyStore::default();
        let env = HashMap::from([(ENV_KEY.to_string(), " sk-env-key ".to_string())]);
        let resolved = resolve_key(&store, &env, None);
        assert_eq!(resolved.source, KeySource::Environment);
        assert_eq!(resolved.key.as_deref(), Some("sk-env-key"));

        let dir = std::env::temp_dir().join(format!("autoessay-keys-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let dotenv = dir.join(".env");
        assert!(std::fs::write(&dotenv, "OTHER=1\nOPENROUTER_API_KEY=sk-dotenv-key\n").is_ok());
        let resolved = resolve_key(&store, &HashMap::new(), Some(&dotenv));
        assert_eq!(resolved.source, KeySource::DotEnv);
        assert_eq!(resolved.key.as_deref(), Some("sk-dotenv-key"));

        let resolved = resolve_key(&store, &HashMap::new(), Some(&dir.join("missing")));
        assert_eq!(resolved.status().source, KeySource::None);
        assert!(!resolved.status().present);
        assert!(resolved.env_map().is_empty());
    }

    #[test]
    fn delete_then_get_is_none() {
        let store = MemoryKeyStore::default();
        assert!(store.set(KEY).is_ok());
        assert!(store.delete().is_ok());
        assert!(store.delete().is_ok());
        assert_eq!(store.get().ok().flatten(), None);
    }

    #[test]
    fn the_status_never_carries_the_key() {
        let store = MemoryKeyStore::default();
        assert!(store.set(KEY).is_ok());
        let status = resolve_key(&store, &HashMap::new(), None).status();
        let json = serde_json::to_string(&status).unwrap_or_default();
        assert!(!json.contains(KEY));
        assert!(json.contains("credential_manager"));
    }

    #[test]
    fn key_shape() {
        assert!(check_key_shape("").is_err());
        assert!(check_key_shape("my key is this").is_err());
        assert_eq!(
            check_key_shape(&format!(" {KEY}\n")).ok().as_deref(),
            Some(KEY)
        );
    }
}
