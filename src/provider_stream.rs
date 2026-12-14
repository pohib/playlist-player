//! Direct provider streaming into a growing disk spool and offline cache.
//!
//! Direct responses and HLS are streamed into a growing disk spool while a
//! durable offline cache is written in parallel.

use anyhow::{bail, Context, Result};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};
use uuid::Uuid;

use crate::{
    download::{self, DownloadCancellation, DownloadedTrack},
    growing_stream::GrowingSpool,
    hls,
    provider_media::ProviderResolver,
    streaming::StreamingSource,
};

const MAX_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
const MIN_AUDIO_BYTES: u64 = 4 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;

const DIRECT_REQUEST_ATTEMPTS: usize = 4;

fn send_direct_stream_request(
    client: &reqwest::blocking::Client,
    url: &str,
    headers: &std::collections::HashMap<String, String>,
    cancellation: &DownloadCancellation,
) -> Result<reqwest::blocking::Response> {
    for attempt in 0..DIRECT_REQUEST_ATTEMPTS {
        if cancellation.is_cancelled() {
            bail!("Загрузка отменена");
        }
        let mut request = client.get(url);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        // Byte offsets must refer to the exact representation written to the
        // spool; transparent content encoding would invalidate Range offsets.
        request = request.header(reqwest::header::ACCEPT_ENCODING, "identity");
        match request.send() {
            Ok(response) if matches!(response.status().as_u16(), 408 | 429 | 500..=599) => {
                let status = response.status();
                drop(response);
                if attempt + 1 == DIRECT_REQUEST_ATTEMPTS {
                    bail!("Источник вернул HTTP {status} после {DIRECT_REQUEST_ATTEMPTS} попыток");
                }
            }
            Ok(response) if response.status().is_success() => return Ok(response),
            Ok(response) => bail!("Источник вернул HTTP {}", response.status()),
            Err(error) if attempt + 1 == DIRECT_REQUEST_ATTEMPTS => {
                return Err(error).context("Не удалось получить аудиопоток");
            }
            Err(error) => {
                tracing::debug!(%error, attempt = attempt + 1, "retrying direct audio request");
            }
        }
        let delay = Duration::from_millis(150_u64.saturating_mul(1_u64 << attempt.min(3)));
        let mut remaining = delay;
        while !remaining.is_zero() {
            if cancellation.is_cancelled() {
                bail!("Загрузка отменена");
            }
            let slice = remaining.min(Duration::from_millis(25));
            thread::sleep(slice);
            remaining = remaining.saturating_sub(slice);
        }
    }
    bail!("Не удалось получить аудиопоток после {DIRECT_REQUEST_ATTEMPTS} попыток")
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start = start.parse().ok()?;
    let end = end.parse().ok()?;
    let total = total.parse().ok()?;
    (start <= end && end < total).then_some((start, end, total))
}

/// Determine the complete representation length before streaming it into the
/// offline cache. An unsolicited partial response must never be mistaken for
/// a complete track merely because its own Content-Length matches its body.
fn direct_representation_length(response: &reqwest::blocking::Response) -> io::Result<Option<u64>> {
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Ok(response.content_length());
    }

    let content_range = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let (start, end, total) = parse_content_range(content_range).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Некорректный Content-Range начального ответа: {content_range}"),
        )
    })?;
    if start != 0
        || end.saturating_add(1) != total
        || response
            .content_length()
            .is_some_and(|length| length != end - start + 1)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "Начальный HTTP 206 не содержит полное аудио: Content-Range={content_range}, Content-Length={:?}",
                response.content_length()
            ),
        ));
    }
    Ok(Some(total))
}

struct DirectResponseReader {
    client: reqwest::blocking::Client,
    url: String,
    headers: std::collections::HashMap<String, String>,
    response: reqwest::blocking::Response,
    cancellation: DownloadCancellation,
    offset: u64,
    expected_bytes: Option<u64>,
    attempts: usize,
}

