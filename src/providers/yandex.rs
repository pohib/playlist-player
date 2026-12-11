//! Authenticated Yandex Music API client and signed audio URL resolver.
//! Tokens are supplied by the credential-store layer; this module never persists them.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;

use crate::download::ResolvedAudio;

const API_BASE: &str = "https://api.music.yandex.net";
const SIGN_SALT: &str = "XGRlBW9FXlekgbPrRHuSi";

#[derive(Clone)]
pub struct YandexClient {
    http: reqwest::blocking::Client,
    access_token: String,
}

impl YandexClient {
    pub fn new(access_token: impl Into<String>) -> Result<Self> {
        let access_token = access_token.into();
        if access_token.trim().is_empty() {
            bail!("Для Яндекс Музыки требуется авторизация");
        }
        let http = reqwest::blocking::Client::builder()
            .user_agent("Yandex-Music-API")
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::limited(8))
            .build()?;
        Ok(Self { http, access_token })
    }

    fn request(&self, path: &str) -> Result<Value> {
        let url = format!("{API_BASE}{path}");
        let response = self
            .http
            .get(&url)
            .header(reqwest::header::ACCEPT, "application/json")
            .header(
                reqwest::header::AUTHORIZATION,
                format!("OAuth {}", self.access_token),
            )
            .header("X-Yandex-Music-Client", "YandexMusicAndroid/24023231")
            .send()
            .with_context(|| format!("Не удалось связаться с Яндекс Музыкой: {path}"))?;
        match response.status().as_u16() {
            401 | 403 => {
                bail!("Яндекс Музыка отклонила авторизацию или ограничила доступ к контенту")
            }
            404 => bail!("Трек или плейлист Яндекс Музыки не найден"),
            status if !(200..300).contains(&status) => bail!("Яндекс Музыка вернула HTTP {status}"),
            _ => {}
        }
        let value: Value = response
            .json()
            .context("Яндекс Музыка вернула некорректный JSON")?;
        value
            .get("result")
            .cloned()
            .context("В ответе Яндекс Музыки отсутствует result")
    }

    pub fn fetch_track(&self, track_id: u64, album_id: Option<u64>) -> Result<Value> {
        let id = match album_id {
            Some(album) => format!("{track_id}:{album}"),
            None => track_id.to_string(),
        };
        let response = self
            .http
            .post(format!("{API_BASE}/tracks"))
            .header(
                reqwest::header::AUTHORIZATION,
                format!("OAuth {}", self.access_token),
            )
            .header(reqwest::header::USER_AGENT, "Yandex-Music-API")
            .form(&[("track-ids", id.as_str())])
            .send()
            .context("Не удалось получить метаданные трека Яндекс Музыки")?;
        if response.status() == reqwest::StatusCode::UNAUTHORIZED
            || response.status() == reqwest::StatusCode::FORBIDDEN
        {
            bail!("Яндекс Музыка отклонила авторизацию");
        }
        if !response.status().is_success() {
            bail!("Яндекс Музыка вернула HTTP {}", response.status());
        }
        let body: Value = response.json()?;
        let track = body
            .get("result")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .context("Яндекс Музыка не вернула трек")?;
        normalize_track(track)
    }

    pub fn fetch_playlist(&self, owner: &str, kind: u64) -> Result<(String, Vec<Value>)> {
        if owner.is_empty()
            || owner.len() > 128
            || !owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            bail!("Некорректный владелец плейлиста Яндекс Музыки");
        }
        let result = self.request(&format!("/users/{owner}/playlists/{kind}"))?;
        normalize_playlist(result)
    }

    pub fn fetch_uuid_playlist(&self, uuid: &str) -> Result<(String, Vec<Value>)> {
        if uuid.is_empty()
            || uuid.len() > 128
            || !uuid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            bail!("Некорректный UUID плейлиста Яндекс Музыки");
        }
        let result = self.request(&format!("/playlist/{uuid}"))?;
        normalize_playlist(result)
    }

    pub fn resolve_audio(&self, track_id: u64) -> Result<ResolvedAudio> {
        let info = self.request(&format!("/tracks/{track_id}/download-info"))?;
        let entries = info
            .as_array()
            .context("Яндекс Музыка вернула неизвестный список форматов")?;
        let selected = entries
            .iter()
            .filter(|item| item.get("preview").and_then(Value::as_bool) != Some(true))
            .filter(|item| {
                item.get("codec")
                    .and_then(Value::as_str)
                    .is_some_and(|codec| codec.eq_ignore_ascii_case("mp3"))
            })
            .max_by_key(|item| {
                item.get("bitrateInKbps")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
            })
            .context("Яндекс не предоставил полный MP3-поток; проверь подписку и доступ к треку")?;
        let download_url = selected
            .get("downloadInfoUrl")
            .and_then(Value::as_str)
            .context("Яндекс не вернул downloadInfoUrl")?;
        validate_https_url(download_url)?;
        let mut headers = HashMap::new();
        headers.insert("User-Agent".into(), "Yandex-Music-API".into());

        if download_url.to_ascii_lowercase().contains(".m3u8") {
            return Ok(ResolvedAudio {
                url: download_url.to_owned(),
                headers,
                hls: true,
            });
        }

        let response = self
            .http
            .get(download_url)
            .header(reqwest::header::USER_AGENT, "Yandex-Music-API")
            .send()
            .context("Не удалось получить подписанную ссылку Яндекс Музыки")?;
        if !response.status().is_success() {
            bail!(
                "Сервер аудио Яндекс Музыки вернул HTTP {}",
                response.status()
            );
        }
        let xml = response.text()?;
        let host = xml_tag(&xml, "host").context("В ответе Яндекса отсутствует host")?;
        let path = xml_tag(&xml, "path").context("В ответе Яндекса отсутствует path")?;
        let timestamp = xml_tag(&xml, "ts").context("В ответе Яндекса отсутствует ts")?;
        let salt = xml_tag(&xml, "s").context("В ответе Яндекса отсутствует s")?;
        if path.len() < 2 || host.contains('/') || host.contains('@') {
            bail!("Яндекс вернул некорректные параметры аудиопотока");
        }
        let signature = format!(
            "{:x}",
            md5::compute(format!("{SIGN_SALT}{}{salt}", &path[1..]))
        );
        let url = format!("https://{host}/get-mp3/{signature}/{timestamp}{path}");
        validate_https_url(&url)?;
        Ok(ResolvedAudio {
            url,
            headers,
            hls: false,
        })
    }
}

