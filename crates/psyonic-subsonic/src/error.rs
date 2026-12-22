//! Error types for the `OpenSubsonic` and `Navidrome` client.

use psyonic_core::CoreError;
use thiserror::Error;

/// Errors produced when building requests, authenticating, decoding responses, or streaming.
///
/// Security invariant: error messages MUST never contain passwords, tokens, salts, or raw URLs
/// with authentication query parameters.
#[derive(Debug, Error)]
pub enum SubsonicError {
    /// A URL could not be constructed or parsed.
    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    /// A core domain validation error occurred.
    #[error(transparent)]
    Core(#[from] CoreError),

    /// An `HTTP` request failed or returned an unexpected status code.
    #[error("HTTP request failed (status {status:?}): {message}")]
    Http {
        /// `HTTP` status code, if a response was received.
        status: Option<u16>,
        /// Sanitized error message with query secrets stripped.
        message: String,
    },

    /// The Subsonic server returned a `status = "failed"` envelope.
    #[error("Subsonic API error {code}: {message}")]
    Api {
        /// Subsonic numeric error code.
        code: u32,
        /// Server-supplied human-readable error message.
        message: String,
    },

    /// A server `JSON` response could not be decoded into the expected schema.
    #[error("failed to decode server response: {0}")]
    Decode(String),

    /// An `HTTP` `Range` / `Content-Range` response was missing, malformed, or out of bounds.
    #[error("invalid HTTP Range response: {0}")]
    InvalidRangeResponse(String),

    /// Random entropy generation failed while creating an auth salt.
    #[error("failed to generate random salt: {0}")]
    Entropy(String),

    /// A streaming I/O operation failed.
    #[error("I/O error: {0}")]
    Io(String),
}

impl SubsonicError {
    /// Returns `true` if this error represents an authentication or authorization failure
    /// (Subsonic codes `40`, `41`, or `50`).
    #[must_use]
    pub const fn is_auth_error(&self) -> bool {
        matches!(
            self,
            Self::Api {
                code: 40 | 41 | 50,
                ..
            }
        )
    }

    /// Converts a `reqwest::Error` into [`Self::Http`] while stripping any URL query parameters.
    #[must_use]
    pub fn from_reqwest(err: &reqwest::Error) -> Self {
        let status = err.status().map(|s| s.as_u16());
        // `without_url` avoids leaking `?u=...&t=...&s=...` into logs or UI messages.
        let message = if err.is_timeout() {
            String::from("request timed out")
        } else if err.is_connect() {
            String::from("connection failed")
        } else if err.is_body() {
            String::from("response body error")
        } else if err.is_decode() {
            String::from("response decode error")
        } else if let Some(code) = status {
            format!("unexpected HTTP status {code}")
        } else {
            String::from("transport error")
        };
        Self::Http { status, message }
    }
}
