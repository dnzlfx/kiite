//! Platform-standard data and cache directory layout for Psyonic.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;

/// Resolved filesystem paths for local database and disk caches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub library_db: PathBuf,
    pub cover_cache_dir: PathBuf,
    pub offline_audio_dir: PathBuf,
}

impl AppPaths {
    /// Builds [`AppPaths`] from explicit base data and cache directories.
    #[must_use]
    pub fn from_base_dirs(data_dir: &Path, cache_dir: &Path) -> Self {
        Self {
            library_db: data_dir.join("library.db"),
            cover_cache_dir: cache_dir.join("covers"),
            offline_audio_dir: cache_dir.join("audio"),
        }
    }
}

/// Resolves standard XDG / macOS / Windows directories for Psyonic.
///
/// # Errors
///
/// Returns an error string if the OS project directories cannot be determined.
pub fn resolve_app_paths() -> Result<AppPaths, String> {
    let dirs = ProjectDirs::from("dev", "psyonic", "Psyonic")
        .ok_or_else(|| String::from("could not resolve OS data/cache directories"))?;
    Ok(AppPaths::from_base_dirs(dirs.data_dir(), dirs.cache_dir()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_expected_subpaths() {
        let paths = AppPaths::from_base_dirs(Path::new("/tmp/data"), Path::new("/tmp/cache"));
        assert_eq!(paths.library_db, PathBuf::from("/tmp/data/library.db"));
        assert_eq!(paths.cover_cache_dir, PathBuf::from("/tmp/cache/covers"));
        assert_eq!(paths.offline_audio_dir, PathBuf::from("/tmp/cache/audio"));
    }
}
