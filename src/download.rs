//! Safe, cancellable downloads for provider-backed library entries.
//!
//! Provider modules resolve VK/Yandex metadata and signed audio URLs. This
//! module owns the common filesystem/network pipeline and deliberately writes
//! to a temporary file until the response has been validated completely.

use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use uuid::Uuid;

const MAX_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
const MIN_AUDIO_BYTES: u64 = 4 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedAudio {
    pub url: String,
    pub headers: HashMap<String, String>,
    /// Provider marked the URL as an HLS playlist (or it ends in .m3u8).
    pub hls: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadedTrack {
    pub track_id: String,
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadProgress {
    pub completed: usize,
    pub total: usize,
    pub track_id: String,
    pub downloaded_bytes: u64,
    /// Expected response size when the server provides Content-Length.
    pub total_bytes: Option<u64>,
    /// Finalized local file path for successful tracks; absent for failures.
    pub downloaded_path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadFailure {
    pub track_id: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistDownloadReport {
    pub downloaded: Vec<DownloadedTrack>,
    pub failed: Vec<DownloadFailure>,
    pub cancelled: bool,
}

#[derive(Clone, Default)]
pub struct DownloadCancellation(Arc<AtomicBool>);

impl DownloadCancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub(crate) fn as_atomic(&self) -> &AtomicBool {
        &self.0
    }
}

/// Recover a finalized provider download that reached disk immediately before
/// the process exited but whose library JSON update was not yet committed.
/// Only known audio extensions and regular files inside the managed playlist
/// directory are considered; temporary/partial files are never adopted.
pub fn recover_download_path(
    root: &Path,
    playlist_id: &str,
    track_id: &str,
) -> Result<Option<PathBuf>> {
    validate_component(playlist_id, "playlist")?;
    validate_component(track_id, "track")?;
    let directory = root.join(playlist_id);
    let extensions = ["mp3", "aac", "m4a", "ogg", "flac", "wav", "opus"];
    for extension in extensions {
        let candidate = directory.join(format!("{track_id}.{extension}"));
        let Ok(metadata) = fs::symlink_metadata(&candidate) else {
            continue;
        };
        if metadata.file_type().is_file() && metadata.len() >= MIN_AUDIO_BYTES {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// Remove only a finalized audio file inside the managed playlist cache.
/// Paths outside the selected playlist directory and symlinks are rejected.
pub fn remove_managed_download(
    root: &Path,
    playlist_id: &str,
    track_id: &str,
    local_path: &Path,
) -> Result<bool> {
    validate_component(playlist_id, "playlist")?;
    validate_component(track_id, "track")?;
    let canonical_root = fs::canonicalize(root)
        .context("managed download root does not exist")?;
    let playlist_directory = fs::canonicalize(canonical_root.join(playlist_id))
        .context("managed playlist download directory does not exist")?;
    if !playlist_directory.starts_with(&canonical_root) {
        bail!("managed playlist directory is outside the download root");
    }
    let metadata = fs::symlink_metadata(local_path)
        .with_context(|| format!("cannot inspect offline file {}", local_path.display()))?;
    if !metadata.file_type().is_file() {
        bail!("offline path is not a regular file");
    }
    let canonical = fs::canonicalize(local_path)
        .with_context(|| format!("cannot resolve offline file {}", local_path.display()))?;
    if !canonical.starts_with(&playlist_directory) {
        bail!("offline file is outside the selected playlist cache");
    }
    let expected_prefix = format!("{track_id}.");
    if !canonical
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(&expected_prefix))
    {
        bail!("offline file name does not match the selected track");
    }
    fs::remove_file(&canonical)
        .with_context(|| format!("cannot remove offline file {}", canonical.display()))?;
    let _ = fs::remove_dir(&playlist_directory);
    Ok(true)
}

pub fn http_client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .user_agent("PlaylistPlayer/1.7")
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()?)
}

/// Download a single resolved stream into <root>/<playlist>/<track>.<ext>.
/// The final path is only published after a complete, validated response.
pub fn download_track(
    client: &Client,
    root: &Path,
    playlist_id: &str,
    track_id: &str,
    source: &ResolvedAudio,
    cancellation: &DownloadCancellation,
) -> Result<DownloadedTrack> {
    download_track_with_progress(
        client,
        root,
        playlist_id,
        track_id,
        source,
        cancellation,
        |_, _| {},
    )
}

/// Download a resolved stream while reporting throttled byte progress.
/// The callback runs on the worker thread and must not perform UI work.
pub fn download_track_with_progress<Progress>(
    client: &Client,
    root: &Path,
    playlist_id: &str,
    track_id: &str,
    source: &ResolvedAudio,
    cancellation: &DownloadCancellation,
    mut progress: Progress,
) -> Result<DownloadedTrack>
where
    Progress: FnMut(u64, Option<u64>),
{
    validate_component(playlist_id, "playlist")?;
    validate_component(track_id, "track")?;
    validate_https_url(&source.url)?;

    if cancellation.is_cancelled() {
        bail!("Загрузка отменена");
    }

    let directory = root.join(playlist_id);
    fs::create_dir_all(&directory)
        .with_context(|| format!("Не удалось создать каталог {}", directory.display()))?;

    if source.hls || source.url.to_ascii_lowercase().contains(".m3u8") {
        let destination = crate::hls::download_hls_with_progress(
            client,
            &source.url,
            &source.headers,
            &directory.join(track_id),
            &cancellation.0,
            |downloaded_bytes| progress(downloaded_bytes, None),
        )?;
        let bytes = fs::metadata(&destination)?.len();
        if bytes < MIN_AUDIO_BYTES {
            let _ = fs::remove_file(&destination);
            bail!("HLS вернул слишком маленький или пустой аудиофайл");
        }
        return Ok(DownloadedTrack {
            track_id: track_id.to_owned(),
            path: destination,
            bytes,
        });
    }

    let mut request = client.get(&source.url);
    for (name, value) in &source.headers {
        request = request.header(name, value);
    }
    let mut response = request.send().context("Не удалось получить аудиопоток")?;
    if !response.status().is_success() {
        bail!("Источник вернул HTTP {}", response.status());
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    let extension = audio_extension(&content_type).ok_or_else(|| {
        anyhow::anyhow!("Источник вернул неподдерживаемый тип содержимого: {content_type}")
    })?;

    if response
        .content_length()
        .is_some_and(|length| length > MAX_AUDIO_BYTES)
    {
        bail!("Аудиофайл превышает ограничение 512 МБ");
    }

    let total_bytes = response.content_length();
    let destination = directory.join(format!("{track_id}.{extension}"));
    let temporary = directory.join(format!(".{track_id}.{}.part", Uuid::new_v4()));
    let result = write_response(&mut response, &temporary, cancellation, &mut |bytes| {
        progress(bytes, total_bytes)
    });

    let bytes = match result {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    };

    if bytes < MIN_AUDIO_BYTES {
        let _ = fs::remove_file(&temporary);
        bail!("Источник вернул слишком маленький или пустой аудиофайл");
    }

    if cancellation.is_cancelled() {
        let _ = fs::remove_file(&temporary);
        bail!("Загрузка отменена");
    }

    if destination.exists() {
        fs::remove_file(&destination)
            .with_context(|| format!("Не удалось заменить {}", destination.display()))?;
    }
    fs::rename(&temporary, &destination)
        .with_context(|| format!("Не удалось сохранить {}", destination.display()))?;

    Ok(DownloadedTrack {
        track_id: track_id.to_owned(),
        path: destination,
        bytes,
    })
}

fn write_response<Progress>(
    response: &mut reqwest::blocking::Response,
    temporary: &Path,
    cancellation: &DownloadCancellation,
    progress: &mut Progress,
) -> Result<u64>
where
    Progress: FnMut(u64),
{
    let mut file = File::create(temporary)?;
    let mut buffer = [0_u8; 64 * 1024];
    let mut total = 0_u64;
    let mut last_reported = 0_u64;

    loop {
        if cancellation.is_cancelled() {
            bail!("Загрузка отменена");
        }
        let read = response
            .read(&mut buffer)
            .context("Ошибка чтения аудиопотока")?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > MAX_AUDIO_BYTES {
            bail!("Аудиофайл превышает ограничение 512 МБ");
        }
        file.write_all(&buffer[..read])?;
        // Avoid flooding the UI event loop on fast connections while still
        // keeping progress responsive for large files.
        if total.saturating_sub(last_reported) >= 256 * 1024 {
            progress(total);
            last_reported = total;
        }
    }
    if total != last_reported {
        progress(total);
    }
    file.flush()?;
    file.sync_all()?;
    Ok(total)
}

/// Sequential playlist download: one provider request at a time, preserving
/// playlist order and allowing cancellation between tracks.
pub fn download_playlist<T, Resolve, Progress>(
    client: &Client,
    root: &Path,
    playlist_id: &str,
    tracks: &[T],
    cancellation: &DownloadCancellation,
    mut resolve: Resolve,
    mut progress: Progress,
) -> PlaylistDownloadReport
where
    T: TrackDownloadRef,
    Resolve: FnMut(&T) -> Result<ResolvedAudio>,
    Progress: FnMut(DownloadProgress),
{
    let mut report = PlaylistDownloadReport::default();
    for (index, track) in tracks.iter().enumerate() {
        if cancellation.is_cancelled() {
            report.cancelled = true;
            break;
        }
        let track_id = track.download_id();
        let result = resolve(track).and_then(|source| {
            download_track_with_progress(
                client,
                root,
                playlist_id,
                track_id,
                &source,
                cancellation,
                |downloaded_bytes, total_bytes| {
                    progress(DownloadProgress {
                        completed: index,
                        total: tracks.len(),
                        track_id: track_id.to_owned(),
                        downloaded_bytes,
                        total_bytes,
                        downloaded_path: None,
                    });
                },
            )
        });
        let (downloaded_bytes, downloaded_path) = match result {
            Ok(downloaded) => {
                let bytes = downloaded.bytes;
                let path = downloaded.path.clone();
                report.downloaded.push(downloaded);
                (bytes, Some(path))
            }
            Err(error) => {
                if cancellation.is_cancelled() {
                    report.cancelled = true;
                    break;
                }
                report.failed.push(DownloadFailure {
                    track_id: track_id.to_owned(),
                    message: format!("{error:#}"),
                });
                (0, None)
            }
        };
        // Count failed attempts too, otherwise the UI progress bar stalls below
        // 100% even though the sequential worker has finished its entire list.
        progress(DownloadProgress {
            completed: index + 1,
            total: tracks.len(),
            track_id: track_id.to_owned(),
            downloaded_bytes,
            total_bytes: None,
            downloaded_path,
        });
    }
    report
}

pub trait TrackDownloadRef {
    fn download_id(&self) -> &str;
}

fn validate_component(value: &str, label: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!("Некорректный идентификатор {label}");
    }
    Ok(())
}

fn validate_https_url(value: &str) -> Result<()> {
    let url = url::Url::parse(value).context("Некорректная ссылка на аудиопоток")?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() {
        bail!("Аудиопоток должен использовать безопасную HTTPS-ссылку");
    }
    Ok(())
}

fn audio_extension(content_type: &str) -> Option<&'static str> {
    match content_type {
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/aac" | "audio/aacp" => Some("aac"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/ogg" | "application/ogg" => Some("ogg"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/wav" | "audio/x-wav" | "audio/wave" => Some("wav"),
        "audio/opus" => Some("opus"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Track(&'static str);
    impl TrackDownloadRef for Track {
        fn download_id(&self) -> &str {
            self.0
        }
    }

    #[test]
    fn recovers_only_complete_regular_audio_files_from_managed_cache() {
        let root = tempfile::tempdir().unwrap();
        let playlist = root.path().join("playlist-1");
        fs::create_dir_all(&playlist).unwrap();

        let complete = playlist.join("track-1.mp3");
        fs::write(&complete, vec![7_u8; MIN_AUDIO_BYTES as usize]).unwrap();
        assert_eq!(
            recover_download_path(root.path(), "playlist-1", "track-1").unwrap(),
            Some(complete)
        );

        fs::write(playlist.join("track-2.mp3"), b"partial").unwrap();
        fs::write(
            playlist.join(".track-3.part"),
            vec![1_u8; MIN_AUDIO_BYTES as usize],
        )
        .unwrap();
        assert_eq!(
            recover_download_path(root.path(), "playlist-1", "track-2").unwrap(),
            None
        );
        assert_eq!(
            recover_download_path(root.path(), "playlist-1", "track-3").unwrap(),
            None
        );
        assert!(recover_download_path(root.path(), "../outside", "track-1").is_err());
    }

    #[test]
    fn managed_download_removal_rejects_paths_outside_the_track_cache() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("downloads");
        let playlist_dir = root.join("playlist-1");
        fs::create_dir_all(&playlist_dir).unwrap();
        let managed = playlist_dir.join("track-1.mp3");
        fs::write(&managed, b"audio").unwrap();
        let outside = directory.path().join("track-1.mp3");
        fs::write(&outside, b"do not delete").unwrap();

        assert!(remove_managed_download(&root, "playlist-1", "track-1", &outside).is_err());
        assert!(outside.is_file());
        assert!(remove_managed_download(&root, "playlist-1", "track-1", &managed).unwrap());
        assert!(!managed.exists());
    }

    #[cfg(unix)]
    #[test]
    fn managed_download_removal_rejects_symlinked_playlist_directories() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("downloads");
        fs::create_dir_all(&root).unwrap();
        let outside = directory.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let audio = outside.join("track-1.mp3");
        fs::write(&audio, b"audio").unwrap();
        symlink(&outside, root.join("playlist-1")).unwrap();

        assert!(
            remove_managed_download(&root, "playlist-1", "track-1", &audio).is_err()
        );
        assert!(audio.is_file());
    }

    #[test]
    fn rejects_path_traversal_and_unsafe_provider_urls() {
        assert!(validate_component("../outside", "track").is_err());
        assert!(validate_component("track/child", "track").is_err());
        assert!(validate_component("track-01_a", "track").is_ok());
        assert!(validate_https_url("http://example.com/audio.mp3").is_err());
        assert!(validate_https_url("https://user:pass@example.com/audio.mp3").is_err());
        assert!(validate_https_url("https://example.com/audio.mp3").is_ok());
    }

    #[test]
    fn maps_provider_audio_content_types_to_file_extensions() {
        assert_eq!(audio_extension("audio/mpeg"), Some("mp3"));
        assert_eq!(audio_extension("audio/aac"), Some("aac"));
        assert_eq!(audio_extension("audio/mp4"), Some("m4a"));
        assert_eq!(audio_extension("audio/ogg"), Some("ogg"));
        assert_eq!(audio_extension("text/html"), None);
    }

    #[test]
    fn direct_transfer_reports_throttled_progress_before_eof() {
        use std::{io::Write, net::TcpListener, thread};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let body = vec![0x5a_u8; 768 * 1024];
        let server_body = body.clone();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = std::io::Read::read(&mut socket, &mut request);
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_body.len()
            )
            .unwrap();
            socket.write_all(&server_body).unwrap();
        });

        let client = Client::new();
        let mut response = client
            .get(format!("http://{address}/audio.mp3"))
            .send()
            .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path().join("transfer.part");
        let cancellation = DownloadCancellation::default();
        let mut updates = Vec::new();
        let written = write_response(&mut response, &destination, &cancellation, &mut |bytes| {
            updates.push(bytes)
        })
        .unwrap();

        server.join().unwrap();
        assert_eq!(written, body.len() as u64);
        assert_eq!(std::fs::metadata(destination).unwrap().len(), written);
        assert!(!updates.is_empty());
        assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(updates.last().copied(), Some(written));
        assert!(updates.iter().any(|bytes| *bytes >= 256 * 1024));
    }

    #[test]
    fn cancellation_is_shared_between_worker_and_ui_handles() {
        let cancellation = DownloadCancellation::default();
        let worker = cancellation.clone();
        cancellation.cancel();
        assert!(worker.is_cancelled());
    }

    #[test]
    fn playlist_download_reports_progress_for_failed_tracks() {
        let cancellation = DownloadCancellation::default();
        let tracks = [Track("a"), Track("b")];
        let mut updates = Vec::new();
        let report = download_playlist(
            &Client::new(),
            Path::new("unused"),
            "playlist",
            &tracks,
            &cancellation,
            |_| anyhow::bail!("provider unavailable"),
            |update| updates.push(update),
        );
        assert_eq!(report.failed.len(), 2);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].completed, 1);
        assert_eq!(updates[1].completed, 2);
        assert_eq!(updates[1].total, 2);
        assert!(updates
            .iter()
            .all(|update| update.downloaded_path.is_none()));
    }

    #[test]
    fn playlist_download_stops_before_resolving_when_cancelled() {
        let cancellation = DownloadCancellation::default();
        cancellation.cancel();
        let tracks = [Track("a"), Track("b")];
        let report = download_playlist(
            &Client::new(),
            Path::new("unused"),
            "playlist",
            &tracks,
            &cancellation,
            |_| panic!("resolver must not run after cancellation"),
            |_| {},
        );
        assert!(report.cancelled);
        assert!(report.downloaded.is_empty());
    }
}
