//! OS keyring credential storage (`Secret Service`, `Keychain`, `Credential Manager`).
//!
//! Security invariant: passwords are NEVER written to plaintext config files or `SQLite`. If the
//! operating system keyring is unavailable, callers receive [`DesktopError::KeyringUnavailable`].

use std::collections::HashMap;
use std::fmt;
use std::sync::RwLock;

use keyring::{Entry, Error as KeyringError};
use psyonic_core::ServerId;
use zeroize::Zeroizing;

use crate::error::DesktopError;

/// Default service namespace used for storing Psyonic credentials in the OS keyring.
pub const KEYRING_SERVICE_NAME: &str = "dev.psyonic.music";

/// Zeroized password wrapper whose [`fmt::Debug`] implementation always redacts its value.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretPassword(Zeroizing<String>);

impl SecretPassword {
    /// Creates a validated non-empty secret password wrapper.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError::EmptyField`] if `secret` is empty.
    pub fn new(secret: impl Into<String>) -> Result<Self, DesktopError> {
        let value = secret.into();
        if value.is_empty() {
            return Err(DesktopError::EmptyField("password"));
        }
        Ok(Self(Zeroizing::new(value)))
    }

    /// Exposes the underlying secret strictly for authentication or keyring submission.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for SecretPassword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretPassword(\"[REDACTED]\")")
    }
}

/// Builds the canonical keyring account identifier `<server_id>@<username>`.
///
/// # Errors
///
/// Returns [`DesktopError::EmptyField`] if `server_id` or `username` is empty/whitespace-only.
pub fn keyring_account_key(server_id: &ServerId, username: &str) -> Result<String, DesktopError> {
    let sid = server_id.as_str().trim();
    if sid.is_empty() {
        return Err(DesktopError::EmptyField("server_id"));
    }
    let user = username.trim();
    if user.is_empty() {
        return Err(DesktopError::EmptyField("username"));
    }
    Ok(format!("{sid}@{user}"))
}

/// Abstraction for secure OS-backed credential storage.
pub trait CredentialStore: Send + Sync {
    /// Stores or overwrites the password for `(server_id, username)`.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError`] if validation fails or the credential store cannot be accessed.
    fn store_password(
        &self,
        server_id: &ServerId,
        username: &str,
        password: &SecretPassword,
    ) -> Result<(), DesktopError>;

    /// Loads the stored password for `(server_id, username)`, returning `Ok(None)` if absent.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError`] if validation fails or the credential store cannot be accessed.
    fn load_password(
        &self,
        server_id: &ServerId,
        username: &str,
    ) -> Result<Option<SecretPassword>, DesktopError>;

    /// Deletes the stored password for `(server_id, username)`. Missing entries are treated as ok.
    ///
    /// # Errors
    ///
    /// Returns [`DesktopError`] if validation fails or the credential store cannot be accessed.
    fn delete_password(&self, server_id: &ServerId, username: &str) -> Result<(), DesktopError>;
}

/// Production [`CredentialStore`] backed directly by the operating system keyring.
#[derive(Debug, Clone)]
pub struct OsKeyringStore {
    service: String,
}

impl Default for OsKeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl OsKeyringStore {
    /// Creates an [`OsKeyringStore`] using [`KEYRING_SERVICE_NAME`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            service: String::from(KEYRING_SERVICE_NAME),
        }
    }

    /// Creates an [`OsKeyringStore`] scoped to a custom service name.
    #[must_use]
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, server_id: &ServerId, username: &str) -> Result<Entry, DesktopError> {
        let account = keyring_account_key(server_id, username)?;
        Entry::new(&self.service, &account).map_err(map_keyring_error)
    }
}

impl CredentialStore for OsKeyringStore {
    fn store_password(
        &self,
        server_id: &ServerId,
        username: &str,
        password: &SecretPassword,
    ) -> Result<(), DesktopError> {
        let entry = self.entry(server_id, username)?;
        entry
            .set_password(password.expose_secret())
            .map_err(map_keyring_error)
    }

