//! Server profile, capability negotiation, connection status, and byte-range contracts.

use crate::error::CoreError;
use crate::ids::ServerId;

/// Non-secret connection metadata for a Subsonic-compatible music server.
///
/// Secrets (passwords, tokens, salts) MUST NEVER live in this struct; they belong exclusively
/// in the operating system keyring managed by `psyonic-desktop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerProfile {
    pub id: ServerId,
    pub name: String,
    pub base_url: String,
    pub username: String,
}

impl ServerProfile {
    /// Validates and constructs a new `ServerProfile`, normalizing trailing slashes off `base_url`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::EmptyField`] if `id`, `name`, or `username` is empty/whitespace-only,
    /// or [`CoreError::InvalidServerUrl`] if `base_url` does not start with `http://` or
    /// `https://` followed by a non-empty host.
    pub fn new(
        id: ServerId,
        name: impl Into<String>,
        base_url: impl Into<String>,
        username: impl Into<String>,
    ) -> Result<Self, CoreError> {
        if id.as_str().trim().is_empty() {
            return Err(CoreError::EmptyField("server_id"));
        }

        let name = name.into();
        if name.trim().is_empty() {
            return Err(CoreError::EmptyField("name"));
        }

        let username = username.into();
        if username.trim().is_empty() {
            return Err(CoreError::EmptyField("username"));
        }

        let raw_url = base_url.into();
        let trimmed_url = raw_url.trim().trim_end_matches('/');
        let rest = trimmed_url
            .strip_prefix("https://")
            .or_else(|| trimmed_url.strip_prefix("http://"));

        let Some(after_scheme) = rest else {
            return Err(CoreError::InvalidServerUrl(raw_url));
        };

        let host = after_scheme.split('/').next().unwrap_or_default();
        if host.is_empty() {
            return Err(CoreError::InvalidServerUrl(raw_url));
        }

        Ok(Self {
            id,
            name: name.trim().to_owned(),
            base_url: trimmed_url.to_owned(),
            username: username.trim().to_owned(),
        })
    }
}

/// Capabilities reported by an `OpenSubsonic` or `Navidrome` server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerCapabilities {
    pub api_version: String,
    pub server_type: Option<String>,
    pub server_version: Option<String>,
    pub open_subsonic: bool,
    pub supports_form_post: bool,
    pub supports_transcode_offset: bool,
}

/// Current connectivity state with the active music server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ConnectionStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    AuthFailed,
    Unreachable(String),
}

/// Half-open byte range `[start, end_exclusive)` used for `HTTP` Range streaming requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    start: u64,
    end_exclusive: u64,
}

impl ByteRange {
    /// Creates a validated non-empty half-open byte range.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::InvalidByteRange`] if `start >= end_exclusive`.
    pub const fn new(start: u64, end_exclusive: u64) -> Result<Self, CoreError> {
        if start >= end_exclusive {
            return Err(CoreError::InvalidByteRange {
                start,
                end_exclusive,
            });
        }
        Ok(Self {
            start,
            end_exclusive,
        })
    }

    /// Inclusive start byte offset.
    #[must_use]
    pub const fn start(self) -> u64 {
        self.start
    }

    /// Exclusive end byte offset.
    #[must_use]
    pub const fn end_exclusive(self) -> u64 {
        self.end_exclusive
    }

    /// Inclusive end byte offset (`end_exclusive - 1`).
    #[must_use]
    pub const fn end_inclusive(self) -> u64 {
        self.end_exclusive - 1
    }

    /// Number of bytes covered by this range.
    #[must_use]
    pub const fn len(self) -> u64 {
        self.end_exclusive - self.start
    }

    /// Returns `true` if the range has zero length (always `false` for validated ranges).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start == self.end_exclusive
    }

    /// Formats this range as an `HTTP` `Range` header value (e.g. `"bytes=0-1023"`).
    #[must_use]
    pub fn http_range_header(self) -> String {
        format!("bytes={}-{}", self.start, self.end_inclusive())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_profile_normalizes_trailing_slashes() -> Result<(), CoreError> {
        let profile = ServerProfile::new(
            ServerId::new("srv-1"),
            "  Home Navidrome  ",
            "https://music.example.com///",
            " alice ",
        )?;

        assert_eq!(profile.id.as_str(), "srv-1");
        assert_eq!(profile.name, "Home Navidrome");
        assert_eq!(profile.base_url, "https://music.example.com");
        assert_eq!(profile.username, "alice");
        Ok(())
    }

    #[test]
    fn server_profile_rejects_empty_fields() {
        assert_eq!(
            ServerProfile::new(ServerId::new("   "), "Name", "https://example.com", "alice"),
            Err(CoreError::EmptyField("server_id"))
        );
        assert_eq!(
            ServerProfile::new(ServerId::new("s1"), " ", "https://example.com", "alice"),
            Err(CoreError::EmptyField("name"))
        );
        assert_eq!(
            ServerProfile::new(ServerId::new("s1"), "Name", "https://example.com", ""),
            Err(CoreError::EmptyField("username"))
        );
    }

    #[test]
    fn server_profile_rejects_invalid_urls() {
        assert_eq!(
            ServerProfile::new(ServerId::new("s1"), "Name", "music.example.com", "alice"),
            Err(CoreError::InvalidServerUrl(String::from(
                "music.example.com"
            )))
        );
        assert_eq!(
            ServerProfile::new(ServerId::new("s1"), "Name", "https://", "alice"),
            Err(CoreError::InvalidServerUrl(String::from("https://")))
        );
        assert_eq!(
            ServerProfile::new(ServerId::new("s1"), "Name", "http:///path", "alice"),
            Err(CoreError::InvalidServerUrl(String::from("http:///path")))
        );
    }

    #[test]
    fn byte_range_formats_http_header_and_validates_bounds() -> Result<(), CoreError> {
        let range = ByteRange::new(1024, 2048)?;
        assert_eq!(range.start(), 1024);
        assert_eq!(range.end_exclusive(), 2048);
        assert_eq!(range.end_inclusive(), 2047);
        assert_eq!(range.len(), 1024);
        assert!(!range.is_empty());
        assert_eq!(range.http_range_header(), "bytes=1024-2047");

        assert_eq!(
            ByteRange::new(500, 500),
            Err(CoreError::InvalidByteRange {
                start: 500,
                end_exclusive: 500
            })
        );
        assert_eq!(
            ByteRange::new(600, 500),
            Err(CoreError::InvalidByteRange {
                start: 600,
                end_exclusive: 500
            })
        );
        Ok(())
    }
}