impl DirectResponseReader {
    fn new(
        client: reqwest::blocking::Client,
        url: String,
        headers: std::collections::HashMap<String, String>,
        response: reqwest::blocking::Response,
        expected_bytes: Option<u64>,
        cancellation: DownloadCancellation,
    ) -> Self {
        Self {
            client,
            url,
            headers,
            response,
            cancellation,
            offset: 0,
            expected_bytes,
            attempts: 0,
        }
    }

    fn reconnect(&mut self) -> io::Result<()> {
        let mut last_error = None;
        while self.attempts < DIRECT_REQUEST_ATTEMPTS {
            let delay =
                Duration::from_millis(150_u64.saturating_mul(1_u64 << self.attempts.min(3)));
            let mut remaining = delay;
            while !remaining.is_zero() {
                if self.cancellation.is_cancelled() {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Загрузка отменена",
                    ));
                }
                let slice = remaining.min(Duration::from_millis(25));
                thread::sleep(slice);
                remaining = remaining.saturating_sub(slice);
            }
            self.attempts += 1;
            let mut request = self.client.get(&self.url);
            for (name, value) in &self.headers {
                request = request.header(name, value);
            }
            // Provider-supplied headers must not override the byte offset or
            // representation encoding used to validate the resumed response.
            request = request
                .header(reqwest::header::RANGE, format!("bytes={}-", self.offset))
                .header(reqwest::header::ACCEPT_ENCODING, "identity");
            let response = match request.send() {
                Ok(response) => response,
                Err(error) => {
                    tracing::debug!(%error, attempt = self.attempts, "direct range recovery request failed");
                    last_error = Some(io::Error::other(format!(
                        "Не удалось восстановить аудиопоток: {error}"
                    )));
                    continue;
                }
            };
            if matches!(response.status().as_u16(), 408 | 429 | 500..=599) {
                last_error = Some(io::Error::other(format!(
                    "Источник временно недоступен при восстановлении потока (HTTP {})",
                    response.status()
                )));
                continue;
            }
            if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Сервер не поддерживает безопасное продолжение Range (HTTP {})",
                        response.status()
                    ),
                ));
            }
            let content_range = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");
            let (start, end, total) = parse_content_range(content_range).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Некорректный Content-Range: {content_range}"),
                )
            })?;
            if start != self.offset
                || self
                    .expected_bytes
                    .is_some_and(|expected| expected != total)
                || response
                    .content_length()
                    .is_some_and(|length| length != end - start + 1)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "Несовпадение диапазона: offset={}, Content-Range={content_range}, Content-Length={:?}",
                        self.offset,
                        response.content_length()
                    ),
                ));
            }
            self.expected_bytes = Some(total);
            self.response = response;
            return Ok(());
        }
        Err(last_error.unwrap_or_else(|| {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Исчерпаны попытки восстановления аудиопотока",
            )
        }))
    }
}

impl Read for DirectResponseReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        loop {
            if self.cancellation.is_cancelled() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Загрузка отменена",
                ));
            }
            match self.response.read(buffer) {
                Ok(0)
                    if self
                        .expected_bytes
                        .is_some_and(|expected| self.offset < expected) =>
                {
                    self.reconnect()?
                }
                Ok(read) => {
                    self.offset = self.offset.saturating_add(read as u64);
                    return Ok(read);
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => {
                    tracing::debug!(%error, offset = self.offset, "direct stream body interrupted; reconnecting with Range");
                    self.reconnect()?;
                }
            }
        }
    }
}

/// A stream can start playing while its durable offline copy is still being
/// written. Completion is reported independently from the audio source.
pub struct ProviderStreamSession {
    pub source: StreamingSource,
    pub completion: Receiver<Result<DownloadedTrack, String>>,
    pub cancellation: DownloadCancellation,
    _spool_path: PathBuf,
}

struct HlsStreamRequest {
    url: String,
    headers: std::collections::HashMap<String, String>,
    root: PathBuf,
    playlist_id: String,
    track_id: String,
    duration_hint: Option<u64>,
    cancellation: DownloadCancellation,
}

