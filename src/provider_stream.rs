//! Direct provider streaming into a growing disk spool and offline cache.
//!
//! HLS deliberately remains on the established segment downloader. This
//! module handles only direct audio responses with a supported Content-Type.

use anyhow::{bail, Context, Result};
use reqwest::blocking::Response;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
};
use uuid::Uuid;

use crate::{
    download::{self, DownloadCancellation, DownloadedTrack},
    growing_stream::GrowingSpool,
    provider_media::ProviderResolver,
    streaming::StreamingSource,
};

const MAX_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
const MIN_AUDIO_BYTES: u64 = 4 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;

/// A stream can start playing while its durable offline copy is still being
/// written. Completion is reported independently from the audio source.
pub struct ProviderStreamSession {
    pub source: StreamingSource,
    pub completion: Receiver<Result<DownloadedTrack, String>>,
    pub cancellation: DownloadCancellation,
    _spool_path: PathBuf,
}

impl ProviderStreamSession {
    /// Resolve and open a direct provider response, then start a disk-backed
    /// producer and a background decoder. Call from a worker thread: probing
    /// may wait for the first network bytes.
    pub fn start(
        resolver: &mut ProviderResolver,
        track: &serde_json::Value,
        root: &Path,
        playlist_id: &str,
        track_id: &str,
        cancellation: DownloadCancellation,
    ) -> Result<Self> {
        if !valid_component(playlist_id) || !valid_component(track_id) {
            bail!("Некорректный идентификатор плейлиста или трека");
        }
        let resolved = resolver.resolve_track(track)?;
        if resolved.hls || resolved.url.to_ascii_lowercase().contains(".m3u8") {
            bail!("HLS остаётся на отдельном download-before-play пути");
        }
        let url = url::Url::parse(&resolved.url).context("Некорректная ссылка аудиопотока")?;
        if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() {
            bail!("Аудиопоток должен использовать безопасную HTTPS-ссылку");
        }
        if cancellation.is_cancelled() {
            bail!("Загрузка отменена");
        }

        let client = download::http_client()?;
        let mut request = client.get(&resolved.url);
        for (name, value) in &resolved.headers {
            request = request.header(name, value);
        }
        let response = request.send().context("Не удалось получить аудиопоток")?;
        if !response.status().is_success() {
            bail!("Источник вернул HTTP {}", response.status());
        }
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
        let extension = extension_for(&content_type)
            .with_context(|| format!("Неподдерживаемый тип аудио: {content_type}"))?;
        if response
            .content_length()
            .is_some_and(|size| size > MAX_AUDIO_BYTES)
        {
            bail!("Аудиофайл превышает ограничение 512 МБ");
        }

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
                );
                if let Err(error) = &result {
                    let _ = producer_spool.cancel();
                    let _ = fs::remove_file(&cache_temp);
                    tracing::debug!(%error, "provider stream producer stopped");
                }
                let _ = completion_tx.send(result.map_err(|error| format!("{error:#}")));
            })
            .context("Не удалось запустить сетевой аудиопоток")?;

        let source = match StreamingSource::from_reader(spool.reader()) {
            Ok(source) => source,
            Err(error) => {
                cancellation.cancel();
                let _ = spool.cancel();
                let _ = fs::remove_file(&spool_path);
                return Err(error).context("Не удалось подготовить декодер аудиопотока");
            }
        };

        Ok(Self {
            source,
            completion,
            cancellation,
            _spool_path: spool_path,
        })
    }
}

fn produce(
    mut response: Response,
    temporary: &Path,
    destination: &Path,
    spool: &GrowingSpool,
    cancellation: &DownloadCancellation,
) -> Result<DownloadedTrack> {
    let mut file = File::create(temporary)?;
    let mut buffer = [0_u8; CHUNK_BYTES];
    let mut total = 0_u64;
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
    }
    if total < MIN_AUDIO_BYTES {
        bail!("Источник вернул слишком маленький или пустой аудиофайл");
    }
    if cancellation.is_cancelled() {
        bail!("Загрузка отменена");
    }
    file.flush()?;
    file.sync_all()?;
    spool.finish()?;
    if destination.exists() {
        fs::remove_file(destination)
            .with_context(|| format!("Не удалось заменить {}", destination.display()))?;
    }
    fs::rename(temporary, destination)
        .with_context(|| format!("Не удалось сохранить {}", destination.display()))?;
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

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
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

    #[test]
    fn rejects_path_components_and_unknown_media_types() {
        assert!(!valid_component("../escape"));
        assert!(!valid_component(""));
        assert!(valid_component("track_123-abc"));
        assert_eq!(extension_for("audio/mpeg"), Some("mp3"));
        assert_eq!(extension_for("application/octet-stream"), None);
    }
}
