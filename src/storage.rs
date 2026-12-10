use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

const LEGACY_KV_FILES: &[&str] = &["prefs.json", "eq.json", "history.json"];

/// Native writes stay isolated from the existing Electron userData directory.
pub fn data_directory() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("ru", "Pohib", "Playlist Player")
        .context("could not resolve the application data directory")?;
    Ok(dirs.data_dir().join("native"))
}

/// Resolve the existing Electron userData location on Windows. Electron's
/// runtime name can differ from its display name, so check both known package
/// and product-name locations. An explicit override always takes precedence.
pub fn legacy_data_directory() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PLAYLIST_PLAYER_LEGACY_DATA") {
        return Some(PathBuf::from(path));
    }

    let app_data = PathBuf::from(std::env::var_os("APPDATA")?);
    let candidates = [
        app_data.join("playlist-player-desktop"),
        app_data.join("Playlist Player"),
    ];
    candidates
        .iter()
        .find(|path| path.join("data").join("library.json").is_file())
        .cloned()
        .or_else(|| candidates.into_iter().find(|path| path.is_dir()))
}

pub fn load_or_import_library(native_dir: &Path) -> Result<Vec<Value>> {
    fs::create_dir_all(native_dir)?;
    let native_file = native_dir.join("library.json");
    let Some(legacy_dir) = legacy_data_directory() else {
        return if native_file.exists() {
            read_library(&native_file)
        } else {
            Ok(Vec::new())
        };
    };
    import_library_from(&legacy_dir, native_dir)
}

/// Import the library and the remaining renderer KV documents from an explicit
/// legacy userData root. Existing native files always win; legacy files are
/// read-only and are never renamed, removed, or rewritten.
pub fn import_library_from(legacy_dir: &Path, native_dir: &Path) -> Result<Vec<Value>> {
    fs::create_dir_all(native_dir)?;
    let native_file = native_dir.join("library.json");

    let library = if native_file.exists() {
        read_library(&native_file)?
    } else {
        let legacy_file = legacy_dir.join("data").join("library.json");
        if !legacy_file.is_file() {
            Vec::new()
        } else {
            let library = read_library(&legacy_file).with_context(|| {
                format!("cannot import legacy library {}", legacy_file.display())
            })?;
            let bytes = fs::read(&legacy_file)?;
            atomic_write(&native_file, &bytes)?;
            tracing::info!(
                source = %legacy_file.display(),
                playlists = library.len(),
                "imported legacy library without modifying the original"
            );
            library
        }
    };

    import_legacy_kv(legacy_dir, native_dir)?;
    Ok(library)
}

/// Import settings, EQ configuration and playback history independently. This
/// keeps a partially migrated installation recoverable and makes retries safe.
fn import_legacy_kv(legacy_dir: &Path, native_dir: &Path) -> Result<()> {
    for name in LEGACY_KV_FILES {
        let source = legacy_dir.join("data").join(name);
        let destination = native_dir.join(name);
        if destination.exists() || !source.is_file() {
            continue;
        }
        let bytes = fs::read(&source)
            .with_context(|| format!("cannot read legacy state {}", source.display()))?;
        // Validate JSON before accepting an opaque state document.
        let _: Value = serde_json::from_slice(&bytes)
            .with_context(|| format!("invalid JSON in legacy state {}", source.display()))?;
        atomic_write(&destination, &bytes)?;
        tracing::info!(source = %source.display(), "imported legacy application state");
    }
    Ok(())
}

pub fn save_library(native_dir: &Path, library: &[Value]) -> Result<()> {
    fs::create_dir_all(native_dir)?;
    let bytes = serde_json::to_vec_pretty(library)?;
    atomic_write(&native_dir.join("library.json"), &bytes)
}

/// Read an optional JSON state document such as preferences or EQ settings.
pub fn load_state(native_dir: &Path, name: &str) -> Result<Option<Value>> {
    let path = native_dir.join(name);
    if !path.is_file() {
        return Ok(None);
    }
    let value = serde_json::from_slice(&fs::read(&path)?)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;
    Ok(Some(value))
}

