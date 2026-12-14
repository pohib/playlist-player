//! Provider URL parsing shared by the native import and playback pipelines.
//!
//! This deliberately accepts only direct track and playlist links. In
//! particular, VK profile/audio-wall URLs are not treated as import targets.

use anyhow::Context;
use url::Url;

pub mod spotify;
pub mod vk;
pub mod yandex;
pub mod yandex_oauth;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderLink {
    VkTrack {
        owner_id: i64,
        track_id: u64,
        access_key: Option<String>,
    },
    VkPlaylist {
        owner_id: i64,
        playlist_id: u64,
        access_key: Option<String>,
    },
    YandexTrack {
        track_id: u64,
        album_id: Option<u64>,
    },
    YandexPlaylist {
        owner: String,
        kind: u64,
    },
    YandexUuidPlaylist {
        uuid: String,
    },
    SpotifyTrack {
        id: String,
    },
    SpotifyPlaylist {
        id: String,
    },
}

/// VK short links are expanded before normal provider parsing. The redirect
/// target is accepted only when it remains on an official VK web host.
pub fn is_vk_short_link(input: &str) -> bool {
    let normalized = if input.starts_with("http://") || input.starts_with("https://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    Url::parse(&normalized).ok().is_some_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some_and(|host| {
                host.trim_start_matches("www.")
                    .eq_ignore_ascii_case("vk.cc")
            })
    })
}

pub fn expand_vk_short_link(input: &str) -> anyhow::Result<String> {
    if !is_vk_short_link(input) {
        return Ok(input.trim().to_owned());
    }
    let normalized = if input.starts_with("http://") || input.starts_with("https://") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let host = url
                .host_str()
                .unwrap_or_default()
                .trim_start_matches("www.");
            let allowed = if host.eq_ignore_ascii_case("vk.cc") {
                matches!(url.scheme(), "http" | "https")
            } else {
                url.scheme() == "https"
                    && matches!(host, "vk.com" | "vk.ru" | "m.vk.com" | "m.vk.ru")
            };
            if allowed && attempt.previous().len() < 8 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    let response = client
        .get(&normalized)
        .send()
        .context("Не удалось раскрыть короткую ссылку VK")?
        .error_for_status()
        .context("Короткая ссылка VK вернула ошибку")?;
    let target = response.url();
    let host = target
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    if target.scheme() != "https" || !matches!(host, "vk.com" | "vk.ru" | "m.vk.com" | "m.vk.ru") {
        anyhow::bail!("Короткая ссылка ведёт не на официальный сайт VK");
    }
    Ok(target.to_string())
}

