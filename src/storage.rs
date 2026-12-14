use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

const LEGACY_KV_FILES: &[&str] = &["prefs.json", "eq.json", "history.json"];

/// Native writes stay isolated from the existing Electron userData directory.
pub fn is_managed_file(root: &Path, path: &Path) -> bool {
    let Ok(canonical_root) = fs::canonicalize(root) else {
        return false;
    };
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.file_type().is_file() {
        return false;
    }
    let Ok(canonical) = fs::canonicalize(path) else {
        return false;
    };
    if !canonical.starts_with(&canonical_root) || canonical == canonical_root {
        return false;
    }
    let Some(name) = canonical.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    !name.starts_with('.')
        && !name.ends_with(".part")
        && !name.ends_with(".tmp")
        && !name.ends_with(".hls.part")
}

/// Copy a managed offline audio file into the destination playlist directory.
/// External local files and unsafe paths are deliberately left shared and untouched.
pub fn copy_managed_file(
    root: &Path,
    source: &Path,
    destination_playlist_id: &str,
    destination_track_id: &str,
) -> Result<Option<PathBuf>> {
    let valid_component = |value: &str| {
        !value.is_empty()
            && value.len() <= 200
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    };
    if !valid_component(destination_playlist_id) || !valid_component(destination_track_id) {
        return Ok(None);
    }
    if !is_managed_file(root, source) {
        return Ok(None);
    }
    let canonical_source = fs::canonicalize(source)
        .with_context(|| format!("cannot resolve source audio {}", source.display()))?;
    let extension = canonical_source
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 10
                && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .context("managed audio file has no safe extension")?;
    let destination_dir = root.join(destination_playlist_id);
    fs::create_dir_all(&destination_dir)
        .with_context(|| format!("cannot create {}", destination_dir.display()))?;
    let destination = destination_dir.join(format!("{destination_track_id}.{extension}"));
    if destination.exists() {
        if is_managed_file(root, &destination) {
            return Ok(Some(destination));
        }
        anyhow::bail!("destination audio path already exists and is not a managed file");
    }
    let temporary = destination_dir.join(format!(
        ".{destination_track_id}.{}.part",
        uuid::Uuid::new_v4()
    ));
    let result = (|| -> Result<()> {
        fs::copy(&canonical_source, &temporary)
            .with_context(|| format!("cannot copy managed audio {}", canonical_source.display()))?;
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&temporary)?
            .sync_all()
            .context("cannot flush copied audio")?;
        fs::rename(&temporary, &destination)
            .with_context(|| format!("cannot publish {}", destination.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    Ok(Some(destination))
}

/// Remove one regular file only when it is inside a managed application directory.
/// External music files, symlinks, directories and temporary files are never deleted.
pub fn remove_managed_file(root: &Path, path: &Path) -> Result<bool> {
    let Ok(canonical_root) = fs::canonicalize(root) else {
        return Ok(false);
    };
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(error).with_context(|| format!("cannot inspect {}", path.display()))
        }
    };
    if !metadata.file_type().is_file() {
        return Ok(false);
    }
    let canonical = fs::canonicalize(path)
        .with_context(|| format!("cannot resolve managed file {}", path.display()))?;
    if !canonical.starts_with(&canonical_root) || canonical == canonical_root {
        return Ok(false);
    }
    let Some(name) = canonical.file_name().and_then(|name| name.to_str()) else {
        return Ok(false);
    };
    if name.starts_with('.')
        || name.ends_with(".part")
        || name.ends_with(".tmp")
        || name.ends_with(".hls.part")
    {
        return Ok(false);
    }
    fs::remove_file(&canonical)
        .with_context(|| format!("cannot remove managed file {}", canonical.display()))?;
    Ok(true)
}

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
    let mut library = library;
    if import_legacy_offline_assets(legacy_dir, native_dir, &mut library)? {
        save_library(native_dir, &library)?;
    }
    Ok(library)
}

const LEGACY_AUDIO_EXTENSIONS: &[&str] = &[
    "aac", "aif", "aiff", "alac", "flac", "m4a", "mp3", "ogg", "opus", "wav",
];

fn safe_path_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

const LEGACY_IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif"];

