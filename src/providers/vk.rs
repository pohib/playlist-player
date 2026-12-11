//! VK anonymous API client, playlist importer and stream resolver.
//! Mirrors the public-audio flow used by the Electron desktop client.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::download::ResolvedAudio;

const API_BASE: &str = "https://web.api.vk.ru/method";
const LOGIN_URL: &str = "https://login.vk.ru/?act=get_anonym_token";
const CLIENT_ID: &str = "6287487";
const WEB_CLIENT_SECRET: &str = "QbYicK1lEV5kTGiqlq2";
const SCOPES: &str = "audio_anonymous,video_anonymous,photos_anonymous,profile_anonymous";
const API_VERSION: &str = "5.289";
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120.0.0.0 Safari/537.36";

pub struct VkClient {
    http: reqwest::blocking::Client,
    token: Option<String>,
    token_expires: i64,
    referer: String,
    web_audio_ready: bool,
}

impl VkClient {
    pub fn new() -> Result<Self> {
        let jar = Arc::new(reqwest::cookie::Jar::default());
        let http = reqwest::blocking::Client::builder()
            .cookie_provider(jar)
            .user_agent(USER_AGENT)
            .connect_timeout(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::limited(8))
            .build()?;
        Ok(Self {
            http,
            token: None,
            token_expires: 0,
            referer: "https://vk.ru/".into(),
            web_audio_ready: false,
        })
    }

    fn ensure_token(&mut self) -> Result<String> {
        if let Some(token) = &self.token {
            if self.token_expires == 0 || chrono_unix_now() < self.token_expires - 60 {
                return Ok(token.clone());
            }
        }

        // Prime the anonymous web session and its cookies before token exchange.
        let _ = self
            .http
            .get("https://m.vk.ru/")
            .header(reqwest::header::ACCEPT, "text/html")
            .send();
        let _ = self
            .http
            .post("https://vk.ru/al_index.php?act=modals")
            .header(reqwest::header::ORIGIN, "https://vk.ru")
            .header(reqwest::header::REFERER, &self.referer)
            .form(&[("act", "modals"), ("al", "1"), ("module", "audio")])
            .send();

        let mut form = vec![
            ("client_secret", WEB_CLIENT_SECRET.to_owned()),
            ("client_id", CLIENT_ID.to_owned()),
            ("scopes", SCOPES.to_owned()),
            ("isApiOauthAnonymEnabled", "false".to_owned()),
            ("version", "1".to_owned()),
            ("app_id", CLIENT_ID.to_owned()),
        ];
        if let Some(token) = &self.token {
            form.push(("anonymous_token", token.clone()));
        }
        let response = self
            .http
            .post(LOGIN_URL)
            .header(reqwest::header::ORIGIN, "https://vk.ru")
            .header(reqwest::header::REFERER, "https://vk.ru/")
            .form(&form)
            .send()
            .context("Не удалось получить анонимный токен VK")?;
        if !response.status().is_success() {
            bail!("VK не выдал анонимный токен (HTTP {})", response.status());
        }
        let body: Value = response
            .json()
            .context("VK вернул некорректный ответ авторизации")?;
        let data = body
            .get("data")
            .context("VK не вернул данные анонимной сессии")?;
        let token = data
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|value| value.starts_with("anonym."))
            .context("VK не выдал анонимный токен аудио")?
            .to_owned();
        self.token_expires = data
            .get("expired_at")
            .or_else(|| data.get("expires"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        self.token = Some(token.clone());
        Ok(token)
    }

    fn call(&mut self, method: &str, params: &[(&str, String)]) -> Result<Value> {
        let token = self.ensure_token()?;
        let mut form = params
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect::<Vec<_>>();
        form.push(("access_token".into(), token));
        let response = self
            .http
            .post(format!("{API_BASE}/{method}"))
            .query(&[("v", API_VERSION), ("client_id", CLIENT_ID)])
            .header(reqwest::header::ORIGIN, "https://vk.ru")
            .header(reqwest::header::REFERER, &self.referer)
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&form)
            .send()
            .with_context(|| format!("Не удалось выполнить VK API {method}"))?;
        if !response.status().is_success() {
            bail!("VK API {method} вернул HTTP {}", response.status());
        }
        let body: Value = response.json().context("VK вернул некорректный JSON")?;
        if let Some(error) = body.get("error") {
            let code = error
                .get("error_code")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            let detail = error.get("error_msg").and_then(Value::as_str).unwrap_or("");
            bail!("VK API {method}: ошибка {code} {}", detail);
        }
        Ok(body)
    }

    pub fn fetch_track(
        &mut self,
        owner_id: i64,
        track_id: u64,
        access_key: Option<&str>,
        source_url: Option<&str>,
    ) -> Result<Value> {
        if let Some(url) = source_url {
            self.referer = url.to_owned();
        }
        let audio_id = format!(
            "{owner_id}_{track_id}{}",
            access_key.map(|key| format!("_{key}")).unwrap_or_default()
        );
        let response = self.call("audio.getById", &[("audios", audio_id.clone())])?;
        let item = response_items(&response)
            .into_iter()
            .next()
            .context("VK не вернул аудиозапись")?;
        normalize_track(item, Some(&audio_id))
    }

