//! Token+salt authentication (`Subsonic` 1.13+) and secret redaction helpers.

use std::fmt;

use md5::{Digest, Md5};
use psyonic_core::CoreError;
use url::Url;
use zeroize::Zeroizing;

use crate::error::SubsonicError;

/// Subsonic REST API version advertised by Psyonic.
pub const SUBSONIC_API_VERSION: &str = "1.16.1";

/// Client identifier sent in the `c` query parameter.
pub const CLIENT_NAME: &str = "Psyonic";

/// In-memory server credentials supplied from the OS keyring boundary.
///
/// The password is wrapped in [`Zeroizing`] and redacted in [`fmt::Debug`].
#[derive(Clone)]
pub struct Credentials {
    username: String,
    password: Zeroizing<String>,
}

impl Credentials {
    /// Creates validated credentials from a username and password.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::Core`] with [`CoreError::EmptyField`] if either `username` or
    /// `password` is empty/whitespace-only.
    pub fn new(
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, SubsonicError> {
        let username = username.into();
        if username.trim().is_empty() {
            return Err(CoreError::EmptyField("username").into());
        }

        let password = password.into();
        if password.is_empty() {
            return Err(CoreError::EmptyField("password").into());
        }

        Ok(Self {
            username: username.trim().to_owned(),
            password: Zeroizing::new(password),
        })
    }

    /// Returns the account username.
    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    /// Generates fresh token+salt authentication parameters for a request.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::Entropy`] if OS random bytes cannot be read.
    pub fn auth_params(&self) -> Result<AuthParams, SubsonicError> {
        AuthParams::generate(self)
    }

    /// Returns a redacted reference to the password for internal token computation.
    pub(crate) fn password_str(&self) -> &str {
        self.password.as_str()
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

/// Per-request Subsonic token+salt query parameters with redacted [`fmt::Debug`].
#[derive(Clone)]
pub struct AuthParams {
    username: String,
    token: Zeroizing<String>,
    salt: Zeroizing<String>,
}

impl AuthParams {
    /// Generates a random 16-byte hex salt and computes `MD5(password + salt)`.
    ///
    /// # Errors
    ///
    /// Returns [`SubsonicError::Entropy`] if OS random bytes cannot be read.
    pub fn generate(credentials: &Credentials) -> Result<Self, SubsonicError> {
        let salt = generate_salt()?;
        Ok(Self::with_salt(credentials, salt))
    }

    /// Builds authentication parameters with an explicit salt (useful for deterministic tests).
    #[must_use]
    pub fn with_salt(credentials: &Credentials, salt: impl Into<String>) -> Self {
        let salt = salt.into();
        let token = compute_token(credentials.password_str(), &salt);
        Self {
            username: credentials.username().to_owned(),
            token: Zeroizing::new(token),
            salt: Zeroizing::new(salt),
        }
    }

    /// Returns the 6 standard Subsonic query parameter pairs (`u`, `t`, `s`, `v`, `c`, `f`).
    #[must_use]
    pub fn query_pairs(&self) -> [(&'static str, &str); 6] {
        [
            ("u", self.username.as_str()),
            ("t", self.token.as_str()),
            ("s", self.salt.as_str()),
            ("v", SUBSONIC_API_VERSION),
            ("c", CLIENT_NAME),
            ("f", "json"),
        ]
    }
}

impl fmt::Debug for AuthParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthParams")
            .field("username", &self.username)
            .field("token", &"[REDACTED]")
            .field("salt", &"[REDACTED]")
            .field("api_version", &SUBSONIC_API_VERSION)
            .field("client", &CLIENT_NAME)
            .finish()
    }
}

/// Generates 16 random bytes from the OS CSPRNG and encodes them as lowercase hex (32 chars).
///
/// # Errors
///
/// Returns [`SubsonicError::Entropy`] if the OS random source fails.
pub fn generate_salt() -> Result<String, SubsonicError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|err| SubsonicError::Entropy(err.to_string()))?;
    Ok(hex::encode(bytes))
}

/// Computes the Subsonic token `hex(MD5(password + salt))` in lowercase hex.
#[must_use]
pub fn compute_token(password: &str, salt: &str) -> String {
    let mut combined = Zeroizing::new(String::with_capacity(password.len() + salt.len()));
    combined.push_str(password);
    combined.push_str(salt);
    let digest = Md5::digest(combined.as_bytes());
    hex::encode(digest)
}

/// Strips query parameters and fragments from a URL so auth secrets never appear in logs.
#[must_use]
pub fn redact_url_for_log(url: &Url) -> String {
    let mut sanitized = url.clone();
    sanitized.set_query(None);
    sanitized.set_fragment(None);
    sanitized.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_token_matches_subsonic_spec_vector() {
        // Canonical vector from the Subsonic API documentation.
        assert_eq!(
            compute_token("sesame", "c19b2d"),
            "26719a1196d2a940705a59634eb18eab"
        );
    }

    #[test]
    fn generate_salt_is_32_lowercase_hex_and_distinct() -> Result<(), SubsonicError> {
        let first = generate_salt()?;
        let second = generate_salt()?;
        assert_eq!(first.len(), 32);
        assert_eq!(second.len(), 32);
        assert!(
            first
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_ne!(first, second);
        Ok(())
    }

    #[test]
    fn debug_and_url_redaction_hide_secrets() -> Result<(), Box<dyn std::error::Error>> {
        let creds = Credentials::new("alice", "super-secret-password")?;
        let creds_dbg = format!("{creds:?}");
        assert!(creds_dbg.contains("alice"));
        assert!(!creds_dbg.contains("super-secret-password"));

        let params = AuthParams::with_salt(&creds, "c19b2d");
        let expected_token = compute_token("super-secret-password", "c19b2d");
        let params_dbg = format!("{params:?}");
        assert!(!params_dbg.contains("c19b2d"));
        assert!(!params_dbg.contains(&expected_token));

        let url = Url::parse("https://music.example.com/rest/ping.view?u=alice&t=abc&s=123#frag")?;
        assert_eq!(
            redact_url_for_log(&url),
            "https://music.example.com/rest/ping.view"
        );
        Ok(())
    }

    #[test]
    fn credentials_reject_empty_values() {
        assert!(matches!(
            Credentials::new("  ", "pw"),
            Err(SubsonicError::Core(CoreError::EmptyField("username")))
        ));
        assert!(matches!(
            Credentials::new("alice", ""),
            Err(SubsonicError::Core(CoreError::EmptyField("password")))
        ));
    }
}