/// Copy one legacy artwork reference only when it resolves to a regular file
/// inside Electron's userData tree. Symlinks and external paths are ignored.
fn import_legacy_cover(
    source_value: &str,
    legacy_root: &Path,
    native_dir: &Path,
    key: &str,
) -> Result<Option<String>> {
    let source = PathBuf::from(source_value);
    let Ok(root) = legacy_root.canonicalize() else {
        return Ok(None);
    };
    let Ok(source_meta) = fs::symlink_metadata(&source) else {
        return Ok(None);
    };
    if !source_meta.is_file() || source_meta.file_type().is_symlink() {
        return Ok(None);
    }
    let Ok(canonical_source) = source.canonicalize() else {
        return Ok(None);
    };
    if !canonical_source.starts_with(&root) {
        return Ok(None);
    }
    let Some(extension) = canonical_source
        .extension()
        .and_then(|value| value.to_str())
    else {
        return Ok(None);
    };
    let extension = extension.to_ascii_lowercase();
    if !LEGACY_IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        return Ok(None);
    }

    let covers = native_dir.join("covers");
    fs::create_dir_all(&covers)?;
    let destination = covers.join(format!("{key}.{extension}"));
    if !destination.is_file() {
        let temporary = destination.with_extension(format!("{extension}.importing"));
        fs::copy(&canonical_source, &temporary).with_context(|| {
            format!("cannot copy legacy artwork {}", canonical_source.display())
        })?;
        if let Err(error) = fs::rename(&temporary, &destination) {
            let _ = fs::remove_file(&temporary);
            if !destination.is_file() {
                return Err(error).with_context(|| {
                    format!("cannot finalize imported artwork {}", destination.display())
                });
            }
        }
    }
    Ok(Some(destination.to_string_lossy().into_owned()))
}

