use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Native writes stay isolated from the existing Electron userData directory.
pub fn data_directory() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("ru", "Pohib", "Playlist Player")
        .context("could not resolve the application data directory")?;
    Ok(dirs.data_dir().join("native"))
}

/// Resolve the existing Electron userData location on Windows. The override
/// supports users who changed the Electron data directory.
pub fn legacy_data_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PLAYLIST_PLAYER_LEGACY_DATA") {
        return Some(PathBuf::from(path));
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Playlist Player"))
}

pub fn load_or_import_library(native_dir: &Path) -> Result<Vec<Value>> {
    fs::create_dir_all(native_dir)?;
    let native_file = native_dir.join("library.json");
    if native_file.exists() {
        return read_library(&native_file);
    }
    let Some(legacy_dir) = legacy_data_directory() else {
        return Ok(Vec::new());
    };
    import_library_from(&legacy_dir, native_dir)
}

/// Import from an explicit legacy userData root. The original remains untouched.
pub fn import_library_from(legacy_dir: &Path, native_dir: &Path) -> Result<Vec<Value>> {
    fs::create_dir_all(native_dir)?;
    let native_file = native_dir.join("library.json");
    if native_file.exists() {
        return read_library(&native_file);
    }

    let legacy_file = legacy_dir.join("data").join("library.json");
    if !legacy_file.is_file() {
        return Ok(Vec::new());
    }

    let library = read_library(&legacy_file)
        .with_context(|| format!("cannot import legacy library {}", legacy_file.display()))?;
    let bytes = fs::read(&legacy_file)?;
    atomic_write(&native_file, &bytes)?;
    tracing::info!(
        source = %legacy_file.display(),
        playlists = library.len(),
        "imported legacy library without modifying the original"
    );
    Ok(library)
}

pub fn save_library(native_dir: &Path, library: &[Value]) -> Result<()> {
    fs::create_dir_all(native_dir)?;
    let bytes = serde_json::to_vec_pretty(library)?;
    atomic_write(&native_dir.join("library.json"), &bytes)
}

fn read_library(path: &Path) -> Result<Vec<Value>> {
    let value: Value = serde_json::from_slice(&fs::read(path)?)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    value
        .as_array()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("library root must be a JSON array: {}", path.display()))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(&temp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_directory_is_separate() {
        let path = data_directory().expect("data directory");
        assert!(path.ends_with("native"));
        assert!(path.to_string_lossy().to_lowercase().contains("playlist"));
    }

    #[test]
    fn round_trip_preserves_unknown_fields() {
        let dir = tempfile::tempdir().unwrap();
        let value = vec![json!({
            "id": "favorites",
            "futurePlaylistField": {"keep": true},
            "tracks": [{"id": "t1", "futureTrackField": [1, 2, 3]}]
        })];
        save_library(dir.path(), &value).unwrap();
        assert_eq!(load_or_import_library(dir.path()).unwrap(), value);
    }

    #[test]
    fn rejects_non_array_library_without_modifying_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("library.json");
        fs::write(&path, r#"{"invalid":true}"#).unwrap();
        assert!(load_or_import_library(dir.path()).is_err());
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            r#"{"invalid":true}"#
        );
    }
}
