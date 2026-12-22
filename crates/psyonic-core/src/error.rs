//! Domain error types for `psyonic-core`.

use std::error::Error;
use std::fmt;

/// Errors produced when validating core domain value objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// A required string field was empty or whitespace-only.
    EmptyField(&'static str),
    /// A server base URL was missing an `http://` or `https://` scheme or host.
    InvalidServerUrl(String),
    /// A byte range had `start >= end_exclusive`.
    InvalidByteRange { start: u64, end_exclusive: u64 },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField(field) => write!(f, "field `{field}` must not be empty"),
            Self::InvalidServerUrl(url) => write!(f, "invalid server URL: `{url}`"),
            Self::InvalidByteRange {
                start,
                end_exclusive,
            } => write!(
                f,
                "invalid byte range: start ({start}) must be less than end_exclusive ({end_exclusive})"
            ),
        }
    }
}

impl Error for CoreError {}