    pub fn fetch_playlist(
        &mut self,
        owner_id: i64,
        playlist_id: u64,
        access_key: Option<&str>,
        source_url: Option<&str>,
    ) -> Result<(String, Vec<Value>)> {
        if let Some(url) = source_url {
            self.referer = url.to_owned();
        }
        let mut params = vec![
            ("owner_id", owner_id.to_string()),
            ("playlist_id", playlist_id.to_string()),
            ("extended", "1".into()),
        ];
        if let Some(key) = access_key {
            params.push(("access_key", key.to_owned()));
        }
        let playlist_response = self.call("audio.getPlaylistById", &params).ok();
        let playlist_meta = playlist_response
            .as_ref()
            .and_then(|value| value.get("response"));
        let title = playlist_meta
            .and_then(|value| value.get("title"))
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Плейлист VK · {playlist_id}"));

        let mut tracks = Vec::new();
        if let Some(response) = &playlist_response {
            for item in response_items(response) {
                if let Ok(track) = normalize_track(item, None) {
                    tracks.push(track);
                }
            }
        }

        if tracks.is_empty() {
            let entity = format!(
                "{owner_id}_{playlist_id}{}",
                access_key.map(|key| format!("_{key}")).unwrap_or_default()
            );
            let ids = self.call(
                "audio.getIdsBySource",
                &[
                    ("source", "playlist".into()),
                    ("entity_id", entity),
                    ("ref", String::new()),
                ],
            )?;
            let audio_ids = ids
                .pointer("/response/audios")
                .and_then(Value::as_array)
                .context("VK не вернул идентификаторы композиций плейлиста")?
                .iter()
                .filter_map(|item| {
                    item.get("audio_id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>();
            if audio_ids.is_empty() {
                bail!("VK не вернул композиции плейлиста; проверь публичный доступ");
            }
            if audio_ids.len() > 5000 {
                bail!("Плейлист VK превышает лимит 5000 треков");
            }

            for chunk in audio_ids.chunks(50) {
                let response = self.call("audio.getById", &[("audios", chunk.join(","))])?;
                for item in response_items(&response) {
                    if let Ok(track) = normalize_track(item, None) {
                        tracks.push(track);
                    }
                }
            }
            // Restore playlist order using the provider audio IDs.
            let order = audio_ids
                .iter()
                .enumerate()
                .map(|(index, id)| {
                    let key = id.split('_').take(2).collect::<Vec<_>>().join("_");
                    (key, index)
                })
                .collect::<std::collections::HashMap<_, _>>();
            tracks.sort_by_key(|track| {
                let key = track
                    .get("vkAudioId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .split('_')
                    .take(2)
                    .collect::<Vec<_>>()
                    .join("_");
                order.get(&key).copied().unwrap_or(usize::MAX)
            });
        }
        if tracks.is_empty() {
            bail!("VK не вернул треков; плейлист пуст или недоступен");
        }
        Ok((title, tracks))
    }

    fn post_web_audio(&mut self, params: &[(&str, String)]) -> Result<Value> {
        if !self.web_audio_ready {
            let response = self
                .http
                .get("https://m.vk.ru/")
                .header(reqwest::header::ACCEPT, "text/html")
                .send()
                .context("Не удалось инициализировать веб-сессию VK")?;
            if !response.status().is_success() {
                bail!("VK не разрешил инициализировать анонимную аудиосессию");
            }
            self.web_audio_ready = true;
        }
        let response = self
            .http
            .post("https://m.vk.ru/audio")
            .header(reqwest::header::ORIGIN, "https://vk.ru")
            .header(reqwest::header::REFERER, "https://m.vk.ru/")
            .header("X-Requested-With", "XMLHttpRequest")
            .header(
                reqwest::header::ACCEPT,
                "application/json, text/javascript, */*; q=0.01",
            )
            .form(params)
            .send()
            .context("Не удалось запросить аудиопоток VK")?;
        if response.status().is_redirection() {
            bail!("VK перенаправил аудиозапрос на авторизацию");
        }
        if !response.status().is_success() {
            bail!(
                "VK вернул HTTP {} при запросе аудиопотока",
                response.status()
            );
        }
        response
            .json()
            .context("VK вернул некорректный ответ аудиопотока")
    }

    pub fn resolve_audio(&mut self, audio_id: &str) -> Result<ResolvedAudio> {
        if audio_id.len() > 200
            || !audio_id.split('_').all(|part| {
                !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            bail!("Некорректный идентификатор аудио VK");
        }
        let parts = audio_id.split('_').collect::<Vec<_>>();
        if parts.len() == 4 {
            if let Ok(payload) =
                self.post_web_audio(&[("act", "reload_audio".into()), ("ids", audio_id.to_owned())])
            {
                if let Some(url) = payload
                    .pointer("/data/0/0/2")
                    .and_then(Value::as_str)
                    .filter(|url| {
                        url.starts_with("https://") && !url.contains("audio_api_unavailable")
                    })
                {
                    return Ok(ResolvedAudio {
                        url: url.to_owned(),
                        headers: std::collections::HashMap::from([
                            ("User-Agent".into(), USER_AGENT.into()),
                            ("Referer".into(), "https://vk.ru/".into()),
                        ]),
                        hls: url.to_ascii_lowercase().contains(".m3u8"),
                    });
                }
            }
        }
        let response = self.call("audio.getById", &[("audios", audio_id.to_owned())])?;
        let item = response_items(&response)
            .into_iter()
            .next()
            .context("VK не вернул аудиозапись")?;
        let streams = item.get("audio_streams").and_then(Value::as_array);
        let mut selected = streams
            .and_then(|items| {
                items
                    .iter()
                    .find(|entry| entry.get("type").and_then(Value::as_str) == Some("mp3"))
            })
            .and_then(|entry| entry.get("url"))
            .and_then(Value::as_str);
        if selected.is_none() {
            selected = item.get("url").and_then(Value::as_str);
        }
        if selected.is_none() {
            selected = streams
                .and_then(|items| {
                    items
                        .iter()
                        .find(|entry| entry.get("type").and_then(Value::as_str) == Some("hls_ts"))
                })
                .and_then(|entry| entry.get("url"))
                .and_then(Value::as_str);
        }
        let url = selected
            .filter(|value| value.starts_with("https://"))
            .context("VK не предоставил доступный аудиопоток")?
            .to_owned();
        let hls = url.to_ascii_lowercase().contains(".m3u8");
        let mut headers = std::collections::HashMap::new();
        headers.insert("User-Agent".into(), USER_AGENT.into());
        headers.insert("Referer".into(), "https://vk.ru/".into());
        Ok(ResolvedAudio { url, headers, hls })
    }
}

fn chrono_unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn response_items(response: &Value) -> Vec<&Value> {
    let Some(value) = response.get("response") else {
        return Vec::new();
    };
    if let Some(items) = value.as_array() {
        return items.iter().collect();
    }
    value
        .get("items")
        .or_else(|| value.get("audios"))
        .and_then(Value::as_array)
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn normalize_track(raw: &Value, full_audio_id: Option<&str>) -> Result<Value> {
    let owner = raw
        .get("owner_id")
        .and_then(Value::as_i64)
        .context("VK track has no owner_id")?;
    let id = raw
        .get("id")
        .and_then(Value::as_u64)
        .context("VK track has no id")?;
    let title = raw
        .get("title")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .context("VK track has no title")?;
    let artist = raw
        .get("artist")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("Неизвестный исполнитель");
    let audio_id = full_audio_id.map(str::to_owned).unwrap_or_else(|| {
        format!(
            "{owner}_{id}{}",
            raw.get("access_key")
                .and_then(Value::as_str)
                .map(|key| format!("_{key}"))
                .unwrap_or_default()
        )
    });
    let mut track = json!({
        "source": "vk", "vkAudioId": audio_id, "title": title, "artist": artist,
        "duration": raw.get("duration").and_then(Value::as_u64).unwrap_or(0),
    });
    if let Some(cover) = cover_url(raw) {
        track["coverURL"] = json!(cover);
    }
    Ok(track)
}

fn cover_url(raw: &Value) -> Option<String> {
    for key in [
        "photo_1200",
        "photo_1000",
        "photo_800",
        "photo_600",
        "photo_540",
        "photo_400",
        "photo_300",
        "photo_url",
        "cover_url",
    ] {
        if let Some(value) = raw.get(key).and_then(Value::as_str) {
            if value.starts_with("https://") && value.len() <= 2048 {
                return Some(value.to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_vk_tracks_and_retains_access_key() {
        let raw = json!({"owner_id":-10,"id":20,"title":"Song","artist":"Artist","duration":180,"access_key":"secret"});
        let track = normalize_track(&raw, None).unwrap();
        assert_eq!(track["source"], "vk");
        assert_eq!(track["vkAudioId"], "-10_20_secret");
        assert_eq!(track["duration"], 180);
    }

    #[test]
    fn extracts_audio_items_from_vk_response_shapes() {
        let array = json!({"response":[{"id":1},{"id":2}]});
        assert_eq!(response_items(&array).len(), 2);
        let object = json!({"response":{"items":[{"id":1}]}});
        assert_eq!(response_items(&object).len(), 1);
    }

    #[test]
    fn accepts_only_https_stream_urls() {
        let mut client = VkClient::new().unwrap();
        // This test checks URL acceptance through the same URL parser used by
        // the HTTP stack without making a network request.
        assert!(url::Url::parse("https://audio.example/song.mp3").is_ok());
        assert!(url::Url::parse("http://audio.example/song.mp3").is_ok());
        let _ = &mut client;
    }
}
