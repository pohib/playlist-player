//! Spotify OAuth PKCE and Web API client.
//!
//! Uses a loopback redirect on 127.0.0.1:8888, matching the Electron client.
//! Tokens are persisted only through the OS credential vault.

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use url::Url;

use crate::credential_store::{self, SpotifyTokens};

const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const API_URL: &str = "https://api.spotify.com/v1";
const SCOPES: &str =
    "playlist-read-private playlist-read-collaborative user-library-read user-read-private";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpotifyPlaylist {
    pub id: String,
    pub title: String,
    pub track_count: u64,
    pub cover_url: Option<String>,
    pub cover_path: Option<String>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn random_url_token(bytes: usize) -> String {
    let mut raw = Vec::with_capacity(bytes);
    while raw.len() < bytes {
        raw.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    raw.truncate(bytes);
    URL_SAFE_NO_PAD.encode(raw)
}

pub fn pkce_pair() -> (String, String) {
    let verifier = random_url_token(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn open_browser(url: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd").args(["/C", "start", "", url]).status();
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(url).status();
    status.context("Не удалось открыть браузер для входа в Spotify")?;
    Ok(())
}

fn callback_query(listener: TcpListener, expected_state: &str) -> Result<String> {
    listener.set_nonblocking(true)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    loop {
        if std::time::Instant::now() >= deadline {
            bail!("Время ожидания входа в Spotify истекло");
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                let mut buffer = [0_u8; 8192];
                let count = stream.read(&mut buffer)?;
                let request = String::from_utf8_lossy(&buffer[..count]);
                let target = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .context("Spotify вернул некорректный callback")?;
                let callback = Url::parse(&format!("http://127.0.0.1{target}"))?;
                let mut response = "Авторизация Spotify завершена. Можно закрыть вкладку и вернуться в Playlist Player.";
                let result = if callback.path() != "/callback" {
                    bail!("Получен неожиданный callback Spotify")
                } else if callback.query_pairs().any(|(k, _)| k == "error") {
                    let error = callback
                        .query_pairs()
                        .find(|(k, _)| k == "error")
                        .map(|(_, v)| v.into_owned())
                        .unwrap_or_else(|| "access_denied".into());
                    response = "Spotify отклонил авторизацию.";
                    Err(anyhow::anyhow!("Spotify отклонил авторизацию: {error}"))
                } else {
                    let state = callback
                        .query_pairs()
                        .find(|(k, _)| k == "state")
                        .map(|(_, v)| v.into_owned())
                        .unwrap_or_default();
                    if state != expected_state {
                        response = "Проверка безопасности не пройдена.";
                        Err(anyhow::anyhow!("Проверка OAuth state не пройдена"))
                    } else {
                        callback
                            .query_pairs()
                            .find(|(k, _)| k == "code")
                            .map(|(_, v)| v.into_owned())
                            .context("Spotify не вернул authorization code")
                    }
                };
                let body = format!("<!doctype html><meta charset=utf-8><title>Spotify</title><body style='font:16px system-ui;background:#111;color:#eee;padding:4rem'>{response}</body>");
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                return result;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(100))
            }
            Err(error) => return Err(error).context("Ошибка loopback OAuth-сервера Spotify"),
        }
    }
}

fn token_request(fields: &[(&str, &str)]) -> Result<Value> {
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()?
        .post(TOKEN_URL)
        .form(fields)
        .send()
        .context("Не удалось обратиться к Spotify OAuth")?;
    let status = response.status();
    let body: Value = response
        .json()
        .context("Spotify вернул некорректный ответ OAuth")?;
    if !status.is_success() {
        bail!(
            "Spotify OAuth: {}",
            body.get("error_description")
                .and_then(Value::as_str)
                .or_else(|| body.get("error").and_then(Value::as_str))
                .unwrap_or("ошибка авторизации")
        );
    }
    Ok(body)
}

fn persist_token_response(
    body: &Value,
    client_id: &str,
    old_refresh: Option<&str>,
) -> Result<SpotifyTokens> {
    let access_token = body
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .context("Spotify не вернул access_token")?
        .to_owned();
    let refresh_token = body
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| old_refresh.map(str::to_owned));
    let expires_at = body
        .get("expires_in")
        .and_then(Value::as_u64)
        .map(|ttl| unix_now().saturating_add(ttl));
    let tokens = SpotifyTokens {
        access_token,
        refresh_token,
        expires_at,
        client_id: client_id.to_owned(),
    };
    credential_store::store_spotify_tokens(&tokens)?;
    Ok(tokens)
}

pub fn connect(client_id: &str) -> Result<()> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        bail!("Укажи Spotify Client ID в настройках приложения");
    }
    let listener = TcpListener::bind(("127.0.0.1", 8888)).context(
        "Порт 8888 занят. Закрой приложение, использующее его, и повтори вход в Spotify",
    )?;
    let (verifier, challenge) = pkce_pair();
    let state = random_url_token(24);
    let mut auth = Url::parse(AUTHORIZE_URL)?;
    auth.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("scope", SCOPES)
        .append_pair("state", &state)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge);
    open_browser(auth.as_str())?;
    let code = callback_query(listener, &state)?;
    let body = token_request(&[
        ("client_id", client_id),
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", REDIRECT_URI),
        ("code_verifier", &verifier),
    ])?;
    persist_token_response(&body, client_id, None)?;
    Ok(())
}