/// Atomically persist an application state document without replacing unknown fields.
pub fn save_state(native_dir: &Path, name: &str, value: &Value) -> Result<()> {
    fs::create_dir_all(native_dir)?;
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write(&native_dir.join(name), &bytes)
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
    let backup = path.with_extension("json.bak");
    fs::write(&temp, bytes)?;

    // Windows rename does not replace an existing destination. Keep a rollback
    // copy so a failed replacement cannot destroy the last valid document.
    if path.exists() {
        if backup.exists() {
            fs::remove_file(&backup)?;
        }
        fs::rename(path, &backup)?;
    }
    if let Err(error) = fs::rename(&temp, path) {
        if backup.exists() && !path.exists() {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    if backup.exists() {
        fs::remove_file(backup)?;
    }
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
        assert_eq!(fs::read_to_string(path).unwrap(), r#"{"invalid":true}"#);
    }

    #[test]
    fn imports_settings_eq_and_history_without_touching_legacy_files() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            r#"[{"id":"favorites","tracks":[]}]"#,
        )
        .unwrap();
        let prefs = r#"{"theme":"custom","futurePreference":true}"#;
        let eq = r#"{"bands":[{"frequency":120,"gain":3.5}],"futureEq":7}"#;
        let history = r#"{"recent":["track-1"],"futureHistory":"keep"}"#;
        fs::write(legacy.join("data/prefs.json"), prefs).unwrap();
        fs::write(legacy.join("data/eq.json"), eq).unwrap();
        fs::write(legacy.join("data/history.json"), history).unwrap();

        import_library_from(&legacy, &native).unwrap();

        assert_eq!(
            fs::read_to_string(native.join("prefs.json")).unwrap(),
            prefs
        );
        assert_eq!(fs::read_to_string(native.join("eq.json")).unwrap(), eq);
        assert_eq!(
            fs::read_to_string(native.join("history.json")).unwrap(),
            history
        );
        assert_eq!(
            fs::read_to_string(legacy.join("data/prefs.json")).unwrap(),
            prefs
        );
        assert_eq!(fs::read_to_string(legacy.join("data/eq.json")).unwrap(), eq);
        assert_eq!(
            fs::read_to_string(legacy.join("data/history.json")).unwrap(),
            history
        );
    }

    #[test]
    fn imports_legacy_sidecars_even_when_native_library_already_exists() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::create_dir_all(&native).unwrap();
        fs::write(legacy.join("data/prefs.json"), r#"{"theme":"import-me"}"#).unwrap();
        fs::write(native.join("library.json"), r#"[{"id":"already-native"}]"#).unwrap();

        let library = import_library_from(&legacy, &native).unwrap();

        assert_eq!(library[0]["id"], "already-native");
        assert_eq!(
            fs::read_to_string(native.join("prefs.json")).unwrap(),
            r#"{"theme":"import-me"}"#
        );
    }

    #[test]
    fn preference_state_round_trips_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let value = json!({
            "themeChoice": 3,
            "coverAnimation": false,
            "spectrumFull": true,
            "futurePreference": {"preserve": true}
        });
        save_state(dir.path(), "prefs.json", &value).unwrap();
        assert_eq!(load_state(dir.path(), "prefs.json").unwrap(), Some(value));
        assert_eq!(load_state(dir.path(), "missing.json").unwrap(), None);
    }

    #[test]
    fn native_state_wins_and_legacy_sidecars_are_not_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::create_dir_all(&native).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            r#"[{"id":"legacy","tracks":[]}]"#,
        )
        .unwrap();
        fs::write(legacy.join("data/prefs.json"), r#"{"theme":"legacy"}"#).unwrap();
        fs::write(
            native.join("library.json"),
            r#"[{"id":"native","tracks":[]}]"#,
        )
        .unwrap();
        fs::write(native.join("prefs.json"), r#"{"theme":"native"}"#).unwrap();

        let library = import_library_from(&legacy, &native).unwrap();
        assert_eq!(library[0]["id"], "native");
        assert_eq!(
            fs::read_to_string(native.join("prefs.json")).unwrap(),
            r#"{"theme":"native"}"#
        );
    }
}
