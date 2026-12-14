use anyhow::{Context, Result};
use lofty::{prelude::*, probe::Probe};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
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

/// Decode embedded artwork and normalize it to PNG. Provider tags frequently
/// report missing or incorrect MIME types; decoding the payload is more reliable
/// than choosing an extension from metadata alone.
fn normalize_cover(data: &[u8]) -> Result<Vec<u8>> {
    const MAX_EMBEDDED_COVER_BYTES: usize = 32 * 1024 * 1024;
    const MAX_COVER_DIMENSION: u32 = 8_192;
    const MAX_COVER_PIXELS: u64 = 32 * 1024 * 1024;
    if data.is_empty() || data.len() > MAX_EMBEDDED_COVER_BYTES {
        anyhow::bail!("embedded artwork is empty or exceeds the 32 MiB limit");
    }
    let decoded =
        image::load_from_memory(data).context("unsupported or corrupt embedded artwork")?;
    let (width, height) = (decoded.width(), decoded.height());
    if width == 0
        || height == 0
        || width > MAX_COVER_DIMENSION
        || height > MAX_COVER_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_COVER_PIXELS
    {
        anyhow::bail!("embedded artwork dimensions exceed the supported limit");
    }
    let mut png = std::io::Cursor::new(Vec::new());
    decoded
        .write_to(&mut png, image::ImageFormat::Png)
        .context("could not normalize embedded artwork to PNG")?;
    Ok(png.into_inner())
}

/// Import an image selected by the user into the managed artwork cache.
/// Symlinks and oversized source files are rejected before decoding.
pub fn import_cover(source: &Path, covers_dir: &Path) -> Result<String> {
    const MAX_SOURCE_BYTES: u64 = 32 * 1024 * 1024;
    let metadata = fs::symlink_metadata(source)
        .with_context(|| format!("cannot inspect cover image {}", source.display()))?;
    if !metadata.file_type().is_file() || metadata.len() == 0 || metadata.len() > MAX_SOURCE_BYTES {
        anyhow::bail!("cover image is not a regular file or exceeds the 32 MiB limit");
    }
    let bytes = fs::read(source)
        .with_context(|| format!("cannot read cover image {}", source.display()))?;
    fs::create_dir_all(covers_dir)?;
    let destination = write_cover(covers_dir, &bytes)?;
    Ok(destination.to_string_lossy().into_owned())
}