fn refresh_if_needed(tokens: &mut SpotifyTokens) -> Result<()> {
    if tokens
        .expires_at
        .is_some_and(|expiry| expiry > unix_now().saturating_add(60))
    {
        return Ok(());
    }
    let refresh = tokens
        .refresh_token
        .as_deref()
        .context("Сессия Spotify истекла. Подключи аккаунт заново")?;
    let body = token_request(&[
        ("client_id", &tokens.client_id),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
    ])?;
    *tokens = persist_token_response(&body, &tokens.client_id.clone(), Some(refresh))?;
    Ok(())
}

pub struct SpotifyClient {
    http: reqwest::blocking::Client,
    tokens: SpotifyTokens,
}

impl SpotifyClient {
    pub fn new() -> Result<Self> {
        let mut tokens = credential_store::load_spotify_tokens()?
            .context("Сначала подключи Spotify в настройках")?;
        refresh_if_needed(&mut tokens)?;
        Ok(Self {
            http: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(35))
                .build()?,
            tokens,
        })
    }

    fn get(&mut self, path: &str) -> Result<Value> {
        let url = if path.starts_with("https://api.spotify.com/v1/") {
            path.to_owned()
        } else {
            format!("{API_URL}{path}")
        };
        if !url.starts_with(API_URL) {
            bail!("Недопустимый адрес Spotify API");
        }
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.tokens.access_token)
            .send()
            .context("Не удалось выполнить запрос Spotify API")?;
        let status = response.status();
        let body: Value = response
            .json()
            .context("Spotify API вернул некорректный JSON")?;
        if status.as_u16() == 401 {
            bail!("Spotify отклонил токен. Переподключи аккаунт.");
        }
        if status.as_u16() == 429 {
            bail!("Spotify ограничил частоту запросов. Попробуй позже.");
        }
        if !status.is_success() {
            let message = body
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("ошибка API");
            bail!("Spotify API (HTTP {}): {message}", status.as_u16());
        }
        Ok(body)
    }

    fn pages(&mut self, first: &str) -> Result<Vec<Value>> {
        let mut next = Some(first.to_owned());
        let mut all = Vec::new();
        let mut pages = 0;
        while let Some(path) = next.take() {
            pages += 1;
            if pages > 200 {
                bail!("Spotify вернул слишком много страниц; импорт остановлен");
            }
            let page = self.get(&path)?;
            all.extend(
                page.get("items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default(),
            );
            next = page.get("next").and_then(Value::as_str).map(str::to_owned);
            if let Some(url) = next.as_deref() {
                if !url.starts_with("https://api.spotify.com/v1/") {
                    bail!("Spotify вернул небезопасную ссылку пагинации");
                }
            }
        }
        Ok(all)
    }

    fn cache_playlist_cover(&self, url: &str) -> Option<String> {
        const MAX_COVER_BYTES: u64 = 8 * 1024 * 1024;
        if !is_allowed_cover_url(url) {
            return None;
        }
        let http = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(4))
            .build()
            .ok()?;
        let response = http.get(url).send().ok()?;
        if response.url().scheme() != "https"
            || response.url().host_str() != Some("i.scdn.co")
            || !response.status().is_success()
            || response
                .content_length()
                .is_some_and(|length| length > MAX_COVER_BYTES)
        {
            return None;
        }
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)?
            .to_str()
            .ok()?
            .split(';')
            .next()?
            .trim()
            .to_ascii_lowercase();
        let extension = match mime.as_str() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            _ => return None,
        };
        let bytes = response.bytes().ok()?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_COVER_BYTES {
            return None;
        }
        let valid_signature = match extension {
            "jpg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
            "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "webp" => bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
            _ => false,
        };
        if !valid_signature {
            return None;
        }

        let digest = format!("{:x}", Sha256::digest(&bytes));
        let directory = crate::storage::data_directory()
            .ok()?
            .join("covers/spotify");
        fs::create_dir_all(&directory).ok()?;
        let destination = directory.join(format!("{digest}.{extension}"));
        if !destination.is_file() {
            let temporary = directory.join(format!(".{digest}.{}.tmp", uuid::Uuid::new_v4()));
            if fs::write(&temporary, &bytes).is_err() {
                return None;
            }
            if let Err(error) = fs::rename(&temporary, &destination) {
                let _ = fs::remove_file(&temporary);
                if !destination.is_file() {
                    tracing::debug!(%error, "could not publish Spotify playlist artwork");
                    return None;
                }
            }
        }
        Some(destination.to_string_lossy().into_owned())
    }

    pub fn account_playlists(&mut self) -> Result<Vec<SpotifyPlaylist>> {
        let items = self.pages("/me/playlists?limit=50")?;
        let mut cover_index = 0usize;
        Ok(items
            .into_iter()
            .filter_map(|item| {
                let id = item.get("id")?.as_str()?.to_owned();
                let title = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Spotify playlist")
                    .to_owned();
                let track_count = item
                    .pointer("/items/total")
                    .or_else(|| item.pointer("/tracks/total"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let cover_url = item
                    .pointer("/images/0/url")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                // Cache only a bounded initial batch so opening the account
                // view never triggers an unbounded burst of image downloads.
                let cover_path = if cover_index < 8 {
                    cover_url
                        .as_deref()
                        .and_then(|url| self.cache_playlist_cover(url))
                } else {
                    None
                };
                cover_index += 1;
                Some(SpotifyPlaylist {
                    id,
                    title,
                    track_count,
                    cover_url,
                    cover_path,
                })
            })
            .collect())
    }

    pub fn saved_tracks(&mut self) -> Result<(String, Vec<Value>)> {
        let items = self.pages("/me/tracks?limit=50")?;
        let tracks = items
            .iter()
            .filter_map(|entry| normalize_track(entry.get("track")))
            .collect::<Vec<_>>();
        Ok(("Мне нравится · Spotify".into(), tracks))
    }

    pub fn fetch_track(&mut self, id: &str) -> Result<Value> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            bail!("Некорректный ID трека Spotify");
        }
        let raw = self.get(&format!("/tracks/{id}"))?;
        normalize_track(Some(&raw)).context("Spotify не вернул метаданные трека")
    }

    pub fn fetch_playlist(&mut self, id: &str) -> Result<(String, Vec<Value>)> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            bail!("Некорректный ID плейлиста Spotify");
        }
        let playlist = self.get(&format!("/playlists/{id}"))?;
        let title = playlist
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Spotify playlist")
            .to_owned();
        let items = self.pages(&format!("/playlists/{id}/items?limit=50"))?;
        let tracks = items
            .iter()
            .filter_map(|entry| normalize_track(entry.get("item").or_else(|| entry.get("track"))))
            .collect::<Vec<_>>();
        if tracks.is_empty() {
            bail!("Spotify не вернул доступных треков плейлиста");
        }
        Ok((title, tracks))
    }

    /// Imports selected account playlists into one destination collection.
    pub fn fetch_playlists(&mut self, ids: &[String]) -> Result<(String, Vec<Value>)> {
        if ids.is_empty() {
            bail!("Выбери хотя бы один плейлист Spotify");
        }
        let mut batches = Vec::with_capacity(ids.len());
        for id in ids {
            let (_, tracks) = self.fetch_playlist(id)?;
            batches.push(tracks);
        }
        let tracks = deduplicate_playlist_tracks(batches);
        if tracks.is_empty() {
            bail!("В выбранных плейлистах Spotify нет доступных композиций");
        }
        Ok((
            format!("Spotify · подборка ({} плейлистов)", ids.len()),
            tracks,
        ))
    }
}