    fn load_password(
        &self,
        server_id: &ServerId,
        username: &str,
    ) -> Result<Option<SecretPassword>, DesktopError> {
        let entry = self.entry(server_id, username)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(SecretPassword::new(secret)?)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(err) => Err(map_keyring_error(err)),
        }
    }

    fn delete_password(&self, server_id: &ServerId, username: &str) -> Result<(), DesktopError> {
        let entry = self.entry(server_id, username)?;
        match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(err) => Err(map_keyring_error(err)),
        }
    }
}

fn map_keyring_error(err: KeyringError) -> DesktopError {
    match err {
        KeyringError::NoStorageAccess(inner) | KeyringError::PlatformFailure(inner) => {
            DesktopError::KeyringUnavailable(inner.to_string())
        }
        other => DesktopError::Keyring(other.to_string()),
    }
}

/// Deterministic in-memory [`CredentialStore`] for tests and headless verification.
#[derive(Debug, Default)]
pub struct InMemoryCredentialStore {
    entries: RwLock<HashMap<String, SecretPassword>>,
}

impl InMemoryCredentialStore {
    /// Creates an empty in-memory credential store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for InMemoryCredentialStore {
    fn store_password(
        &self,
        server_id: &ServerId,
        username: &str,
        password: &SecretPassword,
    ) -> Result<(), DesktopError> {
        let key = keyring_account_key(server_id, username)?;
        let mut guard = self
            .entries
            .write()
            .map_err(|_| DesktopError::Keyring(String::from("in-memory store lock poisoned")))?;
        guard.insert(key, password.clone());
        Ok(())
    }

    fn load_password(
        &self,
        server_id: &ServerId,
        username: &str,
    ) -> Result<Option<SecretPassword>, DesktopError> {
        let key = keyring_account_key(server_id, username)?;
        let guard = self
            .entries
            .read()
            .map_err(|_| DesktopError::Keyring(String::from("in-memory store lock poisoned")))?;
        Ok(guard.get(&key).cloned())
    }

    fn delete_password(&self, server_id: &ServerId, username: &str) -> Result<(), DesktopError> {
        let key = keyring_account_key(server_id, username)?;
        let mut guard = self
            .entries
            .write()
            .map_err(|_| DesktopError::Keyring(String::from("in-memory store lock poisoned")))?;
        guard.remove(&key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_password_redacts_debug_and_rejects_empty() -> Result<(), DesktopError> {
        assert!(matches!(
            SecretPassword::new(""),
            Err(DesktopError::EmptyField("password"))
        ));
        let secret = SecretPassword::new("top-secret-value")?;
        assert!(!format!("{secret:?}").contains("top-secret-value"));
        assert_eq!(secret.expose_secret(), "top-secret-value");
        Ok(())
    }

    #[test]
    fn account_key_validates_and_trims() -> Result<(), DesktopError> {
        assert_eq!(
            keyring_account_key(&ServerId::new(" srv-1 "), " alice ")?,
            "srv-1@alice"
        );
        assert!(matches!(
            keyring_account_key(&ServerId::new("  "), "alice"),
            Err(DesktopError::EmptyField("server_id"))
        ));
        assert!(matches!(
            keyring_account_key(&ServerId::new("srv-1"), "   "),
            Err(DesktopError::EmptyField("username"))
        ));
        Ok(())
    }

    #[test]
    fn in_memory_store_round_trips_and_deletes_idempotently() -> Result<(), DesktopError> {
        let store = InMemoryCredentialStore::new();
        let sid = ServerId::new("srv-1");
        assert_eq!(store.load_password(&sid, "alice")?, None);

        let pw1 = SecretPassword::new("first-pass")?;
        store.store_password(&sid, "alice", &pw1)?;
        assert_eq!(store.load_password(&sid, "alice")?, Some(pw1));

        let pw2 = SecretPassword::new("second-pass")?;
        store.store_password(&sid, "alice", &pw2)?;
        assert_eq!(store.load_password(&sid, "alice")?, Some(pw2));

        store.delete_password(&sid, "alice")?;
        assert_eq!(store.load_password(&sid, "alice")?, None);
        // Deleting a missing entry succeeds idempotently.
        store.delete_password(&sid, "alice")?;
        Ok(())
    }
}