/// Store normalized artwork by content hash so equivalent PNG/JPEG/WebP/GIF
/// covers reuse one file and Slint receives a predictable, supported format.
fn write_cover(covers_dir: &Path, data: &[u8]) -> Result<PathBuf> {
    let data = normalize_cover(data)?;
    let digest = format!("{:x}", Sha256::digest(&data));
    let cover = covers_dir.join(format!("{digest}.png"));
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
                match write_cover(covers_dir, picture.data()) {
                    Ok(cover) => cover_path = Some(cover.to_string_lossy().into_owned()),
                    Err(error) => {
                        tracing::warn!(%error, %mime, path = %canonical.display(), "ignoring invalid embedded artwork while retaining audio track")
                    }
                }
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

/// Compare filenames like a desktop file picker: numeric runs are ordered
/// by value ("Track 2" before "Track 10"), and letter case is ignored.
fn natural_filename_cmp(left: &str, right: &str) -> Ordering {
    let left_lower = left.to_lowercase();
    let right_lower = right.to_lowercase();
    let mut left = left_lower.chars().peekable();
    let mut right = right_lower.chars().peekable();

    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let mut left_digits = String::new();
                let mut right_digits = String::new();
                while left.peek().is_some_and(char::is_ascii_digit) {
                    if let Some(digit) = left.next() {
                        left_digits.push(digit);
                    }
                }
                while right.peek().is_some_and(char::is_ascii_digit) {
                    if let Some(digit) = right.next() {
                        right_digits.push(digit);
                    }
                }
                let left_significant = left_digits.trim_start_matches('0');
                let right_significant = right_digits.trim_start_matches('0');
                let order = left_significant
                    .len()
                    .cmp(&right_significant.len())
                    .then_with(|| left_significant.cmp(right_significant));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(a), Some(b)) => {
                let order = a.cmp(&b);
                if order != Ordering::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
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
        files.sort_by(|a, b| {
            let left = a.file_name().unwrap_or_default().to_string_lossy();
            let right = b.file_name().unwrap_or_default().to_string_lossy();
            natural_filename_cmp(&left, &right)
        });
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
    fn folder_scan_sorts_track_numbers_naturally_and_ignores_case() {
        let directory = tempfile::tempdir().unwrap();
        for name in ["Track 10.mp3", "track 2.mp3", "TRACK 1.mp3"] {
            fs::write(directory.path().join(name), []).unwrap();
        }

        let groups = scan_folder(directory.path()).unwrap();
        assert_eq!(groups.len(), 1);
        let names = groups[0]
            .files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, ["TRACK 1.mp3", "track 2.mp3", "Track 10.mp3"]);
    }

    #[test]
    fn recognizes_supported_audio_extensions_case_insensitively() {
        assert!(is_audio_file(Path::new("Track.MP3")));
        assert!(is_audio_file(Path::new("Track.flac")));
        assert!(!is_audio_file(Path::new("cover.jpg")));
        assert!(!is_audio_file(Path::new("notes.txt")));
    }

    fn test_png() -> Vec<u8> {
        test_png_with_color(0, 128, 255)
    }

    fn test_png_with_color(red: u8, green: u8, blue: u8) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(2, 2, image::Rgb([red, green, blue]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }

    #[test]
    fn embedded_artwork_is_normalized_to_png_even_when_mime_is_missing_or_wrong() {
        let directory = tempfile::tempdir().unwrap();
        let cover = write_cover(directory.path(), &test_png()).unwrap();
        assert_eq!(
            cover.extension().and_then(|value| value.to_str()),
            Some("png")
        );
        let decoded = image::open(cover).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
    }

    #[test]
    fn jpeg_webp_and_gif_embedded_covers_are_converted_to_slint_friendly_png() {
        let directory = tempfile::tempdir().unwrap();
        let source = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            4,
            3,
            image::Rgb([24, 96, 180]),
        ));
        for format in [
            image::ImageFormat::Jpeg,
            image::ImageFormat::WebP,
            image::ImageFormat::Gif,
        ] {
            let mut encoded = std::io::Cursor::new(Vec::new());
            source.write_to(&mut encoded, format).unwrap();
            let cover = write_cover(directory.path(), &encoded.into_inner()).unwrap();
            assert_eq!(
                cover.extension().and_then(|value| value.to_str()),
                Some("png")
            );
            let decoded = image::open(cover).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (4, 3));
        }
    }

    #[test]
    fn embedded_cover_dimensions_are_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let oversized = image::DynamicImage::ImageRgb8(image::RgbImage::new(8_193, 1));
        let mut encoded = std::io::Cursor::new(Vec::new());
        oversized
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        assert!(write_cover(directory.path(), &encoded.into_inner()).is_err());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn corrupt_or_oversized_embedded_artwork_is_rejected_without_publishing_a_file() {
        let directory = tempfile::tempdir().unwrap();
        assert!(write_cover(directory.path(), b"not an image").is_err());
        let oversized = vec![0_u8; 32 * 1024 * 1024 + 1];
        assert!(write_cover(directory.path(), &oversized).is_err());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }

    #[test]
    fn importing_a_cover_creates_the_cache_and_normalizes_the_image() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("cover.png");
        fs::write(&source, test_png()).unwrap();
        let cache = directory.path().join("covers");

        let imported = import_cover(&source, &cache).unwrap();
        let path = PathBuf::from(imported);
        assert!(path.is_file());
        assert!(path.starts_with(&cache));
        assert_eq!(
            image::ImageFormat::from_path(&path).unwrap(),
            image::ImageFormat::Png
        );
    }

    #[test]
    fn embedded_artwork_cache_is_content_addressed_and_reused() {
        let directory = tempfile::tempdir().unwrap();
        let image = test_png();
        let first = write_cover(directory.path(), &image).unwrap();
        let second = write_cover(directory.path(), &image).unwrap();

        assert_eq!(first, second);
        let decoded = image::open(&first).unwrap();
        assert_eq!(
            decoded.to_rgb8().get_pixel(0, 0),
            &image::Rgb([0, 128, 255])
        );
        assert_eq!(
            std::fs::read_dir(directory.path()).unwrap().count(),
            1,
            "re-importing identical artwork must not create another cache file"
        );
    }

    #[test]
    fn embedded_artwork_cache_separates_different_images() {
        let directory = tempfile::tempdir().unwrap();
        let first = write_cover(directory.path(), &test_png()).unwrap();
        let second = write_cover(directory.path(), &test_png_with_color(255, 0, 0)).unwrap();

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