fn normalize_playlist(result: Value) -> Result<(String, Vec<Value>)> {
    let title = result
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Плейлист Яндекс Музыки")
        .to_owned();
    let items = result
        .get("tracks")
        .and_then(Value::as_array)
        .context("В плейлисте Яндекса отсутствует tracks")?;
    let mut tracks = Vec::new();
    for item in items {
        let raw = item.get("track").unwrap_or(item);
        if let Ok(track) = normalize_track(raw) {
            tracks.push(track);
        }
    }
    if tracks.is_empty() {
        bail!("Яндекс Музыка не вернула треков; плейлист пуст или недоступен");
    }
    Ok((title, tracks))
}

fn normalize_track(raw: &Value) -> Result<Value> {
    let id = raw
        .get("id")
        .and_then(|v| v.as_u64())
        .context("У трека Яндекса отсутствует числовой ID")?;
    let title = raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .context("У трека Яндекса отсутствует название")?;
    let artists = raw
        .get("artists")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|artist| artist.get("name").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let duration = raw.get("durationMs").and_then(Value::as_u64).unwrap_or(0) / 1000;
    let cover = raw
        .get("coverUri")
        .and_then(Value::as_str)
        .or_else(|| raw.pointer("/albums/0/coverUri").and_then(Value::as_str))
        .map(|uri| {
            format!(
                "https://{}",
                uri.replace("%%", "400x400").trim_start_matches("https://")
            )
        });
    let mut normalized = json!({
        "source": "yandex",
        "ymId": id.to_string(),
        "title": title,
        "artist": if artists.is_empty() { "Неизвестный исполнитель" } else { &artists },
        "duration": duration,
    });
    if let Some(cover) = cover {
        normalized["coverURL"] = json!(cover);
    }
    if let Some(version) = raw
        .get("version")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
    {
        normalized["title"] = json!(format!("{title} ({version})"));
    }
    Ok(normalized)
}

fn xml_tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_owned())
}

fn validate_https_url(value: &str) -> Result<()> {
    let url = url::Url::parse(value)?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() {
        bail!("Ссылка аудио должна использовать безопасный HTTPS");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yandex_download_info_signature() {
        let xml = "<root><host>storage.example.net</host><path>/abc/file</path><ts>123</ts><s>salt</s></root>";
        let path = xml_tag(xml, "path").unwrap();
        let signature = format!(
            "{:x}",
            md5::compute(format!(
                "{SIGN_SALT}{}{salt}",
                &path[1..],
                salt = xml_tag(xml, "s").unwrap()
            ))
        );
        assert_eq!(signature.len(), 32);
        assert!(signature.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn normalizes_yandex_metadata_without_dropping_album_cover() {
        let raw = json!({
            "id": 77, "title": "Song", "durationMs": 123400,
            "artists": [{"name":"Artist"}], "albums":[{"coverUri":"avatars.yandex.net/get-music-content/cover/%%"}]
        });
        let track = normalize_track(&raw).unwrap();
        assert_eq!(track["source"], "yandex");
        assert_eq!(track["ymId"], "77");
        assert_eq!(track["duration"], 123);
        assert_eq!(track["artist"], "Artist");
        assert_eq!(
            track["coverURL"],
            "https://avatars.yandex.net/get-music-content/cover/400x400"
        );
    }

    #[test]
    fn rejects_invalid_yandex_playlist_owner_and_audio_urls() {
        assert!(validate_https_url("http://example.org/a.mp3").is_err());
        assert!(validate_https_url("https://user@host/a.mp3").is_err());
    }
}