impl ProviderStreamSession {
    /// Resolve a provider response and start a disk-backed producer plus decoder.
    /// Call from a worker thread: probing may wait for the first network bytes.
    pub fn start(
        resolver: &mut ProviderResolver,
        track: &serde_json::Value,
        root: &Path,
        playlist_id: &str,
        track_id: &str,
        cancellation: DownloadCancellation,
        mut progress: impl FnMut(u64, Option<u64>) + Send + 'static,
    ) -> Result<Self> {
        if !valid_component(playlist_id) || !valid_component(track_id) {
            bail!("Некорректный идентификатор плейлиста или трека");
        }
        let resolved = resolver.resolve_track(track)?;
        let url = url::Url::parse(&resolved.url).context("Некорректная ссылка аудиопотока")?;
        if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() {
            bail!("Аудиопоток должен использовать безопасную HTTPS-ссылку");
        }
        if cancellation.is_cancelled() {
            bail!("Загрузка отменена");
        }
        if resolved.hls || url.path().to_ascii_lowercase().ends_with(".m3u8") {
            return Self::start_hls(
                HlsStreamRequest {
                    url: resolved.url,
                    headers: resolved.headers,
                    root: root.to_path_buf(),
                    playlist_id: playlist_id.to_owned(),
                    track_id: track_id.to_owned(),
                    duration_hint: track.get("duration").and_then(serde_json::Value::as_u64),
                    cancellation,
                },
                progress,
            );
        }

        let client = download::http_client()?;
        let response =
            send_direct_stream_request(&client, &resolved.url, &resolved.headers, &cancellation)?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let expected_bytes = direct_representation_length(&response)
            .context("Источник вернул неполный начальный диапазон аудио")?;
        if expected_bytes.is_some_and(|size| size > MAX_AUDIO_BYTES) {
            bail!("Аудиофайл превышает ограничение 512 МБ");
        }
        let mut response = DirectResponseReader::new(
            client,
            resolved.url.clone(),
            resolved.headers.clone(),
            response,
            expected_bytes,
            cancellation.clone(),
        );

        // Providers/CDNs frequently label valid audio as
        // application/octet-stream. Read only a tiny prefix, identify the
        // container from its signature, then replay those bytes into the
        // normal producer so neither decoder nor offline cache loses data.
        let mut prefix = Vec::with_capacity(16);
        let mut probe = [0_u8; 16];
        while prefix.len() < probe.len() {
            let read = response
                .read(&mut probe[prefix.len()..])
                .context("Не удалось определить формат аудиопотока")?;
            if read == 0 {
                break;
            }
            prefix.extend_from_slice(&probe[prefix.len()..prefix.len() + read]);
        }
        let extension = extension_from_signature(&prefix)
            .or_else(|| extension_for(&content_type))
            .or_else(|| extension_from_path(url.path()))
            .with_context(|| {
                format!("Не удалось определить формат аудио (Content-Type: {content_type})")
            })?;
        let response = Cursor::new(prefix).chain(response);

        let directory = root.join(playlist_id);
        fs::create_dir_all(&directory)
            .with_context(|| format!("Не удалось создать каталог {}", directory.display()))?;
        let spool_path = directory.join(format!(".{track_id}.{}.spool", Uuid::new_v4()));
        let cache_temp = directory.join(format!(".{track_id}.{}.part", Uuid::new_v4()));
        let destination = directory.join(format!("{track_id}.{extension}"));
        let spool = GrowingSpool::create(&spool_path)?;
        let producer_spool = spool.clone();
        let producer_cancel = cancellation.clone();
        let (completion_tx, completion) = mpsc::channel();

        thread::Builder::new()
            .name("provider-audio-stream".into())
            .spawn(move || {
                let result = produce(
                    response,
                    &cache_temp,
                    &destination,
                    &producer_spool,
                    &producer_cancel,
                    expected_bytes,
                    &mut progress,
                );
                if let Err(error) = &result {
                    let _ = producer_spool.cancel();
                    let _ = fs::remove_file(&cache_temp);
                    tracing::debug!(%error, "provider stream producer stopped");
                }
                let _ = completion_tx.send(result.map_err(|error| format!("{error:#}")));
            })
            .context("Не удалось запустить сетевой аудиопоток")?;

        let reader_spool = spool.clone();
        let mut source = match StreamingSource::from_reader_with_wake(spool.reader(), move || {
            let _ = reader_spool.wake_reader();
        }) {
            Ok(source) => source,
            Err(error) => {
                // Stop the spool producer without marking the user's operation
                // as cancelled; the caller can still fall back to full download.
                let _ = spool.cancel();
                let _ = fs::remove_file(&spool_path);
                return Err(error).context("Не удалось подготовить декодер аудиопотока");
            }
        };

        if let Some(seconds) = track.get("duration").and_then(serde_json::Value::as_u64) {
            source.set_duration_hint(Duration::from_secs(seconds));
        }

        Ok(Self {
            source,
            completion,
            cancellation,
            _spool_path: spool_path,
        })
    }