/// Fetch metadata for a supported public VK/Yandex link.
pub fn import_link(input: &str) -> anyhow::Result<(String, Vec<serde_json::Value>)> {
    use anyhow::Context;
    let expanded = expand_vk_short_link(input)?;
    let link = ProviderLink::parse(&expanded).map_err(anyhow::Error::msg)?;
    match link {
        ProviderLink::VkTrack {
            owner_id,
            track_id,
            access_key,
        } => {
            let mut client = vk::VkClient::new()?;
            let track = client
                .fetch_track(owner_id, track_id, access_key.as_deref(), Some(&expanded))
                .context("Не удалось импортировать трек VK")?;
            let title = track
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Трек VK")
                .to_owned();
            Ok((title, vec![track]))
        }
        ProviderLink::VkPlaylist {
            owner_id,
            playlist_id,
            access_key,
        } => vk::VkClient::new()?.fetch_playlist(
            owner_id,
            playlist_id,
            access_key.as_deref(),
            Some(&expanded),
        ),
        ProviderLink::YandexTrack { track_id, album_id } => {
            let track = yandex::YandexClient::new("")?
                .fetch_track(track_id, album_id)
                .context("Не удалось импортировать трек Яндекс Музыки")?;
            let title = track
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Трек Яндекс Музыки")
                .to_owned();
            Ok((title, vec![track]))
        }
        ProviderLink::YandexPlaylist { owner, kind } => {
            yandex::YandexClient::new("")?.fetch_playlist(&owner, kind)
        }
        ProviderLink::YandexUuidPlaylist { uuid } => {
            yandex::YandexClient::new("")?.fetch_uuid_playlist(&uuid)
        }
        ProviderLink::SpotifyTrack { id } => {
            let track = spotify::SpotifyClient::new()?.fetch_track(&id)?;
            let title = track
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Трек Spotify")
                .to_owned();
            Ok((title, vec![track]))
        }
        ProviderLink::SpotifyPlaylist { id } => spotify::SpotifyClient::new()?.fetch_playlist(&id),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Vk,
    Yandex,
    Spotify,
}

impl ProviderLink {
    pub fn provider(&self) -> Provider {
        match self {
            Self::VkTrack { .. } | Self::VkPlaylist { .. } => Provider::Vk,
            Self::YandexTrack { .. }
            | Self::YandexPlaylist { .. }
            | Self::YandexUuidPlaylist { .. } => Provider::Yandex,
            Self::SpotifyTrack { .. } | Self::SpotifyPlaylist { .. } => Provider::Spotify,
        }
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let input = input.trim();
        if input.is_empty() || input.len() > 4096 {
            return Err("Ссылка пуста или слишком длинная".into());
        }
        let normalized = if input.starts_with("http://") || input.starts_with("https://") {
            input.to_owned()
        } else {
            format!("https://{input}")
        };
        let url = Url::parse(&normalized).map_err(|_| "Некорректная ссылка".to_owned())?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Поддерживаются только обычные HTTP(S)-ссылки".into());
        }
        let host = url
            .host_str()
            .unwrap_or_default()
            .trim_start_matches("www.")
            .to_ascii_lowercase();
        let segments = url
            .path_segments()
            .map(|s| s.collect::<Vec<_>>())
            .unwrap_or_default();

        if matches!(host.as_str(), "vk.com" | "vk.ru" | "m.vk.com" | "m.vk.ru") {
            if let Some(z) = url
                .query_pairs()
                .find(|(k, _)| k == "z")
                .map(|(_, v)| v.into_owned())
            {
                if let Some(value) = z.strip_prefix("audio_playlist") {
                    return parse_vk_playlist(value);
                }
                if let Some(value) = z.strip_prefix("audio") {
                    return parse_vk_track(value);
                }
            }
            if let Some(audio) = segments.iter().find(|s| s.starts_with("audio")) {
                return parse_vk_track(audio.trim_start_matches("audio"));
            }
            return Err(
                "VK: поддерживаются только ссылки на отдельный трек или публичный плейлист".into(),
            );
        }

        if matches!(host.as_str(), "open.spotify.com" | "spotify.com") {
            let kind = segments.first().copied().unwrap_or_default();
            let id = segments.get(1).copied().unwrap_or_default();
            if id.len() >= 10 && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return match kind {
                    "track" => Ok(Self::SpotifyTrack { id: id.to_owned() }),
                    "playlist" => Ok(Self::SpotifyPlaylist { id: id.to_owned() }),
                    _ => {
                        Err("Spotify: поддерживаются ссылки на отдельный трек или плейлист".into())
                    }
                };
            }
            return Err("Spotify: некорректная ссылка на трек или плейлист".into());
        }

        if matches!(
            host.as_str(),
            "music.yandex.ru" | "music.yandex.com" | "yandex.ru"
        ) {
            if let Some(i) = segments.iter().position(|s| *s == "album") {
                if let Some(album) = segments.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                    if segments.get(i + 2) == Some(&"track") {
                        if let Some(track) = segments.get(i + 3).and_then(|v| v.parse::<u64>().ok())
                        {
                            return Ok(Self::YandexTrack {
                                track_id: track,
                                album_id: Some(album),
                            });
                        }
                    }
                }
            }
            if let Some(i) = segments.iter().position(|s| *s == "track") {
                if let Some(track) = segments.get(i + 1).and_then(|v| v.parse::<u64>().ok()) {
                    return Ok(Self::YandexTrack {
                        track_id: track,
                        album_id: None,
                    });
                }
            }
            if let Some(i) = segments.iter().position(|s| *s == "users") {
                if let (Some(owner), Some(kind)) = (
                    segments.get(i + 1),
                    segments.get(i + 3).and_then(|v| v.parse::<u64>().ok()),
                ) {
                    if segments.get(i + 2) == Some(&"playlists") && !owner.is_empty() {
                        return Ok(Self::YandexPlaylist {
                            owner: (*owner).to_owned(),
                            kind,
                        });
                    }
                }
            }
            if let Some(i) = segments
                .iter()
                .position(|s| *s == "playlists" || *s == "playlist")
            {
                if let Some(uuid) = segments
                    .get(i + 1)
                    .filter(|v| !v.is_empty() && v.len() <= 128)
                {
                    if uuid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        return Ok(Self::YandexUuidPlaylist {
                            uuid: (*uuid).to_owned(),
                        });
                    }
                }
            }
            return Err("Яндекс Музыка: поддерживаются ссылки на трек или плейлист".into());
        }

        Err("Источник ссылки не поддерживается. Используй ссылку VK или Яндекс Музыки".into())
    }
}