fn deduplicate_playlist_tracks(playlists: impl IntoIterator<Item = Vec<Value>>) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    playlists
        .into_iter()
        .flatten()
        .filter(|track| {
            track
                .get("spotifyID")
                .and_then(Value::as_str)
                .is_some_and(|id| seen.insert(id.to_owned()))
        })
        .collect()
}

fn is_allowed_cover_url(url: &str) -> bool {
    Url::parse(url)
        .is_ok_and(|parsed| parsed.scheme() == "https" && parsed.host_str() == Some("i.scdn.co"))
}

fn normalize_track(raw: Option<&Value>) -> Option<Value> {
    let raw = raw?;
    let id = raw.get("id")?.as_str()?;
    let title = raw.get("name")?.as_str()?;
    if id.is_empty() || title.is_empty() {
        return None;
    }
    let artist = raw
        .get("artists")
        .and_then(Value::as_array)
        .map(|artists| {
            artists
                .iter()
                .filter_map(|a| a.get("name").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Неизвестный исполнитель".into());
    let album = raw
        .pointer("/album/name")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());
    let cover = raw.pointer("/album/images/0/url").and_then(Value::as_str);
    let mut track = json!({
        "source": "spotify", "spotifyID": id, "spotifyURL": format!("https://open.spotify.com/track/{id}"),
        "title": title, "artist": artist, "duration": raw.get("duration_ms").and_then(Value::as_u64).unwrap_or(0) / 1000
    });
    if let Some(album) = album {
        track["album"] = json!(album);
    }
    if let Some(cover) = cover {
        track["coverURL"] = json!(cover);
    }
    Some(track)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_sha256_base64url_without_padding() {
        let (verifier, challenge) = pkce_pair();
        assert!(verifier.len() >= 43 && verifier.len() <= 128);
        assert!(!verifier.contains('=') && !challenge.contains('='));
        assert_eq!(
            challenge,
            URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
        );
    }

    #[test]
    fn playlist_artwork_accepts_only_https_spotify_cdn_urls() {
        assert!(is_allowed_cover_url("https://i.scdn.co/image/abc"));
        assert!(!is_allowed_cover_url("http://i.scdn.co/image/abc"));
        assert!(!is_allowed_cover_url("https://example.com/image.jpg"));
        assert!(!is_allowed_cover_url(
            "https://i.scdn.co.example.com/image.jpg"
        ));
        assert!(!is_allowed_cover_url("file:///C:/private/image.jpg"));
    }

    #[test]
    fn normalizes_spotify_track_into_library_schema() {
        let raw = json!({
            "id": "abc123", "name": "Song", "duration_ms": 123400,
            "artists": [{"name": "Artist A"}, {"name": "Artist B"}],
            "album": {"name": "Album", "images": [{"url": "https://i.scdn.co/image/test"}]}
        });
        let track = normalize_track(Some(&raw)).unwrap();
        assert_eq!(track["source"], "spotify");
        assert_eq!(track["spotifyID"], "abc123");
        assert_eq!(track["title"], "Song");
        assert_eq!(track["artist"], "Artist A, Artist B");
        assert_eq!(track["album"], "Album");
        assert_eq!(track["duration"], 123);
        assert_eq!(track["coverURL"], "https://i.scdn.co/image/test");
    }

    #[test]
    fn skips_unavailable_and_local_track_entries() {
        let raw = json!({"is_local": true, "name": "Local", "artists": []});
        assert!(normalize_track(Some(&raw)).is_none());
        assert!(normalize_track(None).is_none());
    }

    #[test]
    fn bulk_playlist_import_deduplicates_tracks_and_preserves_order() {
        let first = json!({"spotifyID": "one", "title": "First"});
        let duplicate = json!({"spotifyID": "one", "title": "Duplicate"});
        let second = json!({"spotifyID": "two", "title": "Second"});
        let tracks = deduplicate_playlist_tracks(vec![
            vec![first.clone(), second.clone()],
            vec![duplicate, json!({"spotifyID": "three"})],
        ]);
        assert_eq!(tracks, vec![first, second, json!({"spotifyID": "three"})]);
    }
}
