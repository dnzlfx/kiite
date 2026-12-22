//! Strongly typed identifiers shared across Psyonic crates.

use std::fmt;

macro_rules! define_id {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// Creates a new identifier from any string-like value.
            #[must_use]
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            /// Returns the underlying string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Returns `true` if the underlying identifier string is empty.
            #[must_use]
            pub fn is_empty(&self) -> bool {
                self.0.is_empty()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }
    };
}

define_id!(
    ServerId,
    "Unique identifier for a configured music server profile."
);
define_id!(
    ArtistId,
    "Unique identifier for an artist from a Subsonic-compatible server."
);
define_id!(
    AlbumId,
    "Unique identifier for an album from a Subsonic-compatible server."
);
define_id!(
    TrackId,
    "Unique identifier for a track from a Subsonic-compatible server."
);
define_id!(
    PlaylistId,
    "Unique identifier for a playlist from a Subsonic-compatible server."
);
define_id!(
    CoverArtId,
    "Unique identifier for cover artwork from a Subsonic-compatible server."
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_and_convert() {
        let server = ServerId::from("srv-1");
        let artist = ArtistId::from(String::from("art-1"));
        let album = AlbumId::new("alb-1");
        let track = TrackId::new("trk-001");
        let playlist = PlaylistId::new("pl-1");
        let cover = CoverArtId::new("");

        assert_eq!(server.as_ref(), "srv-1");
        assert_eq!(artist.to_string(), "art-1");
        assert_eq!(album.as_str(), "alb-1");
        assert_eq!(track.as_str(), "trk-001");
        assert_eq!(track.to_string(), "trk-001");
        assert_eq!(playlist.as_str(), "pl-1");
        assert!(!track.is_empty());
        assert!(cover.is_empty());
    }
}