    fn start_hls(
        request: HlsStreamRequest,
        mut progress: impl FnMut(u64, Option<u64>) + Send + 'static,
    ) -> Result<Self> {
        let HlsStreamRequest {
            url,
            headers,
            root,
            playlist_id,
            track_id,
            duration_hint,
            cancellation,
        } = request;
        let directory = root.join(&playlist_id);
        fs::create_dir_all(&directory)
            .with_context(|| format!("Не удалось создать каталог {}", directory.display()))?;
        let spool_path = directory.join(format!(".{track_id}.{}.spool", Uuid::new_v4()));
        let destination_without_extension = directory.join(&track_id);
        let spool = GrowingSpool::create(&spool_path)?;
        let producer_spool = spool.clone();
        let producer_cancel = cancellation.clone();
        let client = download::http_client()?;
        let (completion_tx, completion) = mpsc::channel();

        thread::Builder::new()
            .name("provider-hls-stream".into())
            .spawn(move || {
                let result = hls::download_hls_streaming_with_progress(
                    &client,
                    &url,
                    &headers,
                    &destination_without_extension,
                    producer_cancel.as_atomic(),
                    &producer_spool,
                    |bytes| progress(bytes, None),
                )
                .and_then(|path| {
                    let bytes = fs::metadata(&path)
                        .with_context(|| format!("Не удалось проверить {}", path.display()))?
                        .len();
                    Ok(DownloadedTrack {
                        track_id: path
                            .file_stem()
                            .and_then(|value| value.to_str())
                            .unwrap_or_default()
                            .to_owned(),
                        path,
                        bytes,
                    })
                });
                if let Err(error) = &result {
                    let _ = producer_spool.cancel();
                    tracing::debug!(%error, "provider HLS stream producer stopped");
                }
                let _ = completion_tx.send(result.map_err(|error| format!("{error:#}")));
            })
            .context("Не удалось запустить HLS-аудиопоток")?;

        let reader_spool = spool.clone();
        let mut source = match StreamingSource::from_reader_with_wake(spool.reader(), move || {
            let _ = reader_spool.wake_reader();
        }) {
            Ok(source) => source,
            Err(error) => {
                // A failed early probe is not a user cancellation: stop this
                // spool and allow the established complete-download fallback.
                let _ = spool.cancel();
                let _ = fs::remove_file(&spool_path);
                return Err(error).context("Не удалось подготовить HLS-декодер");
            }
        };
        if let Some(seconds) = duration_hint {
            source.set_duration_hint(Duration::from_secs(seconds));
        }
        Ok(Self {
            source,
            completion,
            cancellation,
            _spool_path: spool_path,
        })
    }
}

