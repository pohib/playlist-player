use anyhow::{Context, Result};
use lofty::{prelude::*, probe::Probe};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "alac", "ogg", "opus",
];

#[derive(Clone, Debug)]
pub struct AudioMetadata {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub duration: u64,
    pub cover_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FolderGroup {
    pub name: String,
    pub files: Vec<PathBuf>,
}

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDIO_EXTENSIONS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

fn cover_extension(mime: &str) -> &'static str {
    let mime = mime.to_ascii_lowercase();
    if mime.contains("png") {
        "png"
    } else if mime.contains("webp") {
        "webp"
    } else {
        "jpg"
    }
}

/// Store artwork by content hash so repeated imports and tracks sharing the
/// same embedded image reuse one file instead of creating UUID duplicates.
fn write_cover(covers_dir: &Path, data: &[u8], mime: &str) -> Result<PathBuf> {
    let digest = format!("{:x}", Sha256::digest(data));
    let cover = covers_dir.join(format!("{digest}.{}", cover_extension(mime)));
    if cover.is_file() {
        return Ok(cover);
    }

    // Write to a unique temporary file and publish only a complete image.
    // Another importer may win the same content-addressed destination race.
    let temporary = covers_dir.join(format!(".{digest}.{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, data)
        .with_context(|| format!("cannot write temporary cover {}", temporary.display()))?;
    match fs::rename(&temporary, &cover) {
        Ok(()) => {}
        Err(error) if cover.is_file() => {
            let _ = fs::remove_file(&temporary);
            tracing::debug!(path = %cover.display(), %error, "reused concurrently cached artwork");
        }
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(error).with_context(|| format!("cannot publish cover {}", cover.display()));
        }
    }
    Ok(cover)
}

fn filename_metadata(path: &Path) -> (String, String) {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Без названия");
    let mut parts = name.splitn(2, " - ");
    match (parts.next(), parts.next()) {
        (Some(artist), Some(title)) if !artist.trim().is_empty() && !title.trim().is_empty() => {
            (title.trim().to_owned(), artist.trim().to_owned())
        }
        _ => (name.to_owned(), "Неизвестный исполнитель".to_owned()),
    }
}

pub fn read_metadata(path: &Path, covers_dir: &Path) -> Result<AudioMetadata> {
    let canonical = fs::canonicalize(path)
        .with_context(|| format!("cannot resolve audio file {}", path.display()))?;
    if !canonical.is_file() || !is_audio_file(&canonical) {
        anyhow::bail!("unsupported audio file: {}", canonical.display());
    }
    fs::create_dir_all(covers_dir)?;
    let (mut title, mut artist) = filename_metadata(&canonical);
    let mut duration = 0;
    let mut cover_path = None;

    if let Ok(tagged) = Probe::open(&canonical).and_then(|probe| probe.read()) {
        duration = tagged.properties().duration().as_secs_f64().round() as u64;
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(value) = tag
                .get_string(&ItemKey::TrackTitle)
                .filter(|s| !s.trim().is_empty())
            {
                title = value.trim().to_owned();
            }
            if let Some(value) = tag
                .get_string(&ItemKey::TrackArtist)
                .filter(|s| !s.trim().is_empty())
            {
                artist = value.trim().to_owned();
            }
            if let Some(picture) = tag.pictures().first() {
                let mime = picture
                    .mime_type()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                let cover = write_cover(covers_dir, picture.data(), &mime)?;
                cover_path = Some(cover.to_string_lossy().into_owned());
            }
        }
    }

    Ok(AudioMetadata {
        path: canonical.to_string_lossy().into_owned(),
        title,
        artist,
        duration,
        cover_path,
    })
}

pub fn scan_folder(root: &Path) -> Result<Vec<FolderGroup>> {
    let root = fs::canonicalize(root)
        .with_context(|| format!("cannot resolve folder {}", root.display()))?;
    if !root.is_dir() {
        anyhow::bail!("not a directory: {}", root.display());
    }
    let mut groups: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(path = %dir.display(), %error, "skipping unreadable music folder");
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(_) => continue,
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && is_audio_file(&path) {
                if let Some(parent) = path.parent() {
                    groups.entry(parent.to_path_buf()).or_default().push(path);
                }
            }
        }
    }
    let mut result = Vec::with_capacity(groups.len());
    for (folder, mut files) in groups {
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        let name = folder
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Музыка")
            .to_owned();
        result.push(FolderGroup { name, files });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_audio_extensions_case_insensitively() {
        assert!(is_audio_file(Path::new("Track.MP3")));
        assert!(is_audio_file(Path::new("Track.flac")));
        assert!(!is_audio_file(Path::new("cover.jpg")));
        assert!(!is_audio_file(Path::new("notes.txt")));
    }

    #[test]
    fn embedded_artwork_cache_is_content_addressed_and_reused() {
        let directory = tempfile::tempdir().unwrap();
        let image = b"same embedded image bytes";
        let first = write_cover(directory.path(), image, "image/jpeg").unwrap();
        let second = write_cover(directory.path(), image, "image/jpeg").unwrap();

        assert_eq!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), image);
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            1,
            "re-importing identical artwork must not create another cache file"
        );
    }

    #[test]
    fn embedded_artwork_cache_separates_different_images() {
        let directory = tempfile::tempdir().unwrap();
        let first = write_cover(directory.path(), b"first image", "image/jpeg").unwrap();
        let second = write_cover(directory.path(), b"second image", "image/jpeg").unwrap();

        assert_ne!(first, second);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 2);
    }

    #[test]
    fn filename_fallback_splits_artist_and_title_once() {
        assert_eq!(
            filename_metadata(Path::new("Artist - Song - Live.mp3")),
            ("Song - Live".to_owned(), "Artist".to_owned())
        );
        assert_eq!(
            filename_metadata(Path::new("Unknown.mp3")),
            ("Unknown".to_owned(), "Неизвестный исполнитель".to_owned())
        );
    }
}