/// Copy Electron's downloaded playlist files into the isolated native store.
/// The legacy directory is read-only: files are never moved, renamed or
/// deleted. Existing native files always win, making the operation retry-safe.
fn import_legacy_offline_assets(
    legacy_dir: &Path,
    native_dir: &Path,
    library: &mut [Value],
) -> Result<bool> {
    let legacy_playlists = legacy_dir.join("Playlists");
    if !legacy_playlists.is_dir() {
        return Ok(false);
    }

    let native_downloads = native_dir.join("downloads");
    let mut changed = false;

    for playlist in library {
        // Own the identifier before mutably borrowing the JSON object.
        let Some(playlist_id) = playlist
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            continue;
        };
        if !safe_path_component(&playlist_id) {
            tracing::warn!(playlist_id, "skipping unsafe legacy playlist id");
            continue;
        }

        if let Some(old_cover) = playlist.get("customCover").and_then(Value::as_str) {
            if let Some(new_cover) = import_legacy_cover(
                old_cover,
                legacy_dir,
                native_dir,
                &format!("playlist-{playlist_id}"),
            )? {
                if old_cover != new_cover {
                    playlist["customCover"] = Value::String(new_cover);
                    changed = true;
                }
            }
        }

        let Some(tracks) = playlist.get_mut("tracks").and_then(Value::as_array_mut) else {
            continue;
        };

        let source_dir = legacy_playlists.join(&playlist_id);

        for track in tracks {
            let Some(track_id) = track.get("id").and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            if !safe_path_component(&track_id) {
                continue;
            }

            for field in ["coverPath", "customCoverPath"] {
                if let Some(old_cover) = track.get(field).and_then(Value::as_str) {
                    if let Some(new_cover) = import_legacy_cover(
                        old_cover,
                        legacy_dir,
                        native_dir,
                        &format!("track-{playlist_id}-{track_id}-{field}"),
                    )? {
                        if old_cover != new_cover {
                            track[field] = Value::String(new_cover);
                            changed = true;
                        }
                    }
                }
            }

            // Artwork can live outside the audio cache directory. Preserve it
            // even when this playlist has no downloaded tracks yet.
            if !source_dir.is_dir() {
                continue;
            }

            let current_path = track
                .get("localPath")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            if let Some(path) = current_path.as_ref().filter(|path| path.is_file()) {
                // Never replace a valid external/local music file. Only copy a
                // file from Electron's own playlist cache into native storage.
                if path.starts_with(native_dir) || !path.starts_with(&legacy_playlists) {
                    continue;
                }
            }

            let source = match fs::read_dir(&source_dir) {
                Ok(entries) => entries.flatten().find_map(|entry| {
                    let path = entry.path();
                    let kind = entry.file_type().ok()?;
                    if !kind.is_file() || kind.is_symlink() {
                        return None;
                    }
                    let stem = path.file_stem()?.to_str()?;
                    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
                    (stem == track_id && LEGACY_AUDIO_EXTENSIONS.contains(&extension.as_str()))
                        .then_some(path)
                }),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    tracing::warn!(path = %source_dir.display(), %error, "cannot inspect legacy playlist cache");
                    None
                }
            };
            let Some(source) = source else {
                continue;
            };

            let destination_dir = native_downloads.join(&playlist_id);
            fs::create_dir_all(&destination_dir)?;
            let destination = destination_dir.join(
                source
                    .file_name()
                    .context("legacy audio file has no filename")?,
            );
            if !destination.exists() {
                let temporary = destination.with_extension(format!(
                    "{}.importing",
                    destination
                        .extension()
                        .and_then(|value| value.to_str())
                        .unwrap_or("audio")
                ));
                fs::copy(&source, &temporary)
                    .with_context(|| format!("cannot copy legacy audio {}", source.display()))?;
                if let Err(error) = fs::rename(&temporary, &destination) {
                    let _ = fs::remove_file(&temporary);
                    if !destination.is_file() {
                        return Err(error).with_context(|| {
                            format!("cannot finalize imported audio {}", destination.display())
                        });
                    }
                }
            }

            let native_path = destination.to_string_lossy().into_owned();
            if track.get("localPath").and_then(Value::as_str) != Some(native_path.as_str()) {
                track["localPath"] = Value::String(native_path);
                changed = true;
            }
        }
    }

    Ok(changed)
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
    fn managed_audio_copy_uses_destination_playlist_and_never_touches_external_source() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("downloads");
        let source_dir = root.join("source");
        std::fs::create_dir_all(&source_dir).unwrap();
        let source = source_dir.join("old-id.mp3");
        std::fs::write(&source, b"audio-bytes").unwrap();

        let copied = copy_managed_file(&root, &source, "destination", "new-id")
            .unwrap()
            .unwrap();
        assert_eq!(copied, root.join("destination").join("new-id.mp3"));
        assert_eq!(std::fs::read(&copied).unwrap(), b"audio-bytes");
        assert_eq!(std::fs::read(&source).unwrap(), b"audio-bytes");
        assert!(copy_managed_file(&root, &source, "../outside", "escape")
            .unwrap()
            .is_none());

        let external = directory.path().join("outside.mp3");
        std::fs::write(&external, b"external").unwrap();
        assert!(
            copy_managed_file(&root, &external, "destination", "external-id")
                .unwrap()
                .is_none()
        );
        assert_eq!(std::fs::read(external).unwrap(), b"external");
    }

    #[test]
    fn managed_file_removal_never_deletes_external_files_or_symlinks() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("managed");
        fs::create_dir_all(&root).unwrap();
        let managed = root.join("cover.png");
        let external = directory.path().join("music.mp3");
        fs::write(&managed, b"cover").unwrap();
        fs::write(&external, b"audio").unwrap();

        assert!(!remove_managed_file(&root, &external).unwrap());
        assert!(external.is_file());
        assert!(remove_managed_file(&root, &managed).unwrap());
        assert!(!managed.exists());
    }

    #[cfg(unix)]
    #[test]
    fn managed_file_removal_rejects_symlink_files() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("managed");
        fs::create_dir_all(&root).unwrap();
        let external = directory.path().join("external.png");
        fs::write(&external, b"cover").unwrap();
        let linked = root.join("linked.png");
        symlink(&external, &linked).unwrap();

        assert!(!remove_managed_file(&root, &linked).unwrap());
        assert!(external.is_file());
        assert!(linked.exists());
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
    fn imports_legacy_playlist_audio_without_modifying_electron_files() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        let legacy_playlist = legacy.join("Playlists").join("playlist-1");
        fs::create_dir_all(&legacy_playlist).unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            r#"[{"id":"playlist-1","tracks":[{"id":"track-1","source":"yandex"}]}]"#,
        )
        .unwrap();
        let legacy_audio = legacy_playlist.join("track-1.mp3");
        fs::write(&legacy_audio, b"legacy-audio").unwrap();

        let library = import_library_from(&legacy, &native).unwrap();
        let imported = native.join("downloads/playlist-1/track-1.mp3");

        assert_eq!(fs::read(&imported).unwrap(), b"legacy-audio");
        assert_eq!(
            PathBuf::from(library[0]["tracks"][0]["localPath"].as_str().unwrap()),
            imported
        );
        assert_eq!(fs::read(&legacy_audio).unwrap(), b"legacy-audio");
        assert!(legacy_audio.is_file());
    }

    #[test]
    fn imports_legacy_playlist_and_track_artwork_without_touching_sources() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        let legacy_playlist = legacy.join("Playlists").join("playlist-art");
        let legacy_covers = legacy.join("covers");
        fs::create_dir_all(&legacy_playlist).unwrap();
        fs::create_dir_all(&legacy_covers).unwrap();
        let playlist_cover = legacy_covers.join("playlist.png");
        let track_cover = legacy_playlist.join("track-cover.jpg");
        fs::write(&playlist_cover, b"playlist-cover").unwrap();
        fs::write(&track_cover, b"track-cover").unwrap();
        let library = json!([{
            "id": "playlist-art",
            "customCover": playlist_cover.to_string_lossy(),
            "tracks": [{
                "id": "track-art",
                "coverPath": track_cover.to_string_lossy(),
                "customCoverPath": track_cover.to_string_lossy()
            }]
        }]);
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            serde_json::to_vec(&library).unwrap(),
        )
        .unwrap();

        let imported = import_library_from(&legacy, &native).unwrap();
        let playlist_cover_path = PathBuf::from(imported[0]["customCover"].as_str().unwrap());
        let track_cover_path =
            PathBuf::from(imported[0]["tracks"][0]["coverPath"].as_str().unwrap());
        let custom_track_cover_path = PathBuf::from(
            imported[0]["tracks"][0]["customCoverPath"]
                .as_str()
                .unwrap(),
        );

        assert_eq!(fs::read(playlist_cover_path).unwrap(), b"playlist-cover");
        assert_eq!(fs::read(track_cover_path).unwrap(), b"track-cover");
        assert_eq!(fs::read(custom_track_cover_path).unwrap(), b"track-cover");
        assert!(playlist_cover.is_file());
        assert!(track_cover.is_file());
    }

    #[test]
    fn legacy_artwork_import_rejects_files_outside_user_data_root() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        let external = root.path().join("external.png");
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(&external, b"private-external-artwork").unwrap();
        fs::write(
            legacy.join("data/library.json"),
            serde_json::to_vec(&json!([{
                "id": "playlist-1",
                "customCover": external.to_string_lossy(),
                "tracks": []
            }]))
            .unwrap(),
        )
        .unwrap();

        let imported = import_library_from(&legacy, &native).unwrap();

        assert_eq!(
            imported[0]["customCover"],
            external.to_string_lossy().as_ref()
        );
        assert!(!native.join("covers").exists());
        assert_eq!(fs::read(external).unwrap(), b"private-external-artwork");
    }

    #[test]
    fn imports_track_artwork_even_without_a_downloaded_playlist_directory() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        let covers = legacy.join("covers");
        fs::create_dir_all(&covers).unwrap();
        let cover = covers.join("track.png");
        fs::write(&cover, b"artwork").unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            serde_json::to_vec(&json!([{
                "id": "playlist-without-cache",
                "tracks": [{
                    "id": "track-1",
                    "customCoverPath": cover.to_string_lossy()
                }]
            }]))
            .unwrap(),
        )
        .unwrap();

        let imported = import_library_from(&legacy, &native).unwrap();
        let imported_cover = PathBuf::from(
            imported[0]["tracks"][0]["customCoverPath"]
                .as_str()
                .unwrap(),
        );

        assert_eq!(fs::read(imported_cover).unwrap(), b"artwork");
        assert!(cover.is_file());
        assert!(!native.join("downloads").exists());
    }

    #[test]
    fn native_offline_file_wins_and_legacy_cache_import_is_idempotent() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        let legacy_playlist = legacy.join("Playlists").join("playlist-1");
        let native_playlist = native.join("downloads/playlist-1");
        fs::create_dir_all(&legacy_playlist).unwrap();
        fs::create_dir_all(&native_playlist).unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            r#"[{"id":"playlist-1","tracks":[{"id":"track-1","localPath":"C:/old/track-1.mp3"}]}]"#,
        )
        .unwrap();
        fs::write(legacy_playlist.join("track-1.mp3"), b"legacy").unwrap();
        fs::write(native_playlist.join("track-1.mp3"), b"native").unwrap();

        let first = import_library_from(&legacy, &native).unwrap();
        let second = import_library_from(&legacy, &native).unwrap();
        let imported = native_playlist.join("track-1.mp3");

        assert_eq!(fs::read(imported).unwrap(), b"native");
        assert_eq!(first, second);
    }

    #[test]
    fn legacy_offline_import_rejects_path_traversal_ids() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("legacy");
        let native = root.path().join("native");
        fs::create_dir_all(legacy.join("Playlists")).unwrap();
        fs::create_dir_all(legacy.join("data")).unwrap();
        fs::write(
            legacy.join("data/library.json"),
            r#"[{"id":"../outside","tracks":[{"id":"../../secret"}]}]"#,
        )
        .unwrap();

        let library = import_library_from(&legacy, &native).unwrap();

        assert_eq!(library[0]["id"], "../outside");
        assert!(!native.join("downloads").exists());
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