fn produce<R: Read>(
    mut response: R,
    temporary: &Path,
    destination: &Path,
    spool: &GrowingSpool,
    cancellation: &DownloadCancellation,
    expected_bytes: Option<u64>,
    progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<DownloadedTrack> {
    let mut file = File::create(temporary)?;
    let mut buffer = [0_u8; CHUNK_BYTES];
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
        spool
            .append(&buffer[..read])
            .context("Не удалось передать данные декодеру")?;
        if total.saturating_sub(last_reported) >= 256 * 1024 {
            progress(total, expected_bytes);
            last_reported = total;
        }
    }
    if let Some(expected) = expected_bytes {
        if total != expected {
            bail!("Аудиопоток завершился с неверной длиной: получено {total} байт из {expected}");
        }
    }
    if total < MIN_AUDIO_BYTES {
        bail!("Источник вернул слишком маленький или пустой аудиофайл");
    }
    if cancellation.is_cancelled() {
        bail!("Загрузка отменена");
    }
    progress(total, expected_bytes);
    file.flush()?;
    file.sync_all()?;
    spool.finish()?;
    replace_file(temporary, destination)?;
    Ok(DownloadedTrack {
        track_id: destination
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_owned(),
        path: destination.to_path_buf(),
        bytes: total,
    })
}

/// Replace a finalized cache file without discarding the previous copy when
/// the new rename fails. The backup is unique per operation and is removed
/// only after the new file is in place.
fn replace_file(temporary: &Path, destination: &Path) -> Result<()> {
    if !destination.exists() {
        return fs::rename(temporary, destination)
            .with_context(|| format!("Не удалось сохранить {}", destination.display()));
    }

    let backup = destination.with_file_name(format!(
        ".{}.{}.previous",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("audio"),
        Uuid::new_v4()
    ));
    fs::rename(destination, &backup)
        .with_context(|| format!("Не удалось подготовить замену {}", destination.display()))?;

    match fs::rename(temporary, destination) {
        Ok(()) => {
            if let Err(error) = fs::remove_file(&backup) {
                tracing::warn!(%error, path = %backup.display(), "could not remove replaced audio backup");
            }
            Ok(())
        }
        Err(error) => {
            if let Err(restore_error) = fs::rename(&backup, destination) {
                return Err(error).with_context(|| {
                    format!(
                        "Не удалось сохранить новую копию {} и восстановить прежнюю ({restore_error})",
                        destination.display()
                    )
                });
            }
            Err(error).with_context(|| format!("Не удалось сохранить {}", destination.display()))
        }
    }
}

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn extension_from_signature(prefix: &[u8]) -> Option<&'static str> {
    if prefix.len() >= 2 && prefix[0] == 0xff && prefix[1] & 0xf6 == 0xf0 {
        return Some("aac");
    }
    if prefix.starts_with(b"ID3")
        || prefix.len() >= 2 && prefix[0] == 0xff && prefix[1] & 0xe0 == 0xe0
    {
        return Some("mp3");
    }
    if prefix.starts_with(b"OggS") {
        return Some("ogg");
    }
    if prefix.starts_with(b"fLaC") {
        return Some("flac");
    }
    if prefix.starts_with(b"RIFF") && prefix.get(8..12) == Some(&b"WAVE"[..]) {
        return Some("wav");
    }
    if prefix.len() >= 8 && prefix.get(4..8) == Some(&b"ftyp"[..]) {
        return Some("m4a");
    }
    None
}

fn extension_from_path(path: &str) -> Option<&'static str> {
    let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "mp3" => Some("mp3"),
        "aac" => Some("aac"),
        "m4a" | "mp4" => Some("m4a"),
        "ogg" | "oga" => Some("ogg"),
        "flac" => Some("flac"),
        "wav" => Some("wav"),
        "opus" => Some("opus"),
        _ => None,
    }
}