fn parse_vk_track(value: &str) -> Result<ProviderLink, String> {
    let (id, key) = value
        .trim_start_matches('=')
        .split_once('_')
        .ok_or("Некорректная ссылка на трек VK")?;
    let owner_id = id
        .parse::<i64>()
        .map_err(|_| "Некорректный владелец трека VK")?;
    let mut parts = key.splitn(2, '_');
    let track_id = parts
        .next()
        .unwrap_or_default()
        .parse::<u64>()
        .map_err(|_| "Некорректный ID трека VK")?;
    let access_key = parts.next().filter(|s| !s.is_empty()).map(str::to_owned);
    Ok(ProviderLink::VkTrack {
        owner_id,
        track_id,
        access_key,
    })
}

fn parse_vk_playlist(value: &str) -> Result<ProviderLink, String> {
    let value = value.trim_start_matches('=');
    let mut parts = value.splitn(3, '_');
    let owner_id = parts
        .next()
        .unwrap_or_default()
        .parse::<i64>()
        .map_err(|_| "Некорректный владелец плейлиста VK")?;
    let playlist_id = parts
        .next()
        .unwrap_or_default()
        .parse::<u64>()
        .map_err(|_| "Некорректный ID плейлиста VK")?;
    let access_key = parts.next().filter(|s| !s.is_empty()).map(str::to_owned);
    Ok(ProviderLink::VkPlaylist {
        owner_id,
        playlist_id,
        access_key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_https_vk_short_links_for_expansion() {
        assert!(is_vk_short_link("https://vk.cc/abc123"));
        assert!(is_vk_short_link("http://vk.cc/abc123"));
        assert!(!is_vk_short_link("https://example.com/abc123"));
        assert!(!is_vk_short_link("https://vk.cc.evil.example/abc123"));
    }

    #[test]
    fn parses_vk_track_and_public_playlist_links() {
        assert_eq!(
            ProviderLink::parse("https://vk.com/audio-123_456_abcd").unwrap(),
            ProviderLink::VkTrack {
                owner_id: -123,
                track_id: 456,
                access_key: Some("abcd".into())
            }
        );
        assert_eq!(
            ProviderLink::parse("https://vk.com/audio?z=audio_playlist-123_77_hash").unwrap(),
            ProviderLink::VkPlaylist {
                owner_id: -123,
                playlist_id: 77,
                access_key: Some("hash".into())
            }
        );
    }

    #[test]
    fn parses_yandex_track_and_playlist_links() {
        assert_eq!(
            ProviderLink::parse("https://music.yandex.ru/album/42/track/77").unwrap(),
            ProviderLink::YandexTrack {
                track_id: 77,
                album_id: Some(42)
            }
        );
        assert_eq!(
            ProviderLink::parse("music.yandex.ru/users/demo/playlists/3").unwrap(),
            ProviderLink::YandexPlaylist {
                owner: "demo".into(),
                kind: 3
            }
        );
        assert_eq!(
            ProviderLink::parse("https://music.yandex.ru/playlists/abc-123").unwrap(),
            ProviderLink::YandexUuidPlaylist {
                uuid: "abc-123".into()
            }
        );
    }

    #[test]
    fn parses_spotify_track_and_playlist_links_only() {
        assert_eq!(
            ProviderLink::parse("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC").unwrap(),
            ProviderLink::SpotifyTrack {
                id: "4uLU6hMCjMI75M1A2tKUQC".into()
            }
        );
        assert_eq!(
            ProviderLink::parse("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc")
                .unwrap(),
            ProviderLink::SpotifyPlaylist {
                id: "37i9dQZF1DXcBWIGoYBM5M".into()
            }
        );
        assert!(
            ProviderLink::parse("https://open.spotify.com/artist/12345678901234567890").is_err()
        );
    }

    #[test]
    fn rejects_vk_profiles_and_untrusted_or_malformed_urls() {
        assert!(ProviderLink::parse("https://vk.com/id123").is_err());
        assert!(ProviderLink::parse("https://vk.com/audio-not-a-track").is_err());
        assert!(ProviderLink::parse("https://example.com/audio-1_2").is_err());
        assert!(ProviderLink::parse("javascript:alert(1)").is_err());
        assert!(ProviderLink::parse("").is_err());
    }
}