fn extension_for(content_type: &str) -> Option<&'static str> {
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
    use std::io::Cursor;

    fn serve_direct_responses(responses: Vec<&'static [u8]>) -> (String, thread::JoinHandle<()>) {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = Vec::new();
                let mut byte = [0_u8; 1];
                while !request.ends_with(b"\r\n\r\n") {
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    request.push(byte[0]);
                }
                stream.write_all(response).unwrap();
                let _ = stream.flush();
            }
        });
        (format!("http://{address}/audio.mp3"), handle)
    }

    #[test]
    fn parses_content_range_without_accepting_malformed_or_inconsistent_values() {
        assert_eq!(parse_content_range("bytes 5-9/10"), Some((5, 9, 10)));
        assert_eq!(parse_content_range("bytes 0-0/1"), Some((0, 0, 1)));
        assert_eq!(parse_content_range("bytes 5-4/10"), None);
        assert_eq!(parse_content_range("bytes 5-10/10"), None);
        assert_eq!(parse_content_range("bytes 5-/10"), None);
        assert_eq!(parse_content_range("items 5-9/10"), None);
        assert_eq!(parse_content_range("bytes */10"), None);
    }

    #[test]
    fn rejects_unsolicited_partial_response_that_does_not_cover_the_full_track() {
        let (url, server) = serve_direct_responses(vec![
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-3/10\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
        ]);
        let response = send_direct_stream_request(
            &reqwest::blocking::Client::new(),
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap();
        let error = direct_representation_length(&response).unwrap_err();
        assert!(error.to_string().contains("не содержит полное аудио"));
        server.join().unwrap();
    }

    #[test]
    fn accepts_initial_partial_status_only_when_it_covers_the_complete_representation() {
        let (url, server) = serve_direct_responses(vec![
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-3/4\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
        ]);
        let response = send_direct_stream_request(
            &reqwest::blocking::Client::new(),
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap();
        assert_eq!(direct_representation_length(&response).unwrap(), Some(4));
        server.join().unwrap();
    }

    #[test]
    fn direct_stream_request_retries_transient_http_status() {
        let (url, server) = serve_direct_responses(vec![
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
        ]);
        let response = send_direct_stream_request(
            &reqwest::blocking::Client::new(),
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap();
        assert_eq!(response.bytes().unwrap().as_ref(), b"test");
        server.join().unwrap();
    }

    #[test]
    fn resumes_interrupted_direct_response_from_exact_range_offset() {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut byte = [0_u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                if first.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                request.push(byte[0]);
            }
            first
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabcde",
                )
                .unwrap();
            let _ = first.flush();
            drop(first);

            let (mut second, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                if second.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                request.push(byte[0]);
            }
            assert!(String::from_utf8_lossy(&request)
                .to_ascii_lowercase()
                .contains("range: bytes=5-"));
            second.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            let _ = second.flush();

            let (mut third, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                if third.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
            assert!(
                request.contains("range: bytes=5-"),
                "unexpected request: {request}"
            );
            assert!(
                request.contains("accept-encoding: identity"),
                "resumed representation must preserve byte offsets: {request}"
            );
            third.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-9/10\r\nContent-Length: 5\r\nConnection: close\r\n\r\nfghij").unwrap();
            let _ = third.flush();
        });
        let url = format!("http://{address}/audio.mp3");
        let client = reqwest::blocking::Client::new();
        let initial = send_direct_stream_request(
            &client,
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap();
        let mut reader = DirectResponseReader::new(
            client,
            url,
            std::collections::HashMap::new(),
            initial,
            Some(10),
            DownloadCancellation::default(),
        );
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"abcdefghij");
        server.join().unwrap();
    }

    #[test]
    fn rejects_direct_resume_when_server_returns_a_different_byte_offset() {
        let (url, server) = serve_direct_responses(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabcde",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nConnection: close\r\n\r\nfghijk",
        ]);
        let client = reqwest::blocking::Client::new();
        let initial = send_direct_stream_request(
            &client,
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap();
        let mut reader = DirectResponseReader::new(
            client,
            url,
            std::collections::HashMap::new(),
            initial,
            Some(10),
            DownloadCancellation::default(),
        );
        let mut bytes = Vec::new();
        let error = reader.read_to_end(&mut bytes).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("Несовпадение диапазона"));
        assert_eq!(bytes, b"abcde");
        server.join().unwrap();
    }

    #[test]
    fn direct_stream_request_does_not_retry_permanent_http_errors() {
        let (url, server) = serve_direct_responses(vec![
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ]);
        let error = send_direct_stream_request(
            &reqwest::blocking::Client::new(),
            &url,
            &std::collections::HashMap::new(),
            &DownloadCancellation::default(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("404"));
        server.join().unwrap();
    }

    #[test]
    fn detects_supported_audio_formats_from_container_signatures() {
        assert_eq!(extension_from_signature(b"ID3\x04\x00\x00"), Some("mp3"));
        assert_eq!(
            extension_from_signature(&[0xff, 0xfb, 0x90, 0x64]),
            Some("mp3")
        );
        assert_eq!(
            extension_from_signature(&[0xff, 0xf1, 0x50, 0x80]),
            Some("aac")
        );
        assert_eq!(extension_from_signature(b"OggS\x00"), Some("ogg"));
        assert_eq!(extension_from_signature(b"fLaC\x00"), Some("flac"));
        assert_eq!(
            extension_from_signature(b"RIFF\x00\x00\x00\x00WAVE"),
            Some("wav")
        );
        assert_eq!(
            extension_from_signature(b"\x00\x00\x00\x18ftypM4A "),
            Some("m4a")
        );
        assert_eq!(extension_from_signature(b"not audio"), None);
    }

    #[test]
    fn infers_supported_audio_extensions_from_url_path() {
        assert_eq!(extension_from_path("/audio/file.mp3"), Some("mp3"));
        assert_eq!(extension_from_path("/audio/file.m4a"), Some("m4a"));
        assert_eq!(extension_from_path("/audio/file.exe"), None);
    }

    #[test]
    fn producer_streams_to_cache_and_growing_reader_without_network() {
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("track.part");
        let destination = directory.path().join("track.mp3");
        let spool_path = directory.path().join("track.spool");
        let spool = GrowingSpool::create(&spool_path).unwrap();
        let cancellation = DownloadCancellation::default();
        let payload = vec![0x5a; 600 * 1024];
        let mut progress = Vec::new();

        let downloaded = produce(
            Cursor::new(payload.clone()),
            &temporary,
            &destination,
            &spool,
            &cancellation,
            Some(payload.len() as u64),
            &mut |bytes, total| progress.push((bytes, total)),
        )
        .unwrap();

        assert_eq!(downloaded.bytes, payload.len() as u64);
        assert!(
            progress.len() >= 2,
            "large transfers report incremental progress"
        );
        assert_eq!(
            progress.last(),
            Some(&(payload.len() as u64, Some(payload.len() as u64)))
        );
        assert_eq!(fs::read(&destination).unwrap(), payload);
        let mut reader = spool.reader();
        let mut streamed = Vec::new();
        reader.read_to_end(&mut streamed).unwrap();
        assert_eq!(streamed, payload);
    }

    #[test]
    fn truncated_direct_stream_is_not_finalized_as_offline_audio() {
        let directory = tempfile::tempdir().unwrap();
        let temporary = directory.path().join("track.part");
        let destination = directory.path().join("track.mp3");
        let spool_path = directory.path().join("track.spool");
        let spool = GrowingSpool::create(&spool_path).unwrap();
        let cancellation = DownloadCancellation::default();
        let payload = vec![0x5a; 600 * 1024];
        fs::write(&destination, b"previous-complete-copy").unwrap();

        let error = produce(
            Cursor::new(payload.clone()),
            &temporary,
            &destination,
            &spool,
            &cancellation,
            Some(payload.len() as u64 + 1),
            &mut |_, _| {},
        )
        .unwrap_err();

        assert!(error.to_string().contains("неверной длиной"));
        assert_eq!(fs::read(&destination).unwrap(), b"previous-complete-copy");
        assert!(!spool.is_finished().unwrap());
    }

    #[test]
    fn failed_cache_replacement_preserves_previous_offline_copy() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("track.mp3");
        fs::write(&destination, b"previous-complete-copy").unwrap();
        let missing_temporary = directory.path().join("missing.part");

        assert!(replace_file(&missing_temporary, &destination).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"previous-complete-copy");
    }

    #[test]
    fn rejects_path_components_and_unknown_media_types() {
        assert!(!valid_component("../escape"));
        assert!(!valid_component(""));
        assert!(valid_component("track_123-abc"));
        assert_eq!(extension_for("audio/mpeg"), Some("mp3"));
        assert_eq!(extension_for("application/octet-stream"), None);
    }
}
