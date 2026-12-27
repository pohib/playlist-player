#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(windows)]
mod file_drop;

use anyhow::Context;
use playlist_player_native::{
    credential_store::{self, YandexTokens},
    eq::{EqBand, EqFilterType, EqSettings, MAX_EQ_BANDS},
    library::{Library, FAVORITES_ID},
    media_keys,
    playback::{AudioPlayer, PlaybackQueue, QueueTrack, RepeatMode, SleepTimer, SleepTimerMode},
    providers::{
        self,
        yandex_oauth::{DevicePoll, YandexOAuth},
    },
    storage, updater, AppWindow, DownloadFailureInfo, PlaylistInfo, QueueItemInfo, RecentTrackInfo,
    SpotifyPlaylistInfo, TrackInfo, YandexPlaylistInfo,
};
use serde_json::json;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{cell::RefCell, rc::Rc};

thread_local! {
    // Covers are immutable UUID-named files in the native cache. Reuse decoded
    // Slint images across library refreshes instead of reopening them on every
    // playlist mutation; cap the cache to keep memory bounded.
    static COVER_CACHE: RefCell<HashMap<PathBuf, slint::Image>> =
        RefCell::new(HashMap::new());
}

fn format_duration(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn show_notification(
    window: &AppWindow,
    timer: &slint::Timer,
    title: &str,
    message: &str,
    kind: i32,
) {
    window.set_notification_title(title.into());
    window.set_notification_message(message.into());
    window.set_notification_kind(kind);
    window.set_notification_visible(true);
    let weak = window.as_weak();
    timer.start(
        slint::TimerMode::SingleShot,
        Duration::from_secs(5),
        move || {
            if let Some(window) = weak.upgrade() {
                window.set_notification_visible(false);
            }
        },
    );
}

fn cached_cover_image(path: &str) -> slint::Image {
    let path = PathBuf::from(path);
    COVER_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(image) = cache.get(&path) {
            return image.clone();
        }
        let image = slint::Image::load_from_path(Path::new(&path)).unwrap_or_default();
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(path, image.clone());
        image
    })
}

fn playlist_cover_images(playlist: &serde_json::Value) -> [slint::Image; 4] {
    let empty = slint::Image::default();
    if let Some(custom) = playlist
        .get("customCover")
        .and_then(serde_json::Value::as_str)
    {
        return [
            cached_cover_image(custom),
            empty.clone(),
            empty.clone(),
            empty,
        ];
    }
    let mut paths: Vec<&str> = Vec::new();
    if let Some(tracks) = playlist.get("tracks").and_then(serde_json::Value::as_array) {
        for track in tracks {
            if let Some(path) = track
                .get("customCoverPath")
                .or_else(|| track.get("coverPath"))
                .and_then(serde_json::Value::as_str)
            {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
            if paths.len() == 4 {
                break;
            }
        }
    }
    let mut images = [empty.clone(), empty.clone(), empty.clone(), empty];
    for (index, path) in paths.iter().enumerate() {
        images[index] = cached_cover_image(path);
    }
    images
}

fn playlist_cover_image(playlist: &serde_json::Value) -> slint::Image {
    let images = playlist_cover_images(playlist);
    images
        .into_iter()
        .find(|image| image.size().width > 0)
        .unwrap_or_default()
}

fn refresh_history_widgets(
    window: &AppWindow,
    history: &playlist_player_native::history::PlaybackHistory,
    library: &Library,
) {
    let recent = history
        .recent_tracks(8)
        .into_iter()
        .filter_map(|entry| {
            let playlist_id = entry.get("playlistId")?.as_str()?;
            let track_id = entry.get("trackId")?.as_str()?;
            let track = library
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str) == Some(playlist_id)
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str) == Some(track_id)
                    })
                })?;
            let cover = track
                .get("customCoverPath")
                .or_else(|| track.get("coverPath"))
                .and_then(serde_json::Value::as_str)
                .map(cached_cover_image)
                .unwrap_or_default();
            Some(RecentTrackInfo {
                playlist_id: playlist_id.into(),
                id: track_id.into(),
                title: track
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .or_else(|| entry.get("title").and_then(serde_json::Value::as_str))
                    .unwrap_or("Без названия")
                    .into(),
                artist: track
                    .get("artist")
                    .and_then(serde_json::Value::as_str)
                    .or_else(|| entry.get("artist").and_then(serde_json::Value::as_str))
                    .unwrap_or("Неизвестный исполнитель")
                    .into(),
                cover,
            })
        })
        .collect::<Vec<_>>();
    window.set_recent_tracks(ModelRc::new(VecModel::from(recent)));

    let (seconds, count) = history.weekly_summary();
    let minutes = seconds / 60;
    let listening = if minutes < 60 {
        format!("{minutes} мин")
    } else {
        format!("{} ч {} мин", minutes / 60, minutes % 60)
    };
    let unit = match count % 100 {
        11..=14 => "запусков",
        _ => match count % 10 {
            1 => "запуск",
            2..=4 => "запуска",
            _ => "запусков",
        },
    };
    window.set_weekly_listening_text(listening.into());
    window.set_weekly_track_count_text(format!("{count} {unit}").into());
}

fn spotify_playlist_rows(
    playlists: &[providers::spotify::SpotifyPlaylist],
    selected: &std::collections::HashSet<String>,
) -> Vec<SpotifyPlaylistInfo> {
    playlists
        .iter()
        .map(|playlist| SpotifyPlaylistInfo {
            id: playlist.id.clone().into(),
            title: playlist.title.clone().into(),
            track_count: format!("{} треков", playlist.track_count).into(),
            cover: playlist
                .cover_path
                .as_deref()
                .map(cached_cover_image)
                .unwrap_or_default(),
            is_selected: selected.contains(&playlist.id),
        })
        .collect()
}

fn is_syncable_provider_playlist_url(value: &str) -> bool {
    matches!(
        providers::ProviderLink::parse(value),
        Ok(providers::ProviderLink::VkPlaylist { .. }
            | providers::ProviderLink::YandexPlaylist { .. }
            | providers::ProviderLink::YandexUuidPlaylist { .. }
            | providers::ProviderLink::SpotifyPlaylist { .. })
    )
}

fn refresh_window(window: &AppWindow, library: &Library, selected_id: Option<&str>) {
    window.set_selected_playlist_syncable(false);
    window.set_selected_playlist_remove_missing(false);
    window.set_selected_playlist_has_downloads(false);
    window.set_offline_downloaded_count(0);
    window.set_offline_total_count(0);
    window.set_offline_download_progress(0.0);
    window.set_selected_playlist_has_custom_cover(false);
    window.set_selected_track_has_custom_cover(false);
    window.set_selected_track_downloadable(false);
    window.set_selected_track_is_offline(false);
    let query = window.get_search_query().trim().to_lowercase();
    let playlists = library
        .ordered()
        .into_iter()
        .filter(|playlist| {
            if query.is_empty() {
                return true;
            }
            let title = playlist
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let tracks = playlist.get("tracks").and_then(serde_json::Value::as_array);
            title.to_lowercase().contains(&query)
                || tracks.is_some_and(|items| {
                    items.iter().any(|track| {
                        let title = track
                            .get("title")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default();
                        let artist = track
                            .get("artist")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default();
                        title.to_lowercase().contains(&query)
                            || artist.to_lowercase().contains(&query)
                    })
                })
        })
        .map(|playlist| {
            let id = playlist
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let title = playlist
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Без названия");
            let count = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .map_or(0, Vec::len);
            let covers = playlist_cover_images(playlist);
            PlaylistInfo {
                id: id.into(),
                title: title.into(),
                track_count: format!("{count} треков").into(),
                is_pinned: playlist
                    .get("isPinned")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                is_favorites: id == FAVORITES_ID,
                cover: covers[0].clone(),
                cover2: covers[1].clone(),
                cover3: covers[2].clone(),
                cover4: covers[3].clone(),
            }
        })
        .collect::<Vec<_>>();
    window.set_playlists(ModelRc::new(VecModel::from(playlists)));

    if let Some(id) = selected_id {
        if let Some(playlist) = library
            .all()
            .iter()
            .find(|p| p.get("id").and_then(serde_json::Value::as_str) == Some(id))
        {
            window.set_selected_playlist_syncable(
                playlist
                    .get("sourceURL")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(is_syncable_provider_playlist_url)
                    || playlist
                        .get("spotifyID")
                        .and_then(serde_json::Value::as_str)
                        .is_some(),
            );
            window.set_selected_playlist_remove_missing(
                playlist
                    .get("removeMissingOnSync")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            );
            window.set_selected_playlist_has_custom_cover(
                playlist
                    .get("customCover")
                    .and_then(serde_json::Value::as_str)
                    .is_some(),
            );
            let offline_counts = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .map(|tracks| {
                    let provider_tracks = tracks
                        .iter()
                        .filter(|track| {
                            matches!(
                                track.get("source").and_then(serde_json::Value::as_str),
                                Some("vk" | "yandex")
                            )
                        })
                        .collect::<Vec<_>>();
                    let downloaded = provider_tracks
                        .iter()
                        .filter(|track| {
                            track
                                .get("localPath")
                                .and_then(serde_json::Value::as_str)
                                .is_some_and(|path| Path::new(path).is_file())
                        })
                        .count();
                    (provider_tracks.len() as i32, downloaded as i32)
                })
                .unwrap_or_default();
            window.set_offline_total_count(offline_counts.0);
            window.set_offline_downloaded_count(offline_counts.1);
            window.set_offline_download_progress(if offline_counts.0 > 0 {
                offline_counts.1 as f32 / offline_counts.0 as f32
            } else {
                0.0
            });
            window.set_selected_playlist_has_downloads(offline_counts.1 > 0);
            let title = playlist
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Без названия");
            let playlist_tracks = playlist.get("tracks").and_then(serde_json::Value::as_array);
            let total_seconds = playlist_tracks
                .into_iter()
                .flatten()
                .filter_map(|track| track.get("duration").and_then(serde_json::Value::as_u64))
                .sum::<u64>();
            let track_count = playlist_tracks.map_or(0, Vec::len);
            let provider = if playlist
                .get("spotifyID")
                .and_then(serde_json::Value::as_str)
                .is_some()
            {
                "Spotify"
            } else if playlist
                .get("sourceURL")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|url| url.contains("music.yandex") || url.contains("yandex.ru"))
            {
                "Яндекс Музыка"
            } else if playlist
                .get("sourceURL")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|url| url.contains("vk.com") || url.contains("vk.ru"))
            {
                "VK"
            } else {
                "Локальная медиатека"
            };
            let duration = if total_seconds > 0 {
                format!(" · {} мин", (total_seconds + 30) / 60)
            } else {
                String::new()
            };
            let count_label = if track_count == 1 {
                "1 трек".to_string()
            } else {
                format!("{track_count} треков")
            };
            let metadata = format!("{count_label}{duration} · {provider}");
            window.set_selected_playlist_metadata(metadata.into());
            let tracks = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .map(|track| {
                    let seconds = track.get("duration").and_then(serde_json::Value::as_u64);
                    TrackInfo {
                        id: track
                            .get("id")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default()
                            .into(),
                        title: track
                            .get("title")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("Без названия")
                            .into(),
                        artist: track
                            .get("artist")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("Неизвестный исполнитель")
                            .into(),
                        duration: seconds
                            .map(format_duration)
                            .unwrap_or_else(|| "—:—".to_string())
                            .into(),
                        cover: track
                            .get("customCoverPath")
                            .or_else(|| track.get("coverPath"))
                            .and_then(serde_json::Value::as_str)
                            .map(cached_cover_image)
                            .unwrap_or_default(),
                        is_missing: track.get("source").and_then(serde_json::Value::as_str)
                            == Some("local")
                            && track
                                .get("localPath")
                                .and_then(serde_json::Value::as_str)
                                .is_some_and(|path| {
                                    !path.trim().is_empty() && !Path::new(path).is_file()
                                }),
                        is_selected: false,
                    }
                })
                .collect::<Vec<_>>();
            window.set_selected_playlist_id(id.into());
            window.set_selected_playlist_title(title.into());
            window.set_selected_playlist_cover(playlist_cover_image(playlist));
            let selected_track_id = window.get_selected_track_id().to_string();
            let selected_track = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .and_then(|items| {
                    items.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(selected_track_id.as_str())
                    })
                });
            window.set_selected_track_downloadable(
                selected_track
                    .and_then(|track| track.get("source"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|source| matches!(source, "vk" | "yandex")),
            );
            window.set_selected_track_is_offline(
                selected_track
                    .and_then(|track| track.get("source"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|source| matches!(source, "vk" | "yandex"))
                    && selected_track
                        .and_then(|track| track.get("localPath"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|path| Path::new(path).is_file()),
            );
            window.set_selected_track_has_custom_cover(
                selected_track
                    .and_then(|track| track.get("customCoverPath"))
                    .and_then(serde_json::Value::as_str)
                    .is_some(),
            );
            let selected_cover = playlist
                .get("tracks")
                .and_then(serde_json::Value::as_array)
                .and_then(|items| {
                    items.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(selected_track_id.as_str())
                    })
                })
                .and_then(|track| {
                    track
                        .get("customCoverPath")
                        .or_else(|| track.get("coverPath"))
                })
                .and_then(serde_json::Value::as_str)
                .map(cached_cover_image)
                .unwrap_or_default();
            window.set_selected_track_cover(selected_cover);
            window.set_rename_playlist_title(title.into());
            window.set_tracks(ModelRc::new(VecModel::from(tracks)));
            if window.get_selected_track_id().is_empty() {
                window.set_selected_track_title("".into());
                window.set_selected_track_artist("".into());
            }
            return;
        }
    }
    window.set_selected_playlist_id("".into());
    window.set_selected_playlist_title("".into());
    window.set_selected_playlist_metadata("".into());
    window.set_selected_playlist_cover(slint::Image::default());
    window.set_selected_track_cover(slint::Image::default());
    window.set_selected_track_id("".into());
    window.set_selected_track_title("".into());
    window.set_selected_track_artist("".into());
    window.set_rename_playlist_title("".into());
    window.set_tracks(ModelRc::new(VecModel::from(Vec::<TrackInfo>::new())));
}

enum YandexAuthEvent {
    Device {
        user_code: String,
        verification_url: String,
        expires_in: u64,
    },
    Connected,
    Cancelled,
    Failed(String),
}

enum SpotifyAuthEvent {
    Connected,
    Failed(String),
}

enum SpotifyPlaylistEvent {
    Loaded(Vec<providers::spotify::SpotifyPlaylist>),
    Failed(String),
}

enum YandexPlaylistEvent {
    Loaded(Vec<serde_json::Value>),
    Failed(String),
}

enum PlaylistSyncEvent {
    Loaded {
        playlist_id: String,
        tracks: Vec<serde_json::Value>,
        match_source_order: bool,
    },
    Failed {
        playlist_id: String,
        error: String,
    },
}

enum ProviderMediaEvent {
    VkTrackImported {
        playlist_id: String,
        track_id: String,
        result: Result<serde_json::Value, String>,
    },
    TrackDownloaded {
        playlist_id: String,
        track_id: String,
        result: Result<PathBuf, String>,
    },
    Single {
        playlist_id: String,
        track_id: String,
        result: Result<PathBuf, String>,
    },
    StreamingReady {
        playlist_id: String,
        track_id: String,
        result: Result<playlist_player_native::streaming::StreamingSource, String>,
    },
    StreamCached {
        playlist_id: String,
        track_id: String,
        result: Result<PathBuf, String>,
    },
    SingleProgress {
        playlist_id: String,
        track_id: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    PlaylistProgress {
        playlist_id: String,
        completed: usize,
        total: usize,
        track_id: String,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        downloaded_path: Option<PathBuf>,
    },
    PlaylistFinished {
        playlist_id: String,
        recovered_track_ids: Vec<String>,
        report: playlist_player_native::download::PlaylistDownloadReport,
    },
}

#[derive(Clone, Debug)]
struct PendingImport {
    files: Vec<PathBuf>,
    folder_groups: Vec<playlist_player_native::media::FolderGroup>,
    preflight_errors: Vec<String>,
    tracks: Vec<serde_json::Value>,
    suggested_title: String,
    source_url: Option<String>,
}

fn import_audio_paths(
    paths: &[PathBuf],
    covers_dir: &Path,
) -> (Vec<serde_json::Value>, Vec<String>) {
    let mut tracks = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        match playlist_player_native::media::read_metadata(path, covers_dir) {
            Ok(meta) => tracks.push(json!({
                "id": uuid::Uuid::new_v4().to_string(),
                "source": "local",
                "title": meta.title,
                "artist": meta.artist,
                "duration": meta.duration,
                "localPath": meta.path,
                "coverPath": meta.cover_path
            })),
            Err(error) => errors.push(format!("{}: {error:#}", path.display())),
        }
    }
    (tracks, errors)
}

fn queue_track_from_metadata(track: &serde_json::Value) -> Option<QueueTrack> {
    let id = track.get("id")?.as_str()?.to_owned();
    let source = track.get("source").and_then(serde_json::Value::as_str);
    let provider_track = matches!(source, Some("vk" | "yandex"));
    let local_path = track
        .get("localPath")
        .and_then(serde_json::Value::as_str)
        .filter(|path| Path::new(path).is_file());

    if !provider_track && local_path.is_none() {
        return None;
    }

    Some(QueueTrack {
        id,
        // Provider tracks remain queueable if their cache is absent or stale;
        // playback will resolve them through the normal provider pipeline.
        path: local_path.map(PathBuf::from).unwrap_or_default(),
    })
}

fn build_playback_queue(
    library: &Library,
    playlist_id: &str,
    selected_id: Option<&str>,
) -> PlaybackQueue {
    let tracks = library
        .all()
        .iter()
        .find(|playlist| {
            playlist.get("id").and_then(serde_json::Value::as_str) == Some(playlist_id)
        })
        .and_then(|playlist| playlist.get("tracks"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(queue_track_from_metadata)
        .collect();
    let mut queue = PlaybackQueue::default();
    queue.replace(tracks, selected_id);
    queue
}

fn rebuild_playback_queue(
    queue: &mut PlaybackQueue,
    library: &Library,
    playlist_id: &str,
    selected_id: Option<&str>,
) {
    let replacement = build_playback_queue(library, playlist_id, selected_id);
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    queue.replace_preserving_modes(replacement.tracks().to_vec(), selected_id, seed);
}

fn queue_track_metadata(
    library: &Library,
    playlist_id: &str,
    track_id: &str,
) -> Option<serde_json::Value> {
    library
        .all()
        .iter()
        .find(|playlist| {
            playlist.get("id").and_then(serde_json::Value::as_str) == Some(playlist_id)
        })?
        .get("tracks")?
        .as_array()?
        .iter()
        .find(|track| track.get("id").and_then(serde_json::Value::as_str) == Some(track_id))
        .cloned()
}

fn refresh_queue_view(window: &AppWindow, library: &Library, queue: &PlaybackQueue) {
    let current_index = queue.current_index();
    let items = queue
        .ordered_tracks()
        .enumerate()
        .map(|(index, queued)| {
            let metadata = library.all().iter().find_map(|playlist| {
                playlist
                    .get("tracks")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| {
                        tracks.iter().find(|track| {
                            track.get("id").and_then(serde_json::Value::as_str)
                                == Some(queued.id.as_str())
                        })
                    })
            });
            let duration = metadata
                .and_then(|track| track.get("duration"))
                .and_then(serde_json::Value::as_u64)
                .map(format_duration)
                .unwrap_or_else(|| "--:--".to_owned());
            QueueItemInfo {
                id: queued.id.clone().into(),
                title: metadata
                    .and_then(|track| track.get("title"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_else(|| {
                        queued
                            .path
                            .file_stem()
                            .and_then(|v| v.to_str())
                            .unwrap_or("Без названия")
                    })
                    .into(),
                artist: metadata
                    .and_then(|track| track.get("artist"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Неизвестный исполнитель")
                    .into(),
                duration: duration.into(),
                cover: metadata
                    .and_then(|track| {
                        track
                            .get("customCoverPath")
                            .or_else(|| track.get("coverPath"))
                    })
                    .and_then(serde_json::Value::as_str)
                    .map(cached_cover_image)
                    .unwrap_or_default(),
                is_current: current_index == Some(index),
            }
        })
        .collect::<Vec<_>>();
    window.set_queue_items(ModelRc::new(VecModel::from(items)));
}

fn track_asset_paths(track: &serde_json::Value) -> Vec<String> {
    ["localPath", "coverPath", "customCoverPath"]
        .iter()
        .filter_map(|field| {
            track
                .get(*field)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .collect()
}

fn playlist_asset_paths(playlist: &serde_json::Value) -> Vec<String> {
    let mut paths = playlist
        .get("customCover")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .into_iter()
        .collect::<Vec<_>>();
    if let Some(tracks) = playlist.get("tracks").and_then(serde_json::Value::as_array) {
        for track in tracks {
            paths.extend(track_asset_paths(track));
        }
    }
    paths
}

fn cleanup_unreferenced_assets(library: &Library, data_dir: &std::path::Path, paths: &[String]) {
    let roots = [data_dir.join("downloads"), data_dir.join("covers")];
    let referenced = library.referenced_asset_paths();
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        if path.is_empty() || !seen.insert(path.as_str()) || referenced.contains(path) {
            continue;
        }
        for root in &roots {
            match storage::remove_managed_file(root, Path::new(path)) {
                Ok(true) => break,
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, path, "could not clean up unreferenced managed asset");
                    break;
                }
            }
        }
    }
}

fn persist(library: &Library, data_dir: &std::path::Path) {
    if let Err(error) = storage::save_library(data_dir, library.all()) {
        tracing::error!(%error, "could not save library");
    }
}

fn startup_log_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("PlaylistPlayer")
        .join("logs")
        .join("startup.log")
}

fn append_startup_log(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{contents}");
        let _ = file.flush();
    }
}

#[cfg(windows)]
fn native_window_handle(window: &AppWindow) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let persistent_handle = window.window().window_handle();
    let handle = persistent_handle.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

fn yandex_client_for_playlist() -> anyhow::Result<providers::yandex::YandexClient> {
    let Some(mut tokens) = credential_store::load_yandex_tokens()? else {
        return providers::yandex::YandexClient::new("");
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    if tokens.expires_at.is_none_or(|expires| expires <= now + 90) {
        if let Some(refresh_token) = tokens.refresh_token.clone() {
            let (access, refresh, expires_in) = YandexOAuth::new()?.refresh(&refresh_token)?;
            tokens.access_token = access;
            if let Some(refresh) = refresh {
                tokens.refresh_token = Some(refresh);
            }
            tokens.expires_at = (expires_in > 0).then(|| now.saturating_add(expires_in));
            credential_store::store_yandex_tokens(&tokens)?;
        } else if tokens.expires_at.is_some_and(|expires| expires <= now) {
            anyhow::bail!("Токен Яндекс Музыки истёк. Переподключите аккаунт.");
        }
    }
    providers::yandex::YandexClient::new(tokens.access_token)
}

fn open_external_url(value: &str) -> anyhow::Result<()> {
    let url = url::Url::parse(value)?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some(
                "vk.com"
                    | "music.yandex.ru"
                    | "open.spotify.com"
                    | "ya.ru"
                    | "passport.yandex.ru"
                    | "oauth.yandex.ru"
            )
        )
    {
        anyhow::bail!("Недопустимый адрес внешнего источника");
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let operation = "open\0".encode_utf16().collect::<Vec<_>>();
        let target = std::ffi::OsStr::new(url.as_str())
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            anyhow::bail!("Windows не смогла открыть ссылку источника");
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        anyhow::bail!("Открытие внешних ссылок поддерживается в Windows-сборке")
    }
}

fn parse_playback_clock(value: &str) -> Option<Duration> {
    let (minutes, seconds) = value.trim().split_once(':')?;
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    if seconds >= 60 {
        return None;
    }
    Some(Duration::from_secs(
        minutes.saturating_mul(60).saturating_add(seconds),
    ))
}

#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct MediaMetadataKey {
    title: String,
    artist: String,
    album: Option<String>,
    cover_url: Option<String>,
    duration: Option<Duration>,
}

#[cfg(windows)]
struct WindowsMediaSession {
    controls: souvlaki::MediaControls,
    events: mpsc::Receiver<souvlaki::MediaControlEvent>,
    last_metadata: Option<MediaMetadataKey>,
    last_playback_update: std::time::Instant,
}

#[cfg(windows)]
impl WindowsMediaSession {
    fn new(hwnd: *mut std::ffi::c_void) -> anyhow::Result<Self> {
        use souvlaki::{MediaControlEvent, MediaControls, PlatformConfig};

        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "ru.pohib.playlistplayer",
            display_name: "Playlist Player",
            hwnd: Some(hwnd),
        })?;
        let (sender, events) = mpsc::channel();
        controls.attach(move |event: MediaControlEvent| {
            let _ = sender.send(event);
        })?;

        Ok(Self {
            controls,
            events,
            last_metadata: None,
            last_playback_update: std::time::Instant::now()
                .checked_sub(Duration::from_secs(2))
                .unwrap_or_else(std::time::Instant::now),
        })
    }

    fn dispatch_events(&self, window: &AppWindow) {
        use souvlaki::MediaControlEvent;

        while let Ok(event) = self.events.try_recv() {
            match event {
                MediaControlEvent::Play => {
                    if !window.get_is_playing() {
                        window.invoke_toggle_playback();
                    }
                }
                MediaControlEvent::Pause | MediaControlEvent::Stop => {
                    if window.get_is_playing() {
                        window.invoke_toggle_playback();
                    }
                }
                MediaControlEvent::Toggle => window.invoke_toggle_playback(),
                MediaControlEvent::Next => window.invoke_next_track(),
                MediaControlEvent::Previous => window.invoke_previous_track(),
                MediaControlEvent::Seek(direction) => {
                    seek_from_media_session(window, direction, Duration::from_secs(10));
                }
                MediaControlEvent::SeekBy(direction, amount) => {
                    seek_from_media_session(window, direction, amount);
                }
                MediaControlEvent::SetPosition(position) => {
                    seek_media_session_to(window, position.0);
                }
                MediaControlEvent::SetVolume(volume) => {
                    if volume.is_finite() {
                        window.invoke_volume_changed(volume.clamp(0.0, 1.0) as f32);
                    }
                }
                MediaControlEvent::Raise => window.window().set_minimized(false),
                MediaControlEvent::OpenUri(_) | MediaControlEvent::Quit => {}
            }
        }
    }

    fn update(&mut self, window: &AppWindow, library: &Library) {
        use souvlaki::{MediaMetadata, MediaPlayback, MediaPosition};

        let title = window.get_selected_track_title().to_string();
        let artist = window.get_selected_track_artist().to_string();
        let playlist_id = window.get_selected_playlist_id().to_string();
        let track_id = window.get_selected_track_id().to_string();
        let metadata = queue_track_metadata(library, &playlist_id, &track_id);
        let album = metadata
            .as_ref()
            .and_then(|track| track.get("album"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let cover_url = metadata
            .as_ref()
            .and_then(|track| {
                track
                    .get("customCoverPath")
                    .or_else(|| track.get("coverPath"))
            })
            .and_then(serde_json::Value::as_str)
            .and_then(|path| url::Url::from_file_path(Path::new(path)).ok())
            .map(|url| url.to_string());
        let duration = parse_playback_clock(window.get_playback_duration_label().as_str());
        let metadata_key = MediaMetadataKey {
            title: title.clone(),
            artist: artist.clone(),
            album: album.clone(),
            cover_url: cover_url.clone(),
            duration,
        };

        if self.last_metadata.as_ref() != Some(&metadata_key) {
            if let Err(error) = self.controls.set_metadata(MediaMetadata {
                title: (!title.is_empty()).then_some(title.as_str()),
                artist: (!artist.is_empty()).then_some(artist.as_str()),
                album: album.as_deref(),
                cover_url: cover_url.as_deref(),
                duration,
            }) {
                tracing::debug!(%error, "could not update Windows media metadata");
            } else {
                self.last_metadata = Some(metadata_key);
            }
        }

        if self.last_playback_update.elapsed() >= Duration::from_secs(1) {
            let position = parse_playback_clock(window.get_playback_position_label().as_str())
                .unwrap_or_default();
            let progress = Some(MediaPosition(position));
            let playback = if title.is_empty() && artist.is_empty() {
                MediaPlayback::Stopped
            } else if window.get_is_playing() {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            };
            if let Err(error) = self.controls.set_playback(playback) {
                tracing::debug!(%error, "could not update Windows media playback state");
            }
            self.last_playback_update = std::time::Instant::now();
        }
    }
}

#[cfg(windows)]
fn seek_media_session_to(window: &AppWindow, position: Duration) {
    let Some(duration) = parse_playback_clock(window.get_playback_duration_label().as_str()) else {
        return;
    };
    if duration.is_zero() {
        return;
    }
    let progress = (position.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0) as f32;
    window.invoke_seek_to(progress);
}

#[cfg(windows)]
fn seek_from_media_session(
    window: &AppWindow,
    direction: souvlaki::SeekDirection,
    amount: Duration,
) {
    let current =
        parse_playback_clock(window.get_playback_position_label().as_str()).unwrap_or_default();
    let target = match direction {
        souvlaki::SeekDirection::Forward => current.saturating_add(amount),
        souvlaki::SeekDirection::Backward => current.saturating_sub(amount),
    };
    seek_media_session_to(window, target);
}

fn main() {
    let log_path = startup_log_path();
    let panic_log_path = log_path.clone();

    std::panic::set_hook(Box::new(move |panic_info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let details = format!(
            "PANIC\\nTime: {:?}\\nExecutable: {:?}\\nWorking directory: {:?}\\nThread: {:?}\\nPanic: {panic_info}\\n\\nBacktrace:\\n{backtrace}",
            std::time::SystemTime::now(),
            std::env::current_exe().ok(),
            std::env::current_dir().ok(),
            std::thread::current().name()
        );
        append_startup_log(&panic_log_path, &details);
        let description = format!(
            "Приложение аварийно завершилось. Подробный отчёт сохранён в:\\n{}\\n\\n{}",
            panic_log_path.display(),
            details
        );
        let _ = rfd::MessageDialog::new()
            .set_title("Playlist Player — аварийная ошибка")
            .set_description(description)
            .set_level(rfd::MessageLevel::Error)
            .show();
    }));

    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    append_startup_log(
        &log_path,
        &format!(
            "\\n===== STARTUP {:?} =====\\nExecutable: {:?}\\nWorking directory: {:?}\\nArguments: {:?}\\nOS: {}\\nArchitecture: {}",
            std::time::SystemTime::now(),
            std::env::current_exe().ok(),
            std::env::current_dir().ok(),
            std::env::args_os().collect::<Vec<_>>(),
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    );

    if let Err(error) = run_app() {
        let details = format!(
            "STARTUP ERROR\\nError chain: {error:#}\\n\\nBacktrace:\\n{}",
            std::backtrace::Backtrace::force_capture()
        );
        append_startup_log(&log_path, &details);
        let description = format!(
            "Не удалось запустить приложение. Подробный отчёт сохранён в:\\n{}\\n\\n{}",
            log_path.display(),
            details
        );
        let _ = rfd::MessageDialog::new()
            .set_title("Playlist Player — ошибка запуска")
            .set_description(description)
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}

fn navigate_local_track(
    library: &Rc<RefCell<Library>>,
    queue: &Rc<RefCell<PlaybackQueue>>,
    audio_player: &Option<Rc<RefCell<AudioPlayer>>>,
    weak: &slint::Weak<AppWindow>,
    direction: isize,
    automatic: bool,
) {
    let Some(window) = weak.upgrade() else {
        return;
    };
    let playlist_id = window.get_selected_playlist_id().to_string();
    let track = {
        let mut queue = queue.borrow_mut();
        let selected = if direction > 0 {
            if automatic {
                queue.next_on_completion()
            } else {
                queue.advance()
            }
        } else {
            queue.previous()
        };
        selected.map(|entry| (entry.id.clone(), entry.path.clone()))
    };
    let Some((track_id, path)) = track else {
        window.set_is_playing(false);
        return;
    };
    let model = library.borrow();
    let Some(metadata) = queue_track_metadata(&model, &playlist_id, &track_id) else {
        return;
    };
    if path.as_os_str().is_empty()
        || (matches!(
            metadata.get("source").and_then(serde_json::Value::as_str),
            Some("vk" | "yandex")
        ) && !path.is_file())
    {
        // Provider queue entries are resolved through the same asynchronous
        // selection pipeline as a click in the library, including cancellation,
        // streaming-first playback, offline caching and stale-selection guards.
        drop(model);
        window.set_selected_track_id(track_id.clone().into());
        window.invoke_select_track(track_id.into());
        return;
    }
    let Some(player) = audio_player else {
        window.set_library_status("Аудиоустройство вывода недоступно".into());
        return;
    };
    match player.borrow_mut().play(&path) {
        Ok(()) => {
            window.set_is_playing(true);
            window.set_selected_track_id(track_id.into());
            window.set_selected_track_title(
                metadata
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .into(),
            );
            window.set_selected_track_artist(
                metadata
                    .get("artist")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .into(),
            );
            window.set_selected_track_cover(
                metadata
                    .get("customCoverPath")
                    .or_else(|| metadata.get("coverPath"))
                    .and_then(serde_json::Value::as_str)
                    .map(cached_cover_image)
                    .unwrap_or_default(),
            );
        }
        Err(error) => {
            window.set_is_playing(false);
            window.set_library_status(format!("Не удалось воспроизвести трек: {error}").into());
            tracing::warn!(%error, "track navigation playback failed");
        }
    }
}

fn eq_settings_from_preferences(preferences: &serde_json::Value) -> EqSettings {
    let mut settings = EqSettings::default();
    if let Some(bands) = preferences["eqBands"].as_array() {
        // Preserve existing user curves when expanding earlier native builds:
        // five-band maps to the original five center slots; eight-band maps
        // into alternating slots of the sixteen-band logarithmic layout.
        const LEGACY_FIVE_MAP: [usize; 5] = [3, 5, 9, 11, 15];
        const LEGACY_EIGHT_MAP: [usize; 8] = [1, 3, 5, 7, 9, 11, 13, 15];
        for (index, band) in bands.iter().take(MAX_EQ_BANDS).enumerate() {
            let target = match bands.len() {
                5 => LEGACY_FIVE_MAP[index],
                8 => LEGACY_EIGHT_MAP[index],
                _ => index,
            };
            let default = settings.bands[target];
            let filter_type = EqFilterType::from_index(band["type"].as_u64().unwrap_or(0) as usize);
            settings.bands[target] = EqBand::with_options(
                band["frequencyHz"]
                    .as_f64()
                    .unwrap_or(default.frequency_hz as f64) as f32,
                band["gainDb"].as_f64().unwrap_or(default.gain_db as f64) as f32,
                band["q"].as_f64().unwrap_or(default.q as f64) as f32,
                filter_type,
                band["bypassed"].as_bool().unwrap_or(false),
            )
            .with_slope(band["slope"].as_u64().unwrap_or(default.slope as u64) as u8)
            .with_active(band["active"].as_bool().unwrap_or(true));
        }
    }
    settings.enabled = preferences["eqEnabled"].as_bool().unwrap_or(true);
    settings.output_gain_db = preferences["eqOutputGain"].as_f64().unwrap_or(0.0) as f32;
    settings
}

fn eq_settings_to_preferences(settings: EqSettings) -> serde_json::Value {
    json!({
        "eqEnabled": settings.enabled,
        "eqOutputGain": settings.output_gain_db,
        "eqBands": settings.bands.iter().map(|band| json!({
            "frequencyHz": band.frequency_hz,
            "gainDb": band.gain_db,
            "q": band.q,
            "type": band.filter_type as u8,
            "slope": band.slope,
            "bypassed": band.bypassed,
            "active": band.active
        })).collect::<Vec<_>>()
    })
}

fn eq_settings_to_external_json(settings: EqSettings) -> serde_json::Value {
    // Electron stores only the active bands and keeps their frequency order.
    let mut bands = settings
        .bands
        .iter()
        .filter(|band| band.active)
        .copied()
        .collect::<Vec<_>>();
    bands.sort_by(|left, right| left.frequency_hz.total_cmp(&right.frequency_hz));
    json!({
        "format": "playlist-player-eq",
        "version": 1,
        "enabled": settings.enabled,
        "gains": bands.iter().map(|band| band.gain_db).collect::<Vec<_>>(),
        "freqs": bands.iter().map(|band| band.frequency_hz).collect::<Vec<_>>(),
        "q": bands.iter().map(|band| band.q).collect::<Vec<_>>(),
        "types": bands.iter().map(|band| match band.filter_type {
            EqFilterType::Peaking => "peaking", EqFilterType::LowShelf => "lowshelf",
            EqFilterType::HighShelf => "highshelf", EqFilterType::Notch => "notch",
            EqFilterType::BandPass => "bandpass", EqFilterType::AllPass => "allpass",
            EqFilterType::LowPass => "lowpass", EqFilterType::HighPass => "highpass",
        }).collect::<Vec<_>>(),
        "slopes": bands.iter().map(|band| band.slope).collect::<Vec<_>>(),
        "bypassed": bands.iter().map(|band| band.bypassed).collect::<Vec<_>>(),
        "outputGain": settings.output_gain_db
    })
}

fn eq_settings_from_external_json(value: &serde_json::Value) -> anyhow::Result<EqSettings> {
    use anyhow::{bail, ensure};
    ensure!(
        value["format"] == "playlist-player-eq" && value["version"] == 1,
        "Неподдерживаемый формат EQ JSON"
    );
    let gains = value["gains"]
        .as_array()
        .context("В EQ JSON отсутствуют gains")?;
    let count = gains.len();
    ensure!(
        (1..=MAX_EQ_BANDS).contains(&count),
        "Недопустимое количество полос EQ"
    );
    let freqs = value["freqs"]
        .as_array()
        .context("В EQ JSON отсутствуют freqs")?;
    let qs = value["q"].as_array().context("В EQ JSON отсутствуют q")?;
    let types = value["types"]
        .as_array()
        .context("В EQ JSON отсутствуют types")?;
    let slopes = value["slopes"]
        .as_array()
        .context("В EQ JSON отсутствуют slopes")?;
    let bypassed = value["bypassed"]
        .as_array()
        .context("В EQ JSON отсутствуют bypassed")?;
    ensure!(
        [
            freqs.len(),
            qs.len(),
            types.len(),
            slopes.len(),
            bypassed.len()
        ]
        .iter()
        .all(|len| *len == count),
        "Массивы параметров EQ имеют разную длину"
    );
    let number = |array: &[serde_json::Value], index: usize, name: &str| -> anyhow::Result<f32> {
        let value = array[index]
            .as_f64()
            .context(format!("Некорректное значение {name}"))? as f32;
        ensure!(value.is_finite(), "Некорректное значение {name}");
        Ok(value)
    };
    let mut settings = EqSettings::default();
    for band in &mut settings.bands {
        band.active = false;
    }
    let mut previous_frequency = 0.0_f32;
    for index in 0..count {
        let frequency = number(freqs, index, "frequency")?;
        let gain = number(gains, index, "gain")?;
        let q = number(qs, index, "Q")?;
        let slope_value = slopes[index].as_u64().context("Некорректный slope")?;
        ensure!(
            matches!(slope_value, 12 | 24 | 36 | 48),
            "Недопустимый наклон фильтра EQ"
        );
        let slope = slope_value as u8;
        let bypass = bypassed[index].as_bool().context("Некорректный bypass")?;
        ensure!(
            (20.0..=20_000.0).contains(&frequency) && frequency > previous_frequency,
            "Частоты EQ должны строго возрастать и находиться в диапазоне 20–20000 Гц"
        );
        ensure!(
            (0.1..=18.0).contains(&q),
            "Q EQ должен быть в диапазоне 0.1…18"
        );
        let filter_type = match types[index].as_str().context("Некорректный тип фильтра")?
        {
            "peaking" => EqFilterType::Peaking,
            "lowshelf" => EqFilterType::LowShelf,
            "highshelf" => EqFilterType::HighShelf,
            "notch" => EqFilterType::Notch,
            "bandpass" => EqFilterType::BandPass,
            "allpass" => EqFilterType::AllPass,
            "lowpass" => EqFilterType::LowPass,
            "highpass" => EqFilterType::HighPass,
            _ => bail!("Неизвестный тип фильтра EQ"),
        };
        settings.bands[index] =
            EqBand::with_options(frequency, gain.clamp(-18.0, 18.0), q, filter_type, bypass)
                .with_slope(slope)
                .with_active(true);
        previous_frequency = frequency;
    }
    settings.enabled = value["enabled"].as_bool().unwrap_or(true);
    settings.output_gain_db = number(std::slice::from_ref(&value["outputGain"]), 0, "outputGain")?;
    settings.output_gain_db = settings.output_gain_db.clamp(-18.0, 18.0);
    settings.solo_band = None;
    Ok(settings)
}

fn eq_user_preset_names(presets: &serde_json::Value) -> Vec<String> {
    presets
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|preset| preset.get("name").and_then(serde_json::Value::as_str))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn upsert_eq_user_preset(
    presets: &mut serde_json::Value,
    name: &str,
    settings: EqSettings,
) -> Result<(), &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Укажи название пресета");
    }
    if name.chars().count() > 48 {
        return Err("Название пресета не должно превышать 48 символов");
    }
    if !presets.is_array() {
        *presets = json!([]);
    }
    let entries = presets.as_array_mut().expect("preset list is an array");
    let existing = entries.iter().position(|preset| {
        preset
            .get("name")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|stored| stored.eq_ignore_ascii_case(name))
    });
    if existing.is_none() && entries.len() >= 32 {
        return Err("Достигнут лимит: максимум 32 пользовательских пресета");
    }
    let mut snapshot = eq_settings_to_preferences(settings);
    snapshot["name"] = json!(name);
    if let Some(index) = existing {
        entries[index] = snapshot;
    } else {
        entries.push(snapshot);
    }
    Ok(())
}

fn remove_eq_user_preset(presets: &mut serde_json::Value, name: &str) -> bool {
    let Some(entries) = presets.as_array_mut() else {
        return false;
    };
    let Some(index) = entries.iter().position(|preset| {
        preset
            .get("name")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|stored| stored.eq_ignore_ascii_case(name.trim()))
    }) else {
        return false;
    };
    entries.remove(index);
    true
}

fn sync_eq_controls(window: &AppWindow, settings: EqSettings) {
    window.set_eq_band_gains(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.gain_db)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_band_frequencies(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.frequency_hz)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_band_qs(ModelRc::new(VecModel::from(
        settings.bands.iter().map(|band| band.q).collect::<Vec<_>>(),
    )));
    window.set_eq_band_bypassed(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.bypassed)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_band_active(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.active)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_active_band_count(settings.active_band_count() as i32);
    window.set_eq_band_types(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.filter_type as i32)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_band_slopes(ModelRc::new(VecModel::from(
        settings
            .bands
            .iter()
            .map(|band| band.slope as i32)
            .collect::<Vec<_>>(),
    )));
    window.set_eq_band_positions(ModelRc::new(VecModel::from(
        settings.band_positions().to_vec(),
    )));
    window.set_eq_response_path(settings.response_path(window.get_eq_scale() as f32).into());
    window.set_eq_band_response_path(
        settings
            .band_response_path(
                window.get_eq_selected_band().max(0) as usize,
                window.get_eq_scale() as f32,
            )
            .into(),
    );
    window.set_eq_phase_path(settings.phase_response_path().into());
    let ((peak_db, peak_hz), (valley_db, valley_hz)) = settings.response_extrema();
    window.set_eq_diagnostic_text(
        format!(
            "{} · Запас: {:.1} dB · Пик {:+.1} dB @ {:.0} Hz · Провал {:+.1} dB @ {:.0} Hz",
            settings.interaction_diagnostic(),
            settings.recommended_headroom_db(),
            peak_db,
            peak_hz,
            valley_db,
            valley_hz,
        )
        .into(),
    );
    window.set_eq_enabled(settings.enabled);
    window.set_eq_output_gain(settings.output_gain_db);
}

#[cfg(windows)]
fn write_clipboard_text(value: &str) -> anyhow::Result<()> {
    use std::io::Write;
    let mut child = std::process::Command::new("clip.exe")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .context("clipboard stdin unavailable")?
        .write_all(value.as_bytes())?;
    let status = child.wait()?;
    anyhow::ensure!(status.success(), "Windows clipboard utility failed");
    Ok(())
}

#[cfg(not(windows))]
fn write_clipboard_text(_value: &str) -> anyhow::Result<()> {
    anyhow::bail!("Clipboard copy is available on Windows only")
}

#[cfg(windows)]
fn process_working_set_bytes() -> Option<u64> {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let result = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (result != 0).then_some(counters.WorkingSetSize as u64)
}

#[cfg(not(windows))]
fn process_working_set_bytes() -> Option<u64> {
    None
}

#[cfg(windows)]
fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        Memory::{GlobalLock, GlobalUnlock},
    };

    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            CloseClipboard();
            return None;
        }
        let pointer = GlobalLock(handle).cast::<u16>();
        if pointer.is_null() {
            CloseClipboard();
            return None;
        }
        let mut length = 0usize;
        while length < 16_384 && *pointer.add(length) != 0 {
            length += 1;
        }
        let result = if length == 16_384 {
            None
        } else {
            String::from_utf16(std::slice::from_raw_parts(pointer, length))
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        GlobalUnlock(handle);
        CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
fn read_clipboard_text() -> Option<String> {
    None
}

struct ManagedAssetCopyEvent {
    playlist_id: String,
    track_id: String,
    source_path: String,
    result: Result<Option<PathBuf>, String>,
}

struct ManagedAssetCopyJob {
    playlist_id: String,
    track_id: String,
    source_path: PathBuf,
}

fn spawn_managed_asset_copies(
    sender: &mpsc::Sender<ManagedAssetCopyEvent>,
    root: PathBuf,
    jobs: Vec<ManagedAssetCopyJob>,
) -> anyhow::Result<()> {
    if jobs.is_empty() {
        return Ok(());
    }
    let sender = sender.clone();
    std::thread::Builder::new()
        .name("playlist-managed-asset-copy".into())
        .spawn(move || {
            for job in jobs {
                let result = storage::copy_managed_file(
                    &root,
                    &job.source_path,
                    &job.playlist_id,
                    &job.track_id,
                )
                .map_err(|error| format!("{error:#}"));
                if sender
                    .send(ManagedAssetCopyEvent {
                        playlist_id: job.playlist_id,
                        track_id: job.track_id,
                        source_path: job.source_path.to_string_lossy().into_owned(),
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(())
}

fn spawn_managed_asset_copy(
    sender: &mpsc::Sender<ManagedAssetCopyEvent>,
    root: PathBuf,
    source_path: PathBuf,
    playlist_id: String,
    track_id: String,
) -> anyhow::Result<()> {
    spawn_managed_asset_copies(
        sender,
        root,
        vec![ManagedAssetCopyJob {
            playlist_id,
            track_id,
            source_path,
        }],
    )
}

fn run_app() -> anyhow::Result<()> {
    let log_path = startup_log_path();
    let writer_path = log_path.clone();
    tracing_subscriber::fmt()
        .with_writer(move || {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&writer_path)
                .unwrap_or_else(|_| {
                    std::fs::File::create(
                        std::env::temp_dir().join("PlaylistPlayer-startup-fallback.log"),
                    )
                    .expect("cannot create fallback startup log")
                })
        })
        .with_ansi(false)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "playlist_player_native=info".into()),
        )
        .init();

    let visual_capture_mode = std::env::var_os("PLAYLIST_PLAYER_VISUAL_CAPTURE").is_some();
    let capture_arguments = std::env::args().collect::<Vec<_>>();
    let settings_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--settings");
    let playlist_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--playlist");
    let mini_player_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--mini-player");
    let full_player_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--full-player");
    let eq_capture = capture_arguments.iter().any(|argument| argument == "--eq");
    let add_menu_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--add-menu");
    let playlist_manager_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--playlist-manager");
    let queue_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--queue");
    let edit_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--edit");
    let track_context_menu_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--track-context-menu");
    let empty_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--empty");
    let offline_failed_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--offline-failed");
    let offline_complete_capture = capture_arguments
        .iter()
        .any(|argument| argument == "--offline-complete");
    let visual_theme = capture_arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--visual-theme="))
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (0..=4).contains(value));
    let visual_appearance = capture_arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--visual-appearance="))
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (0..=2).contains(value));
    let data_dir = storage::data_directory()?;
    std::fs::create_dir_all(&data_dir)?;
    let loaded = if visual_capture_mode {
        let artists = ["Zivert", "Басты", "Anna Asti", "Мот"];
        let visual_track_count = if track_context_menu_capture { 10 } else { 12 };
        let track_number_offset = if track_context_menu_capture { 2 } else { 0 };
        let tracks = (0..visual_track_count)
            .map(|index| {
                let track_number = index + track_number_offset + 1;
                let cover_key = format!("PLAYLIST_PLAYER_VISUAL_COVER_{}", index % 4);
                let mut track = json!({
                    "id": format!("visual-track-{track_number}"),
                    "source": "vk",
                    "title": format!("Трек номер {track_number}"),
                    "artist": artists[index % artists.len()],
                    "duration": 200 + index as u64
                });
                if let Some(path) = std::env::var_os(&cover_key) {
                    track["coverPath"] = json!(PathBuf::from(path).to_string_lossy().to_string());
                }
                if offline_complete_capture
                    || track_context_menu_capture
                    || (offline_failed_capture && !matches!(index, 3 | 7))
                {
                    let audio_path = std::env::temp_dir()
                        .join(format!("playlist-player-visual-track-{}.wav", index + 1));
                    let _ = std::fs::write(&audio_path, b"visual offline fixture");
                    track["localPath"] = json!(audio_path.to_string_lossy().to_string());
                }
                track
            })
            .collect::<Vec<_>>();
        if empty_capture {
            Vec::new()
        } else {
            vec![json!({
                "id": "visual-playlist",
                "title": "Тестовый VK",
                "sourceURL": "https://vk.com/music/playlist/visual",
                // Match Electron's provider artwork instead of synthesizing a
                // four-cover mosaic for a playlist that has one canonical cover.
                "customCover": std::env::var("PLAYLIST_PLAYER_VISUAL_COVER_0").unwrap_or_default(),
                "tracks": tracks
            })]
        }
    } else {
        storage::load_or_import_library(&data_dir)?
    };
    let library = Rc::new(RefCell::new(Library::new(loaded)));
    tracing::info!(
        path = %data_dir.display(),
        playlists = library.borrow().all().len(),
        "native library loaded"
    );

    let playback_queue = Rc::new(RefCell::new(PlaybackQueue::default()));
    let selected_track_ids = Rc::new(RefCell::new(Vec::<String>::new()));
    let failed_download_retry_ids =
        Rc::new(RefCell::new(None::<std::collections::HashSet<String>>));
    let eq_band_clipboard = Rc::new(RefCell::new(None::<EqBand>));
    let sleep_timer = Rc::new(RefCell::new(SleepTimer::default()));
    let audio_player = if visual_capture_mode {
        None
    } else {
        match AudioPlayer::new() {
            Ok(player) => Some(Rc::new(RefCell::new(player))),
            Err(error) => {
                tracing::warn!(%error, "audio output unavailable; library remains usable");
                None
            }
        }
    };
    let window = AppWindow::new()?;
    if visual_capture_mode {
        // Match Electron's 1240×820 capture viewport exactly. Resizing PNGs after
        // rendering blurs text and introduces interpolation artifacts.
        window
            .window()
            .set_size(slint::LogicalSize::new(1240.0, 820.0));
    }
    {
        let weak = window.as_weak();
        let player = audio_player.clone();
        window.on_keyboard_shortcut(move |key, control, repeat| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            match key.as_str() {
                "right" if control => window.invoke_next_track(),
                "left" if control => window.invoke_previous_track(),
                "right" | "left" => {
                    let Some(player) = &player else {
                        return;
                    };
                    let (position, duration) = {
                        let player = player.borrow();
                        (player.position(), player.duration())
                    };
                    let Some(duration) = duration.filter(|duration| !duration.is_zero()) else {
                        return;
                    };
                    let target = if key == "right" {
                        position
                            .saturating_add(Duration::from_secs(5))
                            .min(duration)
                    } else {
                        position.saturating_sub(Duration::from_secs(5))
                    };
                    window.invoke_seek_to(
                        (target.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0) as f32,
                    );
                }
                "up" => window.invoke_volume_changed((window.get_volume() + 0.05).clamp(0.0, 1.0)),
                "down" => {
                    window.invoke_volume_changed((window.get_volume() - 0.05).clamp(0.0, 1.0))
                }
                "mute" if !repeat => {
                    let volume = window.get_volume();
                    window.invoke_volume_changed(if volume > 0.0 { 0.0 } else { 1.0 });
                }
                _ => {}
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_check_updates(move || {
            let Some(window) = weak.upgrade() else { return };
            window.set_update_available(false);
            window.set_update_downloaded(false);
            window.set_update_portable(false);
            window.set_update_install_path("".into());
            window.set_update_download_url("".into());
            window.set_update_release_notes("".into());
            window.set_update_status("Проверяем последнюю сборку…".into());
            let weak = weak.clone();
            std::thread::spawn(move || {
                let result = updater::check_for_updates();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(window) = weak.upgrade() else { return };
                    match result {
                        Ok(updater::UpdateStatus::UpToDate) => {
                            window.set_update_available(false);
                            window.set_update_status("Установлена последняя доступная сборка".into());
                        }
                        Ok(updater::UpdateStatus::Available(info)) => {
                            window.set_update_available(true);
                            window.set_update_portable(info.portable);
                            window.set_update_download_url(info.installer_url.into());
                            window.set_update_sha256(info.installer_sha256.into());
                            window.set_update_release_notes(if info.release_notes.is_empty() {
                                format!("Релиз: {}", info.latest_commit)
                            } else {
                                info.release_notes
                            }.into());
                            window.set_update_status("Доступна новая сборка. Нажмите «Скачать», чтобы загрузить и проверить установщик.".into());
                        }
                        Err(error) => {
                            window.set_update_available(false);
                            window.set_update_status(format!("Не удалось проверить обновления: {error:#}").into());
                        }
                    }
                });
            });
        });
    }
    {
        let weak = window.as_weak();
        window.on_open_update_download(move || {
            let Some(window) = weak.upgrade() else { return };
            let url = window.get_update_download_url().to_string();
            let sha256 = window.get_update_sha256().to_string();
            if url.is_empty() || sha256.len() != 64 {
                window.set_update_status("Нет проверенной контрольной суммы установщика. Повторите проверку обновлений.".into());
                return;
            }
            window.set_update_available(false);
            window.set_update_status("Загружаем установщик и проверяем SHA-256…".into());
            let weak = weak.clone();
            std::thread::Builder::new()
                .name("native-updater-download".to_owned())
                .spawn(move || {
                    let progress_window = weak.clone();
                    let result = updater::download_installer_with_progress(&url, &sha256, move |downloaded, total| {
                        let weak = progress_window.clone();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(window) = weak.upgrade() {
                                let status = if let Some(total) = total.filter(|total| *total > 0) {
                                    format!("Загрузка установщика: {:.0}% · {:.1} / {:.1} MiB",
                                        downloaded as f64 * 100.0 / total as f64,
                                        downloaded as f64 / 1_048_576.0,
                                        total as f64 / 1_048_576.0)
                                } else {
                                    format!("Загрузка установщика: {:.1} MiB",
                                        downloaded as f64 / 1_048_576.0)
                                };
                                window.set_update_status(status.into());
                            }
                        });
                    });
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(window) = weak.upgrade() else { return };
                        match result {
                            Ok(path) => {
                                window.set_update_install_path(path.to_string_lossy().into_owned().into());
                                window.set_update_downloaded(true);
                                window.set_update_status("Установщик загружен и SHA-256 проверен. Нажмите «Установить», чтобы продолжить.".into());
                            }
                            Err(error) => {
                                window.set_update_status(format!("Загрузка или проверка установщика не удалась: {error:#}").into());
                            }
                        }
                    });
                })
                .map_err(|error| {
                    window.set_update_status(format!("Не удалось запустить загрузку: {error}").into());
                }).ok();
        });
    }
    {
        let weak = window.as_weak();
        window.on_install_update(move || {
            let Some(window) = weak.upgrade() else { return };
            let path = std::path::PathBuf::from(window.get_update_install_path().as_str());
            if !path.is_file() {
                window.set_update_downloaded(false);
                window.set_update_install_path("".into());
                window.set_update_status("Проверенный установщик не найден. Повторите загрузку.".into());
                return;
            }
            #[cfg(windows)]
            if window.get_update_portable() {
                match updater::launch_portable_update(&path) {
                    Ok(()) => std::process::exit(0),
                    Err(error) => window.set_update_status(format!("Не удалось подготовить замену portable-файла: {error:#}").into()),
                }
            } else {
                match std::process::Command::new(&path).spawn() {
                    Ok(mut child) => {
                        window.set_update_downloaded(false);
                        window.set_update_status("Установщик запущен. Подтвердите установку в Windows.".into());
                        let cleanup_path = path.clone();
                        if let Err(error) = std::thread::Builder::new()
                            .name("native-updater-cleanup".to_owned())
                            .spawn(move || {
                                if let Err(error) = child.wait() {
                                    tracing::debug!(%error, "could not wait for native installer before cleanup");
                                }
                                match std::fs::remove_file(&cleanup_path) {
                                    Ok(()) => tracing::debug!(path = %cleanup_path.display(), "removed completed temporary installer"),
                                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                                    Err(error) => tracing::warn!(%error, path = %cleanup_path.display(), "could not remove completed temporary installer"),
                                }
                            })
                        {
                            tracing::warn!(%error, "could not start temporary installer cleanup worker");
                        }
                    }
                    Err(error) => window.set_update_status(format!("Не удалось запустить установщик: {error}").into()),
                }
            }
            #[cfg(not(windows))]
            window.set_update_status(format!("Проверенный файл обновления: {}", path.display()).into());
        });
    }
    {
        let diagnostic_timer = Rc::new(slint::Timer::default());
        let diagnostic_timer_weak = Rc::downgrade(&diagnostic_timer);
        let capture = Rc::new(RefCell::new(
            None::<(std::time::Instant, std::time::Instant, Vec<f64>)>,
        ));
        let capture_for_start = Rc::clone(&capture);
        let weak = window.as_weak();
        let diagnostics_dir = std::env::var_os("PLAYLIST_PLAYER_DIAGNOSTICS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("diagnostics"));
        window.on_start_performance_diagnostic(move || {
            if capture_for_start.borrow().is_some() {
                if let Some(window) = weak.upgrade() {
                    window.set_performance_diagnostic_status("Диагностика уже выполняется…".into());
                }
                return;
            }
            let now = std::time::Instant::now();
            *capture_for_start.borrow_mut() = Some((now, now, Vec::with_capacity(1400)));
            if let Some(window) = weak.upgrade() {
                window.set_performance_diagnostic_status("Идёт 20-секундный замер интерфейса…".into());
            }
            let capture_tick = Rc::clone(&capture_for_start);
            let weak_tick = weak.clone();
            let timer_weak_for_tick = diagnostic_timer_weak.clone();
            let diagnostics_dir = diagnostics_dir.clone();
            diagnostic_timer.start(slint::TimerMode::Repeated, Duration::from_millis(8), move || {
                let completed = {
                    let mut state = capture_tick.borrow_mut();
                    if let Some((started, last, intervals)) = state.as_mut() {
                        let now = std::time::Instant::now();
                        intervals.push(now.duration_since(*last).as_secs_f64() * 1000.0);
                        *last = now;
                        if now.duration_since(*started) >= Duration::from_secs(20) {
                            state.take()
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };
                let Some((started, _, mut intervals)) = completed else { return };
                if let Some(timer) = timer_weak_for_tick.upgrade() {
                    timer.stop();
                }
                let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                intervals.sort_by(f64::total_cmp);
                let percentile = |p: f64| -> f64 {
                    if intervals.is_empty() { return 0.0; }
                    let index = ((intervals.len() - 1) as f64 * p).round() as usize;
                    intervals[index]
                };
                let max_frame_ms = intervals.last().copied().unwrap_or_default();
                let p50 = percentile(0.50);
                let p95 = percentile(0.95);
                let long_frames = intervals.iter().filter(|value| **value >= 50.0).count();
                let settings = EqSettings::default();
                let eq_started = std::time::Instant::now();
                for _ in 0..4 {
                    std::hint::black_box(settings.response_path(24.0));
                    std::hint::black_box(settings.phase_response_path());
                }
                let eq_benchmark_ms = eq_started.elapsed().as_secs_f64() * 1000.0;
                // Warm the FFT path, then use longer batches to amortize timer
                // resolution and short Windows-runner scheduling interruptions.
                // Five independent batches make the median less sensitive to one
                // noisy timeslice than a handful of short 32-transform samples.
                std::hint::black_box(
                    playlist_player_native::spectrum::benchmark_fft(16, 32_768),
                );
                const FFT_BENCHMARK_ITERATIONS: usize = 32;
                // Longer independent batches reduce Windows scheduler noise while
                // preserving a stable, comparable per-32-transform metric.
                const FFT_BENCHMARK_BATCH_ITERATIONS: usize = 512;
                const FFT_BENCHMARK_SAMPLES: usize = 7;
                let mut fft_samples_ms = [0.0_f64; FFT_BENCHMARK_SAMPLES];
                for sample in &mut fft_samples_ms {
                    *sample = playlist_player_native::spectrum::benchmark_fft(
                        FFT_BENCHMARK_BATCH_ITERATIONS,
                        32_768,
                    )
                    .as_secs_f64()
                        * 1000.0
                        * FFT_BENCHMARK_ITERATIONS as f64
                        / FFT_BENCHMARK_BATCH_ITERATIONS as f64;
                }
                fft_samples_ms.sort_by(f64::total_cmp);
                let fft_benchmark_ms = fft_samples_ms[FFT_BENCHMARK_SAMPLES / 2];
                let working_set_bytes = process_working_set_bytes();
                let average_fps = intervals.len() as f64 / (elapsed_ms / 1000.0);
                let report = json!({
                    "format": "playlist-player-native-performance",
                    "version": 1,
                    "targetFps": 120,
                    "targetFrameIntervalMs": 1000.0 / 120.0,
                    "elapsedMs": elapsed_ms,
                    "frameSamples": intervals.len(),
                    "averageFps": average_fps,
                    "frameIntervalP50Ms": p50,
                    "frameIntervalP95Ms": p95,
                    "frameIntervalMaxMs": max_frame_ms,
                    "longFramesOver50Ms": long_frames,
                    "eqResponseAndPhaseFourIterationsMs": eq_benchmark_ms,
                    "fft32768ThirtyTwoIterationsMs": fft_benchmark_ms,
                    "fftBenchmarkIterations": FFT_BENCHMARK_ITERATIONS,
                    "fftBenchmarkBatchIterations": FFT_BENCHMARK_BATCH_ITERATIONS,
                    "fftBenchmarkSamples": FFT_BENCHMARK_SAMPLES,
                    "processWorkingSetBytes": working_set_bytes,
                    "measurement": "Slint event-loop timer intervals; not a GPU presentation timestamp"
                });
                let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                let result = (|| -> anyhow::Result<PathBuf> {
                    std::fs::create_dir_all(&diagnostics_dir)?;
                    let path = diagnostics_dir.join(format!("performance-{timestamp}.json"));
                    std::fs::write(&path, serde_json::to_vec_pretty(&report)?)?;
                    Ok(path)
                })();
                if let Some(window) = weak_tick.upgrade() {
                    match result {
                        Ok(path) => window.set_performance_diagnostic_status(
                            format!("Готово · {:.1} FPS · P95 {:.1} ms · max {:.1} ms · отчёт: {}", average_fps, p95, max_frame_ms, path.display()).into()
                        ),
                        Err(error) => window.set_performance_diagnostic_status(
                            format!("Замер завершён, но отчёт не сохранён: {error:#}").into()
                        ),
                    }
                }
            });
        });
        if std::env::var_os("PLAYLIST_PLAYER_AUTODIAG").is_some() {
            window.invoke_start_performance_diagnostic();
        }
    }
    if credential_store::load_spotify_tokens()?.is_some() {
        window.set_spotify_account_status("Аккаунт Spotify подключён".into());
    }
    if credential_store::load_yandex_tokens()?.is_some() {
        window.set_yandex_account_status("Аккаунт Яндекса подключён".into());
    }
    if let Some(preferences) = storage::load_state(&data_dir, "prefs.json")? {
        window
            .set_theme_choice(preferences["themeChoice"].as_i64().unwrap_or(0).clamp(0, 4) as i32);
        window.set_appearance_choice(
            preferences["appearanceChoice"]
                .as_i64()
                .unwrap_or(0)
                .clamp(0, 2) as i32,
        );
        window.set_cover_animation(preferences["coverAnimation"].as_bool().unwrap_or(true));
        window.set_spectrum_list(preferences["spectrumList"].as_bool().unwrap_or(false));
        window.set_spectrum_mini(preferences["spectrumMini"].as_bool().unwrap_or(false));
        window.set_spectrum_full(preferences["spectrumFull"].as_bool().unwrap_or(true));
        window.set_spectrum_compare(preferences["spectrumCompare"].as_bool().unwrap_or(false));
        window.set_spectrum_pre_eq(preferences["spectrumPreEq"].as_bool().unwrap_or(false));
        window.set_spectrum_full_range_db(
            preferences["spectrumFullRangeDb"]
                .as_i64()
                .unwrap_or(96)
                .clamp(60, 120) as i32,
        );
        window.set_spectrum_list_range_db(
            preferences["spectrumListRangeDb"]
                .as_i64()
                .unwrap_or(96)
                .clamp(60, 120) as i32,
        );
        window.set_spectrum_mini_range_db(
            preferences["spectrumMiniRangeDb"]
                .as_i64()
                .unwrap_or(96)
                .clamp(60, 120) as i32,
        );
        window.set_spectrum_resolution(
            preferences["spectrumResolution"]
                .as_i64()
                .unwrap_or(8_192)
                .clamp(2_048, 32_768) as i32,
        );
        window.set_spectrum_smoothing(
            preferences["spectrumSmoothing"]
                .as_f64()
                .unwrap_or(0.72)
                .clamp(0.1, 0.95) as f32,
        );
        window.set_spectrum_peak_fall(
            preferences["spectrumPeakFall"]
                .as_f64()
                .unwrap_or(0.0035)
                .clamp(0.001, 0.02) as f32,
        );
        window.set_spectrum_sensitivity(
            preferences["spectrumSensitivity"]
                .as_f64()
                .unwrap_or(0.0)
                .clamp(-24.0, 24.0) as f32,
        );
        window.set_recent_section(preferences["recentSection"].as_bool().unwrap_or(false));
        window.set_play_time_section(preferences["playTimeSection"].as_bool().unwrap_or(false));
        let user_presets = preferences
            .get("eqUserPresets")
            .filter(|value| value.is_array())
            .cloned()
            .unwrap_or_else(|| json!([]));
        window.set_eq_user_presets_json(user_presets.to_string().into());
        window.set_eq_user_preset_names(ModelRc::new(VecModel::from(
            eq_user_preset_names(&user_presets)
                .into_iter()
                .map(Into::into)
                .collect::<Vec<slint::SharedString>>(),
        )));
        if let Some(player) = &audio_player {
            player
                .borrow()
                .eq_controller()
                .spectrum_capture()
                .configure(
                    window.get_spectrum_resolution() as u32,
                    window.get_spectrum_smoothing(),
                    window.get_spectrum_peak_fall(),
                    window.get_spectrum_sensitivity(),
                );
        }
        let eq_settings = eq_settings_from_preferences(&preferences);
        sync_eq_controls(&window, eq_settings);
        if let Some(player) = &audio_player {
            player.borrow().eq_controller().update(eq_settings);
        }
        if let Some(volume) = preferences["volume"].as_f64() {
            window.set_volume((volume as f32).clamp(0.0, 1.0));
        }
        let speed = (preferences["playbackSpeed"].as_f64().unwrap_or(1.0) as f32).clamp(0.5, 2.0);
        if let Some(player) = &audio_player {
            player.borrow_mut().set_volume(window.get_volume());
            player.borrow_mut().set_speed(speed);
        }
        window.set_playback_speed_label(format!("{speed:.2}×").into());
    }
    if let Some(player) = &audio_player {
        player.borrow_mut().set_volume(window.get_volume());
    }
    {
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_gain_changed(move |index, gain_db| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                *band = EqBand::with_options(
                    band.frequency_hz,
                    gain_db,
                    band.q,
                    band.filter_type,
                    band.bypassed,
                )
                .with_slope(band.slope);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_frequency_changed(move |index, frequency| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                *band = EqBand::with_options(
                    frequency,
                    band.gain_db,
                    band.q,
                    band.filter_type,
                    band.bypassed,
                )
                .with_slope(band.slope);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_select_band(move |index| {
            let Some(player) = &eq_player else { return };
            let settings = player.borrow().eq_controller().settings();
            if let Some(window) = weak.upgrade() {
                window.set_eq_band_response_path(
                    settings
                        .band_response_path(index.max(0) as usize, window.get_eq_scale() as f32)
                        .into(),
                );
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_drag_changed(move |index, frequency, gain_db| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                *band = EqBand::with_options(
                    frequency,
                    gain_db,
                    band.q,
                    band.filter_type,
                    band.bypassed,
                )
                .with_slope(band.slope);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                }
            }
        });
        let weak = window.as_weak();
        window.on_eq_drag_finished(move || {
            if let Some(window) = weak.upgrade() {
                window.invoke_preferences_changed();
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_q_changed(move |index, q| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                *band = EqBand::with_options(
                    band.frequency_hz,
                    band.gain_db,
                    q,
                    band.filter_type,
                    band.bypassed,
                )
                .with_slope(band.slope);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_toggle_bypass(move |index| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                band.bypassed = !band.bypassed;
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_add_band(move || {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(index) = settings.add_band() {
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    window.set_eq_selected_band(index as i32);
                    sync_eq_controls(&window, controller.settings());
                    window.set_library_status(format!("Добавлена полоса B{}", index + 1).into());
                    window.invoke_preferences_changed();
                }
            } else if let Some(window) = weak.upgrade() {
                window.set_library_status("Достигнут лимит: максимум 16 активных полос".into());
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_add_low_cut(move || {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(index) = settings.add_band() {
                settings.bands[index] = EqBand::with_options(
                    30.0,
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                    EqFilterType::HighPass,
                    false,
                )
                .with_slope(24);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    window.set_eq_selected_band(index as i32);
                    sync_eq_controls(&window, controller.settings());
                    window.set_library_status(
                        format!("Добавлен Low-cut B{} · 24 dB/oct", index + 1).into(),
                    );
                    window.invoke_preferences_changed();
                }
            } else if let Some(window) = weak.upgrade() {
                window.set_library_status("Достигнут лимит: максимум 16 активных полос".into());
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_add_high_cut(move || {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(index) = settings.add_band() {
                settings.bands[index] = EqBand::with_options(
                    18_000.0,
                    0.0,
                    std::f32::consts::FRAC_1_SQRT_2,
                    EqFilterType::LowPass,
                    false,
                )
                .with_slope(24);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    window.set_eq_selected_band(index as i32);
                    sync_eq_controls(&window, controller.settings());
                    window.set_library_status(
                        format!("Добавлен High-cut B{} · 24 dB/oct", index + 1).into(),
                    );
                    window.invoke_preferences_changed();
                }
            } else if let Some(window) = weak.upgrade() {
                window.set_library_status("Достигнут лимит: максимум 16 активных полос".into());
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        let clipboard = Rc::clone(&eq_band_clipboard);
        window.on_eq_copy_band(move || {
            let Some(player) = &eq_player else { return };
            let settings = player.borrow().eq_controller().settings();
            let index = weak
                .upgrade()
                .map(|window| window.get_eq_selected_band() as usize)
                .unwrap_or(0);
            if let Some(band) = settings
                .bands
                .get(index)
                .filter(|band| band.active)
                .copied()
            {
                *clipboard.borrow_mut() = Some(band);
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(format!("Полоса B{} скопирована", index + 1).into());
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        let clipboard = Rc::clone(&eq_band_clipboard);
        window.on_eq_paste_band(move || {
            let Some(player) = &eq_player else { return };
            let Some(mut copied) = *clipboard.borrow() else {
                if let Some(window) = weak.upgrade() {
                    window.set_library_status("Сначала скопируйте полосу EQ".into());
                }
                return;
            };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            let index = weak
                .upgrade()
                .map(|window| window.get_eq_selected_band() as usize)
                .unwrap_or(0);
            if let Some(target) = settings.bands.get_mut(index) {
                copied.active = true;
                *target = copied;
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window
                        .set_library_status(format!("Параметры вставлены в B{}", index + 1).into());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_reset_selected_band(move || {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            let index = weak
                .upgrade()
                .map(|window| window.get_eq_selected_band() as usize)
                .unwrap_or(0);
            if let Some(target) = settings.bands.get_mut(index) {
                let frequency = target.frequency_hz;
                *target = EqBand::new(frequency, 0.0, 1.0);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.set_library_status(format!("Полоса B{} сброшена", index + 1).into());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_adjust_selected_band(move |frequency_steps, gain_steps| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            let index = weak
                .upgrade()
                .map(|window| window.get_eq_selected_band() as usize)
                .unwrap_or(0);
            if let Some(band) = settings.bands.get_mut(index).filter(|band| band.active) {
                if frequency_steps != 0 {
                    band.frequency_hz = (band.frequency_hz
                        * 2.0_f32.powf(frequency_steps as f32 / 12.0))
                    .clamp(20.0, 20_000.0);
                }
                if gain_steps.abs() > 0.001 {
                    band.gain_db = (band.gain_db + gain_steps).clamp(-18.0, 18.0);
                }
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_remove_band(move |index| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if settings.remove_band(index as usize) {
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    let selected = if settings.bands[index as usize].active {
                        index as usize
                    } else {
                        settings
                            .bands
                            .iter()
                            .position(|band| band.active)
                            .unwrap_or(0)
                    };
                    window.set_eq_selected_band(selected as i32);
                    sync_eq_controls(&window, controller.settings());
                    window.set_library_status(format!("Полоса B{} удалена", index + 1).into());
                    window.invoke_preferences_changed();
                }
            } else if let Some(window) = weak.upgrade() {
                window.set_library_status("Нельзя удалить последнюю активную полосу".into());
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_toggle_solo(move |index| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            settings.solo_band = if settings.solo_band == Some(index as usize) {
                None
            } else if (index as usize) < MAX_EQ_BANDS {
                Some(index as usize)
            } else {
                None
            };
            controller.update(settings);
            if let Some(window) = weak.upgrade() {
                sync_eq_controls(&window, controller.settings());
                window.invoke_preferences_changed();
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_cycle_type(move |index| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                band.filter_type = EqFilterType::from_index((band.filter_type as usize + 1) % 8);
                controller.update(settings);
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_cycle_slope(move |index| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            if let Some(band) = settings.bands.get_mut(index as usize) {
                if matches!(
                    band.filter_type,
                    EqFilterType::LowPass | EqFilterType::HighPass
                ) {
                    band.slope = match band.slope {
                        12 => 24,
                        24 => 36,
                        36 => 48,
                        _ => 12,
                    };
                    controller.update(settings);
                    if let Some(window) = weak.upgrade() {
                        sync_eq_controls(&window, controller.settings());
                        window.invoke_preferences_changed();
                    }
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_apply_preset(move |preset| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            controller.apply_preset(preset as usize);
            if let Some(window) = weak.upgrade() {
                sync_eq_controls(&window, controller.settings());
                window.invoke_preferences_changed();
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        {
            let weak = window.as_weak();
            let eq_player = audio_player.clone();
            window.on_eq_save_user_preset(move |name| {
                let Some(window) = weak.upgrade() else { return };
                let Some(player) = &eq_player else {
                    window.set_library_status("Аудиодвижок эквалайзера недоступен".into());
                    return;
                };
                let mut presets = serde_json::from_str::<serde_json::Value>(
                    window.get_eq_user_presets_json().as_str(),
                )
                .unwrap_or_else(|_| json!([]));
                let settings = player.borrow().eq_controller().settings();
                match upsert_eq_user_preset(&mut presets, name.as_str(), settings) {
                    Ok(()) => {
                        window.set_eq_user_presets_json(presets.to_string().into());
                        window.set_eq_user_preset_names(ModelRc::new(VecModel::from(
                            eq_user_preset_names(&presets)
                                .into_iter()
                                .map(Into::into)
                                .collect::<Vec<slint::SharedString>>(),
                        )));
                        window.invoke_preferences_changed();
                        window.set_library_status(
                            format!("Пресет «{}» сохранён", name.trim()).into(),
                        );
                    }
                    Err(error) => window.set_library_status(error.into()),
                }
            });
        }
        {
            let weak = window.as_weak();
            let eq_player = audio_player.clone();
            window.on_eq_apply_user_preset(move |name| {
                let Some(window) = weak.upgrade() else { return };
                let presets = serde_json::from_str::<serde_json::Value>(
                    window.get_eq_user_presets_json().as_str(),
                )
                .unwrap_or_else(|_| json!([]));
                let Some(preset) = presets.as_array().and_then(|entries| {
                    entries.iter().find(|preset| {
                        preset
                            .get("name")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|stored| stored.eq_ignore_ascii_case(name.as_str()))
                    })
                }) else {
                    window.set_library_status("Пользовательский пресет не найден".into());
                    return;
                };
                let Some(player) = &eq_player else { return };
                let settings = eq_settings_from_preferences(preset);
                let controller = player.borrow().eq_controller();
                controller.update(settings);
                sync_eq_controls(&window, controller.settings());
                window.invoke_preferences_changed();
                window.set_library_status(format!("Применён пресет «{}»", name).into());
            });
        }
        {
            let weak = window.as_weak();
            window.on_eq_delete_user_preset(move |name| {
                let Some(window) = weak.upgrade() else { return };
                let mut presets = serde_json::from_str::<serde_json::Value>(
                    window.get_eq_user_presets_json().as_str(),
                )
                .unwrap_or_else(|_| json!([]));
                if remove_eq_user_preset(&mut presets, name.as_str()) {
                    window.set_eq_user_presets_json(presets.to_string().into());
                    window.set_eq_user_preset_names(ModelRc::new(VecModel::from(
                        eq_user_preset_names(&presets)
                            .into_iter()
                            .map(Into::into)
                            .collect::<Vec<slint::SharedString>>(),
                    )));
                    window.invoke_preferences_changed();
                    window.set_library_status(format!("Пресет «{}» удалён", name).into());
                }
            });
        }
        {
            let weak = window.as_weak();
            let eq_player = audio_player.clone();
            window.on_eq_export_json(move || {
                let Some(window) = weak.upgrade() else { return };
                let Some(player) = &eq_player else { return };
                let Some(path) = rfd::FileDialog::new()
                    .set_title("Экспорт настроек EQ")
                    .set_file_name("playlist-player-eq.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                else {
                    return;
                };
                let value =
                    eq_settings_to_external_json(player.borrow().eq_controller().settings());
                match std::fs::write(&path, serde_json::to_vec_pretty(&value).unwrap_or_default()) {
                    Ok(()) => window.set_library_status(
                        format!("Настройки EQ экспортированы: {}", path.display()).into(),
                    ),
                    Err(error) => window.set_library_status(
                        format!("Не удалось экспортировать EQ: {error}").into(),
                    ),
                }
            });
        }
        {
            let weak = window.as_weak();
            let eq_player = audio_player.clone();
            window.on_eq_import_json(move || {
                let Some(window) = weak.upgrade() else { return };
                let Some(path) = rfd::FileDialog::new()
                    .set_title("Импорт настроек EQ")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                else {
                    return;
                };
                let result = (|| -> anyhow::Result<EqSettings> {
                    let bytes = std::fs::read(&path)?;
                    anyhow::ensure!(bytes.len() <= 256 * 1024, "Файл EQ JSON слишком большой");
                    let value: serde_json::Value = serde_json::from_slice(&bytes)?;
                    eq_settings_from_external_json(&value)
                })();
                match result {
                    Ok(settings) => {
                        if let Some(player) = &eq_player {
                            let controller = player.borrow().eq_controller();
                            controller.update(settings);
                            sync_eq_controls(&window, controller.settings());
                            window.set_eq_enabled(settings.enabled);
                            window.set_library_status("Настройки EQ импортированы".into());
                            window.invoke_preferences_changed();
                        }
                    }
                    Err(error) => window.set_library_status(
                        format!("Не удалось импортировать EQ: {error:#}").into(),
                    ),
                }
            });
        }
        window.on_eq_reset(move || {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            controller.reset();
            if let Some(window) = weak.upgrade() {
                sync_eq_controls(&window, controller.settings());
                window.invoke_preferences_changed();
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_capture_ab(move |slot| {
            if let Some(player) = &eq_player {
                player.borrow().eq_controller().capture_ab(slot as usize);
            }
            if let Some(window) = weak.upgrade() {
                window.invoke_preferences_changed();
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_select_ab(move |slot| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            if controller.select_ab(slot as usize) {
                if let Some(window) = weak.upgrade() {
                    sync_eq_controls(&window, controller.settings());
                    window.invoke_preferences_changed();
                }
            }
        });
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_output_gain_changed(move |gain_db| {
            let Some(player) = &eq_player else { return };
            let controller = player.borrow().eq_controller();
            let mut settings = controller.settings();
            settings.output_gain_db = gain_db.clamp(-18.0, 18.0);
            controller.update(settings);
            if let Some(window) = weak.upgrade() {
                sync_eq_controls(&window, controller.settings());
                window.invoke_preferences_changed();
            }
        });
    }
    {
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        window.on_eq_scale_changed(move |scale| {
            if let Some(window) = weak.upgrade() {
                let settings = eq_player
                    .as_ref()
                    .map(|player| player.borrow().eq_controller().settings())
                    .unwrap_or_default();
                let scale = scale.clamp(6, 24);
                window.set_eq_scale(scale);
                window.set_eq_response_path(settings.response_path(scale as f32).into());
                window.set_eq_band_response_path(
                    settings
                        .band_response_path(
                            window.get_eq_selected_band().max(0) as usize,
                            scale as f32,
                        )
                        .into(),
                );
            }
        });
    }
    let (preferences_tx, preferences_rx) = mpsc::channel::<serde_json::Value>();
    let preferences_dir_for_worker = data_dir.clone();
    std::thread::Builder::new()
        .name("playlist-preferences-writer".into())
        .spawn(move || {
            while let Ok(mut latest) = preferences_rx.recv() {
                loop {
                    match preferences_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(next) => latest = next,
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            if let Err(error) = storage::save_state(&preferences_dir_for_worker, "prefs.json", &latest) {
                                tracing::error!(%error, "could not save preferences during shutdown");
                            }
                            return;
                        }
                    }
                }
                if let Err(error) = storage::save_state(&preferences_dir_for_worker, "prefs.json", &latest) {
                    tracing::error!(%error, "could not save preferences");
                }
            }
        })
        .context("could not start preferences writer")?;
    {
        let weak = window.as_weak();
        let eq_player = audio_player.clone();
        let preferences_tx = preferences_tx.clone();
        window.on_preferences_changed(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if let Some(player) = &eq_player {
                player.borrow().set_eq_enabled(window.get_eq_enabled());
                player.borrow().eq_controller().spectrum_capture().configure(
                    window.get_spectrum_resolution() as u32,
                    window.get_spectrum_smoothing(),
                    window.get_spectrum_peak_fall(),
                    window.get_spectrum_sensitivity(),
                );
            }
            let preferences = json!({
                "themeChoice": window.get_theme_choice(),
                "appearanceChoice": window.get_appearance_choice(),
                "coverAnimation": window.get_cover_animation(),
                "spectrumList": window.get_spectrum_list(),
                "spectrumMini": window.get_spectrum_mini(),
                "spectrumFull": window.get_spectrum_full(),
                "spectrumCompare": window.get_spectrum_compare(),
                "spectrumPreEq": window.get_spectrum_pre_eq(),
                "spectrumFullRangeDb": window.get_spectrum_full_range_db(),
                "spectrumListRangeDb": window.get_spectrum_list_range_db(),
                "spectrumMiniRangeDb": window.get_spectrum_mini_range_db(),
                "spectrumResolution": window.get_spectrum_resolution(),
                "spectrumSmoothing": window.get_spectrum_smoothing(),
                "spectrumPeakFall": window.get_spectrum_peak_fall(),
                "spectrumSensitivity": window.get_spectrum_sensitivity(),
                "recentSection": window.get_recent_section(),
                "eqUserPresets": serde_json::from_str::<serde_json::Value>(
                    window.get_eq_user_presets_json().as_str()
                ).ok().filter(serde_json::Value::is_array).unwrap_or_else(|| json!([])),
                "playTimeSection": window.get_play_time_section(),
                "eqEnabled": window.get_eq_enabled(),
                "eqOutputGain": eq_player.as_ref().map(|player| player.borrow().eq_controller().settings().output_gain_db).unwrap_or(0.0),
                "eqBands": eq_player
                    .as_ref()
                    .map(|player| {
                        player.borrow().eq_controller().settings().bands.iter().map(|band| json!({
                            "frequencyHz": band.frequency_hz,
                            "gainDb": band.gain_db,
                            "q": band.q,
                            "type": band.filter_type as u8,
                            "slope": band.slope,
                            "bypassed": band.bypassed
                        })).collect::<Vec<_>>()
                    })
                    .unwrap_or_default(),
                "volume": window.get_volume(),
                "playbackSpeed": window.get_playback_speed_label().to_string().trim_end_matches('×').parse::<f32>().unwrap_or(1.0)
            });
            if let Err(error) = preferences_tx.send(preferences) {
                tracing::warn!(%error, "preferences writer is unavailable");
            }
        });
    }
    let spectrum_analyzer = audio_player.as_ref().map(|player| {
        player
            .borrow()
            .eq_controller()
            .spectrum_capture()
            .start_analyzer()
    });
    let level_meter_analyzer = audio_player.as_ref().map(|player| {
        player
            .borrow()
            .eq_controller()
            .level_meter_capture()
            .start_analyzer()
    });
    let pending_import = Rc::new(RefCell::new(None::<PendingImport>));
    let provider_import_source = Rc::new(RefCell::new(None::<String>));
    let import_busy = Rc::new(RefCell::new(false));
    let spotify_playlists_state = Rc::new(RefCell::new(
        Vec::<providers::spotify::SpotifyPlaylist>::new(),
    ));
    let spotify_selected_ids = Rc::new(RefCell::new(std::collections::HashSet::<String>::new()));
    let yandex_selected_ids = Rc::new(RefCell::new(std::collections::HashSet::<String>::new()));
    let yandex_playlists_state = Rc::new(RefCell::new(Vec::<YandexPlaylistInfo>::new()));
    let (import_tx, import_rx) = mpsc::channel::<(
        String,
        String,
        Vec<serde_json::Value>,
        Vec<String>,
        Option<String>,
        Vec<(String, Vec<serde_json::Value>)>,
    )>();
    let (folder_tx, folder_rx) = mpsc::channel::<(
        Vec<playlist_player_native::media::FolderGroup>,
        Vec<PathBuf>,
        String,
        Vec<String>,
    )>();
    let (dropped_files_tx, dropped_files_rx) = mpsc::channel::<Vec<PathBuf>>();
    let (provider_tx, provider_rx) =
        mpsc::channel::<Result<(String, Vec<serde_json::Value>, Option<String>), String>>();
    let (yandex_auth_tx, yandex_auth_rx) = mpsc::channel::<YandexAuthEvent>();
    let (spotify_auth_tx, spotify_auth_rx) = mpsc::channel::<SpotifyAuthEvent>();
    let (spotify_playlist_tx, spotify_playlist_rx) = mpsc::channel::<SpotifyPlaylistEvent>();
    let (yandex_playlist_tx, yandex_playlist_rx) = mpsc::channel::<YandexPlaylistEvent>();
    let (provider_media_tx, provider_media_rx) = mpsc::channel::<ProviderMediaEvent>();
    let (asset_copy_tx, asset_copy_rx) = mpsc::channel::<ManagedAssetCopyEvent>();
    let (playlist_sync_tx, playlist_sync_rx) = mpsc::channel::<PlaylistSyncEvent>();
    let syncing_playlists = Rc::new(RefCell::new(std::collections::HashSet::<String>::new()));
    let playlist_download_cancellation = Rc::new(RefCell::new(
        None::<playlist_player_native::download::DownloadCancellation>,
    ));
    let single_download_cancellation = Rc::new(RefCell::new(
        None::<playlist_player_native::download::DownloadCancellation>,
    ));
    let manual_download_cancellation = Rc::new(RefCell::new(
        None::<playlist_player_native::download::DownloadCancellation>,
    ));
    let yandex_auth_busy = Rc::new(RefCell::new(false));
    let yandex_auth_cancel = Arc::new(AtomicBool::new(false));
    let spotify_auth_busy = Rc::new(RefCell::new(false));
    let spotify_auth_busy_for_timer = Rc::clone(&spotify_auth_busy);
    let yandex_auth_busy_for_timer = Rc::clone(&yandex_auth_busy);

    // Metadata probing and cover extraction run off the UI thread. A lightweight
    // Slint timer only polls the result channel; all model and widget mutations
    // remain on the event-loop thread.
    let import_library = Rc::clone(&library);
    let import_data_dir = data_dir.clone();
    let import_window = window.as_weak();
    let provider_playback_queue = Rc::clone(&playback_queue);
    let asset_copy_library = Rc::clone(&library);
    let asset_copy_data_dir = data_dir.clone();
    let provider_audio_player = audio_player.clone();
    let manual_download_cancellation_for_timer = Rc::clone(&manual_download_cancellation);
    let syncing_playlists_for_timer = Rc::clone(&syncing_playlists);
    let import_busy_for_timer = Rc::clone(&import_busy);
    let pending_for_timer = Rc::clone(&pending_import);
    let provider_import_source_for_timer = Rc::clone(&provider_import_source);
    let folder_window = window.as_weak();
    let playlist_download_cancellation_for_timer = Rc::clone(&playlist_download_cancellation);
    let spotify_playlists_state_for_timer = Rc::clone(&spotify_playlists_state);
    let spotify_selected_ids_for_timer = Rc::clone(&spotify_selected_ids);
    let yandex_selected_ids_for_timer = Rc::clone(&yandex_selected_ids);
    let yandex_playlists_state_for_timer = Rc::clone(&yandex_playlists_state);
    let drop_sender = dropped_files_tx.clone();
    let folder_sender_for_drop = folder_tx.clone();
    let mut drop_listener_installed = false;
    let notification_timer = Rc::new(slint::Timer::default());
    let notification_timer_for_import = Rc::clone(&notification_timer);
    let import_result_timer = slint::Timer::default();
    import_result_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            #[cfg(windows)]
            if !drop_listener_installed {
                if let Some(window) = import_window.upgrade() {
                    if let Some(hwnd) = native_window_handle(&window) {
                        match file_drop::install(hwnd, drop_sender.clone()) {
                            Ok(()) => {
                                drop_listener_installed = true;
                                tracing::info!("Windows Explorer file-drop integration enabled");
                            }
                            Err(error) => {
                                drop_listener_installed = true;
                                tracing::warn!(%error, "could not enable Windows Explorer file drops");
                            }
                        }
                    }
                }
            }

            let mut completed_asset_copies = Vec::new();
            let mut asset_copy_errors = Vec::new();
            let mut failed_asset_sources = Vec::new();
            while let Ok(mut event) = asset_copy_rx.try_recv() {
                // Move the result out before moving the event into the completion
                // queue; borrowing event.result here would keep event borrowed.
                match std::mem::replace(&mut event.result, Ok(None)) {
                    Ok(Some(destination_path)) => {
                        completed_asset_copies.push((event, destination_path));
                    }
                    Ok(None) => {}
                    Err(error) => {
                        asset_copy_errors.push(error);
                        failed_asset_sources.push(event.source_path.clone());
                    }
                }
            }
            if !completed_asset_copies.is_empty() {
                if let Some(window) = import_window.upgrade() {
                    let mut model = asset_copy_library.borrow_mut();
                    let selected_playlist_id = window.get_selected_playlist_id().to_string();
                    let mut cleanup_paths = Vec::with_capacity(completed_asset_copies.len());
                    let mut changed = false;
                    let mut selected_playlist_changed = false;
                    for (event, destination_path) in completed_asset_copies {
                        let updated = model.set_track_downloaded_path(
                            &event.playlist_id,
                            &event.track_id,
                            &destination_path.to_string_lossy(),
                        );
                        cleanup_paths.push(event.source_path);
                        if updated {
                            changed = true;
                            selected_playlist_changed |= event.playlist_id == selected_playlist_id;
                        }
                    }
                    cleanup_unreferenced_assets(&model, &asset_copy_data_dir, &cleanup_paths);
                    if changed {
                        persist(&model, &asset_copy_data_dir);
                        if selected_playlist_changed && !selected_playlist_id.is_empty() {
                            refresh_window(&window, &model, Some(&selected_playlist_id));
                        }
                        refresh_queue_view(&window, &model, &provider_playback_queue.borrow());
                    }
                }
            }
            if !failed_asset_sources.is_empty() {
                cleanup_unreferenced_assets(
                    &asset_copy_library.borrow(),
                    &asset_copy_data_dir,
                    &failed_asset_sources,
                );
            }
            if !asset_copy_errors.is_empty() {
                if let Some(window) = import_window.upgrade() {
                    let details = asset_copy_errors.into_iter().take(3).collect::<Vec<_>>().join("; ");
                    window.set_library_status(
                        format!("Не удалось скопировать офлайн-файл: {details}").into(),
                    );
                }
            }

            while let Ok(event) = provider_media_rx.try_recv() {
                let Some(window) = import_window.upgrade() else { continue };
                match event {
                    ProviderMediaEvent::VkTrackImported { playlist_id, track_id, result } => {
                        match result {
                            Ok(remote_track) => {
                                let mut model = import_library.borrow_mut();
                                if model.link_vk_track(&playlist_id, &track_id, &remote_track) {
                                    persist(&model, &import_data_dir);
                                    let mut queue = provider_playback_queue.borrow_mut();
                                    rebuild_playback_queue(&mut queue, &model, &playlist_id, Some(&track_id));
                                    if window.get_selected_playlist_id().as_str() == playlist_id {
                                        refresh_window(&window, &model, Some(&playlist_id));
                                        window.set_selected_track_id(track_id.clone().into());
                                        refresh_queue_view(&window, &model, &queue);
                                    }
                                    window.set_library_status("Звук VK привязан к треку".into());
                                } else {
                                    window.set_library_status("Не удалось привязать VK: трек удалён или ссылка не содержит audio ID".into());
                                }
                            }
                            Err(error) => {
                                window.set_library_status(format!("Не удалось привязать трек VK: {error}").into());
                            }
                        }
                    }
                    ProviderMediaEvent::TrackDownloaded { playlist_id, track_id, result } => {
                        *manual_download_cancellation_for_timer.borrow_mut() = None;
                        let selected = window.get_selected_playlist_id().as_str() == playlist_id
                            && window.get_selected_track_id().as_str() == track_id;
                        if selected {
                            window.set_selected_track_download_in_progress(false);
                        }
                        match result {
                            Ok(path) => {
                                let mut model = import_library.borrow_mut();
                                let path_text = path.to_string_lossy().to_string();
                                if model.set_downloaded_path(
                                    &playlist_id,
                                    &track_id,
                                    &path_text,
                                    None,
                                ) {
                                    persist(&model, &import_data_dir);
                                    if selected {
                                        refresh_window(&window, &model, Some(&playlist_id));
                                        window.set_selected_track_id(track_id.into());
                                        window.set_library_status("Трек сохранён для офлайн-прослушивания".into());
                                    }
                                } else if selected {
                                    window.set_library_status("Трек удалён из библиотеки до завершения загрузки".into());
                                }
                            }
                            Err(error) if selected => {
                                window.set_library_status(
                                    format!("Не удалось скачать трек: {error}").into(),
                                );
                            }
                            Err(error) => {
                                tracing::warn!(%error, %playlist_id, %track_id, "single-track offline download failed");
                            }
                        }
                    }
                    ProviderMediaEvent::StreamingReady { playlist_id, track_id, result } => {
                        let selected = window.get_selected_playlist_id().as_str() == playlist_id
                            && window.get_selected_track_id().as_str() == track_id;
                        if !selected { continue; }
                        match result {
                            Ok(source) => {
                                if let Some(player) = &provider_audio_player {
                                    match player.borrow_mut().play_streaming(source) {
                                        Ok(()) => {
                                            window.set_is_playing(true);
                                            window.set_playback_progress(0.0);
                                            window.set_library_status("Потоковое воспроизведение началось; offline-копия сохраняется в фоне".into());
                                        }
                                        Err(error) => {
                                            window.set_is_playing(false);
                                            window.set_library_status(format!("Не удалось запустить поток: {error}").into());
                                        }
                                    }
                                } else {
                                    window.set_library_status("Поток подготовлен, но аудиоустройство недоступно".into());
                                }
                            }
                            Err(error) => {
                                window.set_is_playing(false);
                                window.set_library_status(format!("Не удалось подготовить поток: {error}").into());
                            }
                        }
                    }
                    ProviderMediaEvent::StreamCached { playlist_id, track_id, result } => {
                        match result {
                            Ok(path) => {
                                let mut model = import_library.borrow_mut();
                                let path_text = path.to_string_lossy().to_string();
                                if model.set_downloaded_path(&playlist_id, &track_id, &path_text, None) {
                                    persist(&model, &import_data_dir);
                                    if window.get_selected_playlist_id().as_str() == playlist_id {
                                        refresh_window(&window, &model, Some(&playlist_id));
                                        window.set_library_status("Поток воспроизводится; offline-копия сохранена".into());
                                    }
                                }
                            }
                            Err(error) => {
                                if window.get_selected_playlist_id().as_str() == playlist_id
                                    && window.get_selected_track_id().as_str() == track_id
                                {
                                    window.set_library_status(format!("Поток продолжает воспроизводиться, но offline-копию сохранить не удалось: {error}").into());
                                }
                            }
                        }
                    }
                    ProviderMediaEvent::SingleProgress { playlist_id, track_id, downloaded_bytes, total_bytes } => {
                        if window.get_selected_playlist_id().as_str() == playlist_id
                            && window.get_selected_track_id().as_str() == track_id
                        {
                            let downloaded_mib = downloaded_bytes as f64 / (1024.0 * 1024.0);
                            let expected = total_bytes
                                .map(|bytes| format!(" / {:.1} МБ", bytes as f64 / (1024.0 * 1024.0)))
                                .unwrap_or_default();
                            window.set_library_status(format!(
                                "Загрузка трека для воспроизведения: {downloaded_mib:.1} МБ{expected}"
                            ).into());
                        }
                    }
                    ProviderMediaEvent::Single { playlist_id, track_id, result } => {
                        match result {
                            Ok(path) => {
                                let mut model = import_library.borrow_mut();
                                let path_text = path.to_string_lossy().to_string();
                                if model.set_downloaded_path(&playlist_id, &track_id, &path_text, None) {
                                    persist(&model, &import_data_dir);
                                    // A slow provider request must not steal playback after the
                                    // user has selected another track or opened another playlist.
                                    let still_selected = window.get_selected_playlist_id().as_str() == playlist_id
                                        && track_id == window.get_selected_track_id().as_str();
                                    if still_selected {
                                        let mut queue = provider_playback_queue.borrow_mut();
                                        rebuild_playback_queue(&mut queue, &model, &playlist_id, Some(&track_id));
                                        refresh_queue_view(&window, &model, &queue);
                                        if let Some(player) = &provider_audio_player {
                                            match player.borrow_mut().play(&path) {
                                                Ok(()) => {
                                                    window.set_is_playing(true);
                                                    window.set_playback_progress(0.0);
                                                    window.set_library_status("Трек загружен и воспроизводится; доступен офлайн".into());
                                                }
                                                Err(error) => {
                                                    window.set_is_playing(false);
                                                    window.set_library_status(format!("Трек загружен, но воспроизведение не удалось: {error}").into());
                                                }
                                            }
                                        } else {
                                            window.set_library_status("Трек загружен, но аудиоустройство недоступно".into());
                                        }
                                    }
                                } else {
                                    window.set_library_status("Трек загружен, но запись в библиотеку не найдена".into());
                                }
                            }
                            Err(error) => {
                                if window.get_selected_playlist_id().as_str() == playlist_id
                                    && window.get_selected_track_id().as_str() == track_id
                                {
                                    window.set_is_playing(false);
                                    window.set_library_status(format!("Не удалось получить аудио: {error}").into());
                                }
                            }
                        }
                    }
                    ProviderMediaEvent::PlaylistProgress { playlist_id, completed, total, track_id, downloaded_bytes, total_bytes, downloaded_path } => {
                        // Commit each completed file immediately. If the app exits
                        // during a later track, already downloaded items remain usable.
                        if let Some(path) = downloaded_path {
                            let mut model = import_library.borrow_mut();
                            if model.set_downloaded_path(
                                &playlist_id,
                                &track_id,
                                &path.to_string_lossy(),
                                None,
                            ) {
                                persist(&model, &import_data_dir);
                                if window.get_selected_playlist_id().as_str() == playlist_id {
                                    refresh_window(&window, &model, Some(&playlist_id));
                                }
                            }
                        }
                        if window.get_selected_playlist_id().as_str() == playlist_id {
                            let fraction = total_bytes
                                .filter(|expected| *expected > 0)
                                .map(|expected| (downloaded_bytes as f64 / expected as f64).clamp(0.0, 0.99) as f32)
                                .unwrap_or(0.0);
                            window.set_playlist_download_progress(
                                if total == 0 {
                                    0.0
                                } else {
                                    ((completed as f32 + fraction) / total as f32).clamp(0.0, 0.999)
                                }
                            );
                            let mib = downloaded_bytes as f64 / (1024.0 * 1024.0);
                            let transfer_size = total_bytes
                                .map(|expected| format!(" / {:.1} МБ", expected as f64 / (1024.0 * 1024.0)))
                                .unwrap_or_default();
                            window.set_library_status(format!(
                                "Загрузка плейлиста: {completed}/{total} · {} · {mib:.1} МБ{}",
                                track_id, transfer_size
                            ).into());
                        }
                    }
                    ProviderMediaEvent::PlaylistFinished { playlist_id, recovered_track_ids, report } => {
                        // Progress events are sent before this terminal event on the
                        // same channel, so successful paths have already been persisted.
                        let model = import_library.borrow();
                        // Count only files still attached to live library entries;
                        // tracks may have been removed while the background batch ran.
                        let saved = report.downloaded.iter()
                            .map(|downloaded| downloaded.track_id.as_str())
                            .chain(recovered_track_ids.iter().map(String::as_str))
                            .filter(|track_id| {
                                queue_track_metadata(&model, &playlist_id, track_id)
                                    .and_then(|track| track.get("localPath").and_then(serde_json::Value::as_str).map(str::to_owned))
                                    .is_some_and(|path| Path::new(&path).is_file())
                            })
                            .count();
                        if window.get_selected_playlist_id().as_str() == playlist_id {
                            refresh_window(&window, &model, Some(&playlist_id));
                        }
                        let failed_items = report.failed.iter().filter_map(|failure| {
                            let metadata = queue_track_metadata(&model, &playlist_id, &failure.track_id)?;
                            Some(DownloadFailureInfo {
                                track_id: failure.track_id.clone().into(),
                                title: metadata.get("title").and_then(serde_json::Value::as_str)
                                    .unwrap_or("Без названия").into(),
                                artist: metadata.get("artist").and_then(serde_json::Value::as_str)
                                    .unwrap_or("Неизвестный исполнитель").into(),
                                message: failure.message.chars().take(240).collect::<String>().into(),
                            })
                        }).collect::<Vec<_>>();
                        if window.get_selected_playlist_id().as_str() == playlist_id {
                            window.set_failed_downloads(ModelRc::new(VecModel::from(failed_items)));
                        }
                        let failed = report.failed.len();
                        let first_error = report.failed.first().map(|failure| failure.message.as_str()).unwrap_or("");
                        let status = if report.cancelled {
                            format!("Загрузка остановлена: сохранено {saved}, ошибок {failed}")
                        } else if failed == 0 {
                            format!("Плейлист загружен офлайн: {saved} треков")
                        } else {
                            format!("Загрузка завершена: сохранено {saved}, ошибок {failed}. {first_error}")
                        };
                        window.set_library_status(status.into());
                        let (notification_title, notification_message, notification_kind) =
                            if report.cancelled {
                                (
                                    "Загрузка остановлена",
                                    format!("Сохранено {saved} треков · ошибок {failed}"),
                                    1,
                                )
                            } else if failed == 0 {
                                (
                                    "Плейлист готов офлайн",
                                    format!("Сохранено {saved} треков для воспроизведения без сети"),
                                    0,
                                )
                            } else {
                                (
                                    "Не все треки загружены",
                                    format!(
                                        "Сохранено {saved} · ошибок {failed}: {}",
                                        first_error.chars().take(96).collect::<String>()
                                    ),
                                    2,
                                )
                            };
                        show_notification(
                            &window,
                            &notification_timer_for_import,
                            notification_title,
                            &notification_message,
                            notification_kind,
                        );
                        window.set_playlist_download_in_progress(false);
                        window.set_playlist_download_progress(if report.cancelled { 0.0 } else { 1.0 });
                        playlist_download_cancellation_for_timer.borrow_mut().take();
                    }
                }
            }
            while let Ok(event) = yandex_auth_rx.try_recv() {
                match event {
                    YandexAuthEvent::Device {
                        user_code,
                        verification_url,
                        expires_in,
                    } => {
                        if let Some(window) = import_window.upgrade() {
                            window.set_yandex_auth_code(user_code.into());
                            window.set_yandex_auth_url(verification_url.into());
                            window.set_yandex_account_status(
                                format!("Подтвердите вход в течение {expires_in} сек.").into(),
                            );
                        }
                    }
                    YandexAuthEvent::Cancelled => {
                        *yandex_auth_busy_for_timer.borrow_mut() = false;
                        if let Some(window) = import_window.upgrade() {
                            window.set_yandex_auth_code("".into());
                            window.set_yandex_auth_url("".into());
                            window.set_yandex_account_status("Авторизация отменена".into());
                        }
                    }
                    YandexAuthEvent::Connected => {
                        *yandex_auth_busy_for_timer.borrow_mut() = false;
                        if let Some(window) = import_window.upgrade() {
                            window.set_yandex_auth_code("".into());
                            window.set_yandex_auth_url("".into());
                            window.set_yandex_account_status("Аккаунт Яндекса подключён".into());
                            window.set_library_status(
                                "Авторизация Яндекс Музыки сохранена в Windows Credential Manager"
                                    .into(),
                            );
                        }
                    }
                    YandexAuthEvent::Failed(error) => {
                        *yandex_auth_busy_for_timer.borrow_mut() = false;
                        if let Some(window) = import_window.upgrade() {
                            window.set_yandex_account_status(
                                format!("Ошибка авторизации: {error}").into(),
                            );
                        }
                    }
                }
            }
            while let Ok(event) = spotify_playlist_rx.try_recv() {
                *import_busy_for_timer.borrow_mut() = false;
                if let Some(window) = import_window.upgrade() {
                    match event {
                        SpotifyPlaylistEvent::Loaded(playlists) => {
                            let count = playlists.len();
                            *spotify_playlists_state_for_timer.borrow_mut() = playlists;
                            spotify_selected_ids_for_timer.borrow_mut().clear();
                            let rows = spotify_playlist_rows(
                                &spotify_playlists_state_for_timer.borrow(),
                                &spotify_selected_ids_for_timer.borrow(),
                            );
                            window.set_spotify_playlists(ModelRc::new(VecModel::from(rows)));
                            window.set_spotify_account_status("Аккаунт Spotify подключён".into());
                            window.set_library_status(format!("Плейлистов Spotify: {count}").into());
                        }
                        SpotifyPlaylistEvent::Failed(error) => {
                            window.set_spotify_account_status(format!("Spotify: {error}").into());
                        }
                    }
                }
            }
            while let Ok(event) = spotify_auth_rx.try_recv() {
                *spotify_auth_busy_for_timer.borrow_mut() = false;
                if let Some(window) = import_window.upgrade() {
                    match event {
                        SpotifyAuthEvent::Connected => {
                            window.set_spotify_account_status("Аккаунт Spotify подключён".into());
                            window.set_library_status("Spotify подключён. Можно импортировать сохранённые треки или вставить ссылку на трек/плейлист.".into());
                        }
                        SpotifyAuthEvent::Failed(error) => {
                            window.set_spotify_account_status(format!("Ошибка Spotify: {error}").into());
                        }
                    }
                }
            }
            while let Ok(event) = yandex_playlist_rx.try_recv() {
                *import_busy_for_timer.borrow_mut() = false;
                if let Some(window) = import_window.upgrade() {
                    match event {
                        YandexPlaylistEvent::Loaded(entries) => {
                            let playlists = entries.into_iter().filter_map(|entry| {
                                let owner = entry.get("owner").and_then(serde_json::Value::as_str)?;
                                let kind = entry.get("kind").and_then(serde_json::Value::as_str)?;
                                let title = entry.get("title").and_then(serde_json::Value::as_str)
                                    .unwrap_or("Плейлист Яндекс Музыки");
                                let count = entry.get("trackCount").and_then(serde_json::Value::as_u64).unwrap_or(0);
                                Some(YandexPlaylistInfo {
                                    id: format!("{owner}:{kind}").into(),
                                    title: title.into(),
                                    track_count: format!("{count} треков").into(),
                                    is_selected: yandex_selected_ids_for_timer.borrow().contains(&format!("{owner}:{kind}")),
                                })
                            }).collect::<Vec<_>>();
                            let count = playlists.len();
                            *yandex_playlists_state_for_timer.borrow_mut() = playlists.clone();
                            window.set_yandex_playlists(ModelRc::new(VecModel::from(playlists)));
                            window.set_library_status(format!("Найдено плейлистов Яндекса: {count}").into());
                        }
                        YandexPlaylistEvent::Failed(error) => {
                            window.set_library_status(format!("Не удалось получить плейлисты Яндекса: {error}").into());
                        }
                    }
                }
            }
            while let Ok(event) = playlist_sync_rx.try_recv() {
                match event {
                    PlaylistSyncEvent::Loaded { playlist_id, tracks, match_source_order } => {
                        let report = {
                            let mut library = import_library.borrow_mut();
                            let remove_missing = library
                                .all()
                                .iter()
                                .find(|playlist| {
                                    playlist.get("id").and_then(serde_json::Value::as_str)
                                        == Some(playlist_id.as_str())
                                })
                                .and_then(|playlist| playlist.get("removeMissingOnSync"))
                                .and_then(serde_json::Value::as_bool)
                                .unwrap_or(false);
                            let orphan_candidates = library
                                .all()
                                .iter()
                                .find(|playlist| {
                                    playlist.get("id").and_then(serde_json::Value::as_str)
                                        == Some(playlist_id.as_str())
                                })
                                .map(playlist_asset_paths)
                                .unwrap_or_default();
                            let report = library.sync_provider_tracks(
                                &playlist_id,
                                tracks,
                                remove_missing,
                                match_source_order,
                            );
                            cleanup_unreferenced_assets(
                                &library,
                                &import_data_dir,
                                &orphan_candidates,
                            );
                            persist(&library, &import_data_dir);
                            report
                        };
                        if let Some(window) = import_window.upgrade() {
                            refresh_window(
                                &window,
                                &import_library.borrow(),
                                Some(&playlist_id),
                            );
                            window.set_library_status(
                                format!(
                                    "Плейлист обновлён · добавлено: {} · удалено: {}",
                                    report.added, report.removed
                                )
                                .into(),
                            );
                        }
                        syncing_playlists_for_timer.borrow_mut().remove(&playlist_id);
                    }
                    PlaylistSyncEvent::Failed { playlist_id, error } => {
                        syncing_playlists_for_timer.borrow_mut().remove(&playlist_id);
                        if let Some(window) = import_window.upgrade() {
                            window.set_library_status(
                                format!("Не удалось обновить плейлист: {error}").into(),
                            );
                        }
                    }
                }
            }

            if let Ok(result) = provider_rx.try_recv() {
                *import_busy_for_timer.borrow_mut() = false;
                match result {
                    Ok((title, tracks, expanded_source_url)) if !tracks.is_empty() => {
                        let pending_source_url = provider_import_source_for_timer.borrow_mut().take();
                        let source_url = expanded_source_url.or(pending_source_url);
                        *pending_for_timer.borrow_mut() = Some(PendingImport {
                            files: Vec::new(),
                            folder_groups: Vec::new(),
                            preflight_errors: Vec::new(),
                            tracks,
                            suggested_title: title.clone(),
                            source_url,
                        });
                        if let Some(window) = import_window.upgrade() {
                            window.set_import_dialog_has_folder_groups(false);
                            window.set_import_dialog_has_loose_files(true);
                            window.set_import_dialog_title("Импорт плейлиста по ссылке".into());
                            window.set_import_new_playlist_title(title.into());
                            window.set_import_selected_playlist_id("__new__".into());
                            window.set_import_dialog_open(true);
                        }
                    }
                    Ok(_) => {
                        provider_import_source_for_timer.borrow_mut().take();
                        if let Some(window) = import_window.upgrade() {
                            window.set_library_status("Источник не вернул композиций".into());
                        }
                    }
                    Err(error) => {
                        provider_import_source_for_timer.borrow_mut().take();
                        if let Some(window) = import_window.upgrade() {
                            window.set_library_status(format!("Ошибка импорта: {error}").into());
                        }
                    }
                }
                return;
            }
            if let Ok(paths) = dropped_files_rx.try_recv() {
                let Some(window) = import_window.upgrade() else {
                    return;
                };
                if *import_busy_for_timer.borrow() || window.get_import_dialog_open() {
                    window.set_library_status(
                        "Дождитесь завершения текущего импорта перед добавлением файлов".into(),
                    );
                    return;
                }
                *import_busy_for_timer.borrow_mut() = true;
                window.set_library_status("Обрабатываем перетащенные файлы и папки…".into());
                let tx = folder_sender_for_drop.clone();
                let spawn_result = std::thread::Builder::new()
                    .name("playlist-file-drop-import".to_owned())
                    .spawn(move || {
                        let mut groups = Vec::new();
                        let mut files = Vec::new();
                        let mut errors = Vec::new();
                        let mut title = "Перетащенная музыка".to_owned();
                        let single_directory = if paths.len() == 1 {
                            paths[0].is_dir()
                        } else {
                            false
                        };
                        for path in paths {
                            if path.is_dir() {
                                if single_directory {
                                    if let Some(name) = path.file_name().and_then(|value| value.to_str()) {
                                        title = name.to_owned();
                                    }
                                }
                                match playlist_player_native::media::scan_folder(&path) {
                                    Ok(found) => groups.extend(found),
                                    Err(error) => errors.push(format!("{}: {error:#}", path.display())),
                                }
                            } else if playlist_player_native::media::is_audio_file(&path) {
                                files.push(path);
                            }
                        }
                        files.sort();
                        files.dedup();
                        let _ = tx.send((groups, files, title, errors));
                    });
                if let Err(error) = spawn_result {
                    *import_busy_for_timer.borrow_mut() = false;
                    window.set_library_status(
                        format!("Не удалось обработать перетащенные файлы: {error}").into(),
                    );
                }
                return;
            }

            if let Ok((folder_groups, files, title, errors)) = folder_rx.try_recv() {
                *import_busy_for_timer.borrow_mut() = false;
                if !errors.is_empty() {
                    tracing::warn!(errors = ?errors, "some folders could not be scanned");
                }
                if files.is_empty() && folder_groups.is_empty() {
                    if let Some(window) = folder_window.upgrade() {
                        window
                            .set_library_status("В выбранных папках аудиофайлы не найдены".into());
                    }
                } else {
                    let has_folder_groups = !folder_groups.is_empty();
                    let has_loose_files = !files.is_empty();
                    *pending_for_timer.borrow_mut() = Some(PendingImport {
                        files,
                        folder_groups,
                        preflight_errors: errors,
                        tracks: Vec::new(),
                        suggested_title: title.clone(),
                        source_url: None,
                    });
                    if let Some(window) = folder_window.upgrade() {
                        window.set_import_dialog_has_folder_groups(has_folder_groups);
                        window.set_import_dialog_has_loose_files(has_loose_files);
                        window.set_import_dialog_title("Импорт папок и файлов".into());
                        window.set_import_new_playlist_title(title.into());
                        window.set_import_selected_playlist_id("__new__".into());
                        window.set_import_dialog_open(true);
                    }
                }
                return;
            }
            let Ok((destination, new_title, tracks, errors, source_url, folder_tracks)) =
                import_rx.try_recv()
            else {
                return;
            };
            *import_busy_for_timer.borrow_mut() = false;
            let mut model = import_library.borrow_mut();
            let mut added = 0;
            let mut created_playlists = 0;
            for (group_title, group_tracks) in folder_tracks {
                if group_tracks.is_empty() {
                    continue;
                }
                let id = model.create_playlist(&group_title);
                let group_added = model.add_local_tracks(&id, group_tracks);
                if group_added > 0 {
                    added += group_added;
                    created_playlists += 1;
                } else {
                    model.delete_playlist(&id);
                }
            }

            let selected_destination = if tracks.is_empty() {
                None
            } else {
                let created_new = destination == "__new__";
                let id = if created_new {
                    let id = model.create_playlist(if new_title.trim().is_empty() {
                        "Импортированная музыка"
                    } else {
                        new_title.as_str()
                    });
                    if let Some(source_url) = source_url.as_deref() {
                        model.set_source_url(&id, source_url);
                    }
                    id
                } else {
                    destination
                };
                let added_local = model.add_local_tracks(&id, tracks.clone());
                let added_provider = model.add_provider_tracks(&id, tracks);
                let destination_added = added_local + added_provider;
                added += destination_added;
                if created_new && destination_added > 0 {
                    created_playlists += 1;
                }
                Some(id)
            };
            if added > 0 {
                persist(&model, &import_data_dir);
            }
            if let Some(window) = import_window.upgrade() {
                window.set_import_dialog_open(false);
                window.set_import_dialog_has_folder_groups(false);
                window.set_import_dialog_has_loose_files(true);
                refresh_window(&window, &model, selected_destination.as_deref());
                window.set_library_status(
                    format!(
                        "Добавлено треков: {added} · создано плейлистов: {created_playlists} · ошибок: {}",
                        errors.len()
                    )
                    .into(),
                );
            }
            if !errors.is_empty() {
                tracing::warn!(errors = ?errors, "some audio files could not be imported");
            }
        },
    );
    refresh_window(&window, &library.borrow(), None);
    if visual_capture_mode {
        let playlist_detail_capture = playlist_capture
            || mini_player_capture
            || offline_failed_capture
            || offline_complete_capture
            || edit_capture
            || track_context_menu_capture;
        if playlist_detail_capture {
            refresh_window(&window, &library.borrow(), Some("visual-playlist"));
        }
        if let Some(theme) = visual_theme {
            window.set_theme_choice(theme);
        }
        // Visual captures must not inherit the runner's persisted appearance.
        // Electron's default matrix is the original dark/pink appearance (index 0);
        // extended appearance screenshots pass an explicit override.
        window.set_appearance_choice(visual_appearance.unwrap_or(0));
        window.set_spectrum_list(true);
        window.set_spectrum_mini(true);
        // Match Electron's full-player reference, where the optional large
        // spectrum panel is disabled unless the user explicitly enables it.
        window.set_spectrum_full(false);
        window.set_visual_mini_player_capture(mini_player_capture);
        let has_active_player = !empty_capture && (!playlist_capture || mini_player_capture);
        let active_track_number = if mini_player_capture {
            3
        } else if offline_complete_capture || edit_capture || track_context_menu_capture {
            5
        } else {
            4
        };
        let active_track_artist = match active_track_number {
            3 => "Anna Asti",
            5 => "Zivert",
            _ => "Мот",
        };
        window.set_selected_track_id(if has_active_player {
            format!("visual-track-{active_track_number}").into()
        } else {
            "".into()
        });
        window.set_selected_track_title(if has_active_player {
            format!("Трек номер {active_track_number}").into()
        } else {
            "".into()
        });
        window.set_selected_track_artist(if has_active_player {
            active_track_artist.into()
        } else {
            "".into()
        });
        window.set_selected_track_cover(if has_active_player {
            if mini_player_capture {
                std::env::var("PLAYLIST_PLAYER_VISUAL_COVER_2")
                    .ok()
                    .map(|path| cached_cover_image(&path))
                    .unwrap_or_default()
            } else if edit_capture || track_context_menu_capture {
                std::env::var("PLAYLIST_PLAYER_VISUAL_COVER_0")
                    .ok()
                    .map(|path| cached_cover_image(&path))
                    .unwrap_or_default()
            } else {
                std::env::var("PLAYLIST_PLAYER_VISUAL_TRACK_COVER")
                    .ok()
                    .map(|path| cached_cover_image(&path))
                    .unwrap_or_default()
            }
        } else {
            slint::Image::default()
        });
        // Refresh after selecting the deterministic fixture track so its row,
        // cover and mini-player all reflect the same active item.
        if has_active_player && playlist_detail_capture {
            refresh_window(&window, &library.borrow(), Some("visual-playlist"));
        } else if has_active_player {
            // The library-home reference keeps playback active without opening
            // the playlist detail page or its inline track editor.
            window.set_track_editor_open(false);
        }
        window.set_is_playing(has_active_player);
        let edit_or_context_capture = edit_capture || track_context_menu_capture;
        window.set_playback_progress(if has_active_player && !mini_player_capture {
            0.35
        } else {
            0.0
        });
        window.set_playback_position_label(
            if edit_or_context_capture {
                "0:14"
            } else if has_active_player && !mini_player_capture {
                "0:01"
            } else {
                "0:00"
            }
            .into(),
        );
        window.set_playback_duration_label(if has_active_player { "0:40" } else { "0:00" }.into());
        if offline_failed_capture {
            show_notification(
                &window,
                &notification_timer,
                "Не все треки доступны",
                "Часть файлов не удалось сохранить офлайн",
                2,
            );
        } else if offline_complete_capture && !track_context_menu_capture {
            show_notification(
                &window,
                &notification_timer,
                "Плейлист готов офлайн",
                "Все треки сохранены и доступны без сети",
                0,
            );
        }
        if offline_failed_capture || (offline_complete_capture && !track_context_menu_capture) {
            // Keep the mini-player populated without showing a selected row or
            // the track editor inside the offline-progress reference state.
            window.set_selected_track_id("".into());
            window.set_track_editor_open(false);
        } else if track_context_menu_capture || mini_player_capture {
            // These reference states keep the selected row but hide inline editing.
            window.set_track_editor_open(false);
        }
        let spectrum = (0..96)
            .map(|index| -72.0 + ((index as f32 * 0.31).sin().abs() * 48.0))
            .collect::<Vec<_>>();
        let peaks = spectrum
            .iter()
            .map(|value| (value + 5.0).min(0.0))
            .collect::<Vec<_>>();
        window.set_spectrum_pre_dbfs(ModelRc::new(VecModel::from(spectrum.clone())));
        window.set_spectrum_post_dbfs(ModelRc::new(VecModel::from(spectrum)));
        window.set_spectrum_pre_peak_dbfs(ModelRc::new(VecModel::from(peaks.clone())));
        window.set_spectrum_post_peak_dbfs(ModelRc::new(VecModel::from(peaks)));
        if settings_capture {
            window.set_settings_open(true);
        }
        if full_player_capture {
            window.set_full_player_open(true);
        }
        if eq_capture {
            window.set_eq_open(true);
        }
        if add_menu_capture {
            window.set_add_menu_open(true);
        }
        if playlist_manager_capture {
            window.set_playlist_manager_open(true);
        }
        if queue_capture {
            window.set_queue_open(true);
        }
        if edit_capture {
            window.set_track_selection_mode(true);
            let selected_ids = vec!["visual-track-1".to_string(), "visual-track-2".to_string()];
            *selected_track_ids.borrow_mut() = selected_ids.clone();
            let track_model = window.get_tracks();
            let tracks = (0..track_model.row_count())
                .filter_map(|index| track_model.row_data(index))
                .map(|mut track| {
                    track.is_selected = selected_ids
                        .iter()
                        .any(|id| id.as_str() == track.id.as_str());
                    track
                })
                .collect::<Vec<_>>();
            window.set_tracks(ModelRc::new(VecModel::from(tracks)));
            window.set_selected_track_count(selected_ids.len() as i32);
        }
        if offline_failed_capture {
            window.set_failed_downloads(ModelRc::new(VecModel::from(vec![
                DownloadFailureInfo {
                    track_id: "visual-track-4".into(),
                    title: "Трек номер 4".into(),
                    artist: "Мот".into(),
                    message: "Сервер временно недоступен".into(),
                },
                DownloadFailureInfo {
                    track_id: "visual-track-8".into(),
                    title: "Трек номер 8".into(),
                    artist: "Zivert".into(),
                    message: "Не удалось получить аудиофайл".into(),
                },
            ])));
            window.set_playlist_download_progress(1.0);
        }
        if track_context_menu_capture {
            window.set_context_menu_track_id("visual-track-5".into());
            window.set_track_context_menu_open(true);
        }
        if queue_capture {
            let queue =
                build_playback_queue(&library.borrow(), "visual-playlist", Some("visual-track-5"));
            *playback_queue.borrow_mut() = queue;
            refresh_queue_view(&window, &library.borrow(), &playback_queue.borrow());
        }
    }

    {
        let audio_player = audio_player.clone();
        let weak = window.as_weak();
        window.on_toggle_playback(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let Some(player) = &audio_player else {
                window.set_library_status("Аудиоустройство вывода недоступно".into());
                return;
            };
            match player.borrow_mut().toggle() {
                Ok(playing) => window.set_is_playing(playing),
                Err(error) => {
                    window.set_is_playing(false);
                    window.set_library_status(format!("Ошибка воспроизведения: {}", error).into());
                    tracing::warn!(%error, "playback toggle failed");
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        {
            let search_library = Rc::clone(&library);
            let search_window = window.as_weak();
            window.on_search_changed(move |_| {
                if let Some(window) = search_window.upgrade() {
                    let selected = window.get_selected_playlist_id().to_string();
                    refresh_window(
                        &window,
                        &search_library.borrow(),
                        if selected.is_empty() {
                            None
                        } else {
                            Some(selected.as_str())
                        },
                    );
                }
            });
        }

        window.on_create_playlist(move |title| {
            let mut model = library.borrow_mut();
            model.create_playlist(title.as_str());
            persist(&model, &data_dir);
            if let Some(window) = weak.upgrade() {
                window.set_new_playlist_title("".into());
                refresh_window(&window, &model, None);
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let queue = Rc::clone(&playback_queue);
        let selected = Rc::clone(&selected_track_ids);
        let weak = window.as_weak();
        window.on_open_playlist(move |id| {
            selected.borrow_mut().clear();
            let model = library.borrow();
            {
                let mut playback_queue = queue.borrow_mut();
                rebuild_playback_queue(&mut playback_queue, &model, id.as_str(), None);
            }
            if let Some(window) = weak.upgrade() {
                refresh_queue_view(&window, &model, &queue.borrow());
                window.set_selected_track_id("".into());
                window.set_selected_track_title("".into());
                window.set_selected_track_artist("".into());
                window.set_selected_track_cover(slint::Image::default());
                window.set_selected_track_count(0);
                window.set_track_selection_mode(false);
                window.set_failed_downloads(ModelRc::new(VecModel::from(
                    Vec::<DownloadFailureInfo>::new(),
                )));
                window.set_is_playing(false);
                window.set_playback_progress(0.0);
                refresh_window(&window, &model, Some(id.as_str()));
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_rename_playlist(move |id, title| {
            let mut model = library.borrow_mut();
            if model.rename_playlist(id.as_str(), title.as_str()) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(id.as_str()));
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_delete_playlist(move |id| {
            let mut model = library.borrow_mut();
            let assets = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str())
                })
                .map(playlist_asset_paths)
                .unwrap_or_default();
            if model.delete_playlist(id.as_str()) {
                cleanup_unreferenced_assets(&model, &data_dir, &assets);
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, None);
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_toggle_pin(move |id| {
            let mut model = library.borrow_mut();
            let pinned = model
                .all()
                .iter()
                .find(|p| p.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str()))
                .and_then(|p| p.get("isPinned"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if model.set_pinned(id.as_str(), !pinned) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, None);
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_move_playlist(move |id, offset| {
            let mut model = library.borrow_mut();
            if model.move_playlist(id.as_str(), offset) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, None);
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let asset_copy_tx = asset_copy_tx.clone();
        let weak = window.as_weak();
        window.on_duplicate_playlist(move |id| {
            let mut model = library.borrow_mut();
            let source_tracks = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(new_playlist_id) = model.duplicate_playlist(id.as_str()) {
                let destination_tracks = model
                    .all()
                    .iter()
                    .find(|playlist| {
                        playlist.get("id").and_then(serde_json::Value::as_str)
                            == Some(new_playlist_id.as_str())
                    })
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut copy_jobs = Vec::new();
                for (source_track, destination_track) in
                    source_tracks.iter().zip(destination_tracks.iter())
                {
                    let source_path = source_track
                        .get("localPath")
                        .and_then(serde_json::Value::as_str)
                        .map(PathBuf::from)
                        .filter(|path| storage::is_managed_file(&download_root, path));
                    let (Some(source_path), Some(destination_track_id)) = (
                        source_path,
                        destination_track
                            .get("id")
                            .and_then(serde_json::Value::as_str),
                    ) else {
                        continue;
                    };
                    copy_jobs.push(ManagedAssetCopyJob {
                        playlist_id: new_playlist_id.clone(),
                        track_id: destination_track_id.to_owned(),
                        source_path,
                    });
                }
                if let Err(error) =
                    spawn_managed_asset_copies(&asset_copy_tx, download_root.clone(), copy_jobs)
                {
                    tracing::warn!(%error, "could not start duplicated playlist asset copies");
                }
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, None);
                    window.set_library_status(
                        "Плейлист продублирован; офлайн-копии переносятся в фоне".into(),
                    );
                }
            }
        });
    }
    {
        let selected = Rc::clone(&selected_track_ids);
        let weak = window.as_weak();
        window.on_toggle_track_selection(move |track_id| {
            let Some(window) = weak.upgrade() else { return };
            let mut ids = selected.borrow_mut();
            if track_id.as_str() == "__clear__" {
                ids.clear();
            } else if let Some(index) = ids.iter().position(|id| id == track_id.as_str()) {
                ids.remove(index);
            } else {
                ids.push(track_id.to_string());
            }
            let track_model = window.get_tracks();
            let tracks = (0..track_model.row_count())
                .filter_map(|index| track_model.row_data(index))
                .map(|mut track| {
                    track.is_selected = ids.iter().any(|id| id.as_str() == track.id.as_str());
                    track
                })
                .collect::<Vec<_>>();
            window.set_tracks(ModelRc::new(VecModel::from(tracks)));
            window.set_selected_track_count(ids.len() as i32);
        });
    }
    {
        let library = Rc::clone(&library);
        let selected = Rc::clone(&selected_track_ids);
        let weak = window.as_weak();
        window.on_select_all_tracks(move || {
            let Some(window) = weak.upgrade() else { return };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let model = library.borrow();
            let ids = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .map(|tracks| {
                    tracks
                        .iter()
                        .filter_map(|track| {
                            track
                                .get("id")
                                .and_then(serde_json::Value::as_str)
                                .map(str::to_owned)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let mut selected = selected.borrow_mut();
            if selected.len() == ids.len() && !ids.is_empty() {
                selected.clear();
            } else {
                *selected = ids;
            }
            let track_model = window.get_tracks();
            let tracks = (0..track_model.row_count())
                .filter_map(|index| track_model.row_data(index))
                .map(|mut track| {
                    track.is_selected = selected.iter().any(|id| id.as_str() == track.id.as_str());
                    track
                })
                .collect::<Vec<_>>();
            window.set_tracks(ModelRc::new(VecModel::from(tracks)));
            window.set_selected_track_count(selected.len() as i32);
        });
    }
    {
        let library = Rc::clone(&library);
        let selected = Rc::clone(&selected_track_ids);
        let data_dir = data_dir.clone();
        let queue = Rc::clone(&playback_queue);
        let weak = window.as_weak();
        window.on_delete_selected_tracks(move || {
            let Some(window) = weak.upgrade() else { return };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let ids = std::mem::take(&mut *selected.borrow_mut());
            if ids.is_empty() {
                return;
            }
            let protected_id = queue.borrow().current().map(|track| track.id.clone());
            let mut model = library.borrow_mut();
            let mut deleted = 0usize;
            let mut protected = 0usize;
            let mut assets = Vec::new();
            for track_id in ids {
                if protected_id.as_deref() == Some(track_id.as_str()) {
                    protected += 1;
                    continue;
                }
                if let Some(track) = model
                    .all()
                    .iter()
                    .find(|playlist| {
                        playlist.get("id").and_then(serde_json::Value::as_str)
                            == Some(playlist_id.as_str())
                    })
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| {
                        tracks.iter().find(|track| {
                            track.get("id").and_then(serde_json::Value::as_str)
                                == Some(track_id.as_str())
                        })
                    })
                {
                    assets.extend(track_asset_paths(track));
                }
                if model.delete_track(&playlist_id, &track_id) {
                    queue.borrow_mut().remove_track(&track_id);
                    deleted += 1;
                }
            }
            cleanup_unreferenced_assets(&model, &data_dir, &assets);
            persist(&model, &data_dir);
            window.set_selected_track_count(0);
            refresh_window(&window, &model, Some(&playlist_id));
            window.set_library_status(
                if protected > 0 {
                    format!("Удалено треков: {deleted}; текущий трек пропущен")
                } else {
                    format!("Удалено треков: {deleted}")
                }
                .into(),
            );
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_delete_track(move |track_id| {
            let mut model = library.borrow_mut();
            let selected = weak
                .upgrade()
                .map(|w| w.get_selected_playlist_id().to_string())
                .unwrap_or_default();
            let assets = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(selected.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .map(track_asset_paths)
                .unwrap_or_default();
            if model.delete_track(&selected, track_id.as_str()) {
                cleanup_unreferenced_assets(&model, &data_dir, &assets);
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    if track_id == window.get_selected_track_id().as_str() {
                        window.set_selected_track_id("".into());
                        window.set_selected_track_title("".into());
                        window.set_selected_track_artist("".into());
                        window.set_selected_track_cover(slint::Image::default());
                    }
                    refresh_window(&window, &model, Some(&selected));
                }
            }
        });
    }
    {
        let timer = Rc::clone(&sleep_timer);
        let weak = window.as_weak();
        window.on_cycle_sleep_timer(move || {
            let mode = timer.borrow_mut().cycle(std::time::Instant::now());
            if let Some(window) = weak.upgrade() {
                let value = match mode {
                    SleepTimerMode::Off => 0,
                    SleepTimerMode::AfterTrack => 1,
                    SleepTimerMode::FifteenMinutes => 2,
                    SleepTimerMode::ThirtyMinutes => 3,
                    SleepTimerMode::SixtyMinutes => 4,
                };
                window.set_sleep_timer_mode(value);
            }
        });
    }
    {
        let player = audio_player.clone();
        let weak = window.as_weak();
        window.on_cycle_playback_speed(move || {
            let Some(player) = &player else {
                return;
            };
            let speed = player.borrow_mut().cycle_speed();
            if let Some(window) = weak.upgrade() {
                window.set_playback_speed_label(format!("{speed:.2}×").into());
                window.set_library_status(format!("Скорость воспроизведения: {speed:.2}×").into());
                window.invoke_preferences_changed();
            }
        });
    }
    {
        let player = audio_player.clone();
        let weak = window.as_weak();
        window.on_volume_changed(move |volume| {
            if let Some(player) = &player {
                player.borrow_mut().set_volume(volume);
            }
            if let Some(window) = weak.upgrade() {
                window.set_volume(volume.clamp(0.0, 1.0));
                window.invoke_preferences_changed();
            }
        });
    }
    {
        let player = audio_player.clone();
        let weak = window.as_weak();
        window.on_seek_to(move |fraction| {
            let Some(player) = &player else {
                return;
            };
            let player = player.borrow();
            let Some(duration) = player.duration() else {
                return;
            };
            let target = duration.mul_f32(fraction.clamp(0.0, 1.0));
            if let Err(error) = player.seek(target) {
                tracing::warn!(%error, "audio seek failed");
                if let Some(window) = weak.upgrade() {
                    window
                        .set_library_status(format!("Не удалось перемотать трек: {error}").into());
                }
            }
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_toggle_shuffle(move || {
            let enabled = !queue.borrow().is_shuffled();
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64;
            queue.borrow_mut().set_shuffle(enabled, seed);
            if let Some(window) = weak.upgrade() {
                window.set_queue_shuffle(enabled);
                refresh_queue_view(&window, &library.borrow(), &queue.borrow());
            }
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let weak = window.as_weak();
        window.on_cycle_repeat(move || {
            let mut queue = queue.borrow_mut();
            let next = match queue.repeat() {
                RepeatMode::Off => RepeatMode::All,
                RepeatMode::All => RepeatMode::One,
                RepeatMode::One => RepeatMode::Off,
            };
            queue.set_repeat(next);
            if let Some(window) = weak.upgrade() {
                window.set_repeat_mode(match next {
                    RepeatMode::Off => 0,
                    RepeatMode::All => 1,
                    RepeatMode::One => 2,
                });
            }
        });
    }

    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_queue_add_selected(move |play_next| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            if track_id.is_empty() {
                return;
            }
            let model = library.borrow();
            let Some(track) = queue_track_metadata(&model, &playlist_id, &track_id) else {
                return;
            };
            // Provider tracks can enter the queue before their first offline
            // download; stale cache paths are ignored and re-resolved on play.
            let Some(mut item) = queue_track_from_metadata(&track) else {
                window.set_library_status(
                    "В очередь можно добавлять локальные треки и треки VK/Яндекс Музыки".into(),
                );
                return;
            };
            item.id = track_id;
            if play_next {
                queue.borrow_mut().play_next(item);
            } else {
                queue.borrow_mut().enqueue(item);
            }
            refresh_queue_view(&window, &model, &queue.borrow());
            window.set_queue_open(true);
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_play_selected_playlist(move |shuffle| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let model = library.borrow();
            let mut replacement = build_playback_queue(&model, &playlist_id, None);
            if replacement.tracks().is_empty() {
                window.set_library_status("В плейлисте пока нет доступных треков".into());
                return;
            }
            if shuffle {
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos() as u64;
                replacement.set_shuffle(true, seed);
            }
            *queue.borrow_mut() = replacement;
            refresh_queue_view(&window, &model, &queue.borrow());
            drop(model);
            window.invoke_queue_select(0);
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let player = audio_player.clone();
        let weak = window.as_weak();
        window.on_queue_select(move |index| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let selected = queue.borrow_mut().select_index(index as usize).cloned();
            let Some(track) = selected else {
                return;
            };
            let model = library.borrow();
            let metadata = model.all().iter().find_map(|playlist| {
                playlist
                    .get("tracks")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| {
                        tracks.iter().find(|item| {
                            item.get("id").and_then(serde_json::Value::as_str)
                                == Some(track.id.as_str())
                        })
                    })
            });
            let Some(metadata) = metadata else {
                window.set_library_status("Трек очереди больше не найден в библиотеке".into());
                return;
            };
            if track.path.as_os_str().is_empty()
                || (matches!(
                    metadata.get("source").and_then(serde_json::Value::as_str),
                    Some("vk" | "yandex")
                ) && !track.path.is_file())
            {
                if !matches!(
                    metadata.get("source").and_then(serde_json::Value::as_str),
                    Some("vk" | "yandex")
                ) {
                    window.set_library_status("Источник трека больше недоступен".into());
                    return;
                }
                window.set_selected_track_id(track.id.clone().into());
                window.set_selected_track_title(
                    metadata
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                window.set_selected_track_artist(
                    metadata
                        .get("artist")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                window.set_selected_track_cover(
                    metadata
                        .get("customCoverPath")
                        .or_else(|| metadata.get("coverPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(cached_cover_image)
                        .unwrap_or_default(),
                );
                drop(model);
                window.invoke_select_track(track.id.into());
                refresh_queue_view(&window, &library.borrow(), &queue.borrow());
                return;
            }
            if let Some(audio) = &player {
                match audio.borrow_mut().play(&track.path) {
                    Ok(()) => {
                        window.set_is_playing(true);
                        window.set_playback_progress(0.0);
                    }
                    Err(error) => {
                        window.set_is_playing(false);
                        window.set_library_status(
                            format!("Не удалось воспроизвести трек: {error}").into(),
                        );
                        return;
                    }
                }
            } else {
                window.set_library_status("Аудиоустройство вывода недоступно".into());
                return;
            }
            {
                window.set_selected_track_id(track.id.into());
                window.set_selected_track_title(
                    metadata
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                window.set_selected_track_artist(
                    metadata
                        .get("artist")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                window.set_selected_track_cover(
                    metadata
                        .get("customCoverPath")
                        .or_else(|| metadata.get("coverPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(cached_cover_image)
                        .unwrap_or_default(),
                );
            }
            refresh_queue_view(&window, &model, &queue.borrow());
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_queue_remove(move |index| {
            if !queue.borrow_mut().remove_item(index as usize) {
                return;
            }
            if let Some(window) = weak.upgrade() {
                refresh_queue_view(&window, &library.borrow(), &queue.borrow());
            }
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_queue_move(move |index, offset| {
            let mut queue_state = queue.borrow_mut();
            let from = index as usize;
            let to = (from as isize + offset as isize).clamp(
                0,
                queue_state.ordered_tracks().count().saturating_sub(1) as isize,
            ) as usize;
            if !queue_state.move_item(from, to) {
                return;
            }
            drop(queue_state);
            if let Some(window) = weak.upgrade() {
                refresh_queue_view(&window, &library.borrow(), &queue.borrow());
            }
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_queue_clear(move || {
            queue.borrow_mut().clear_upcoming();
            if let Some(window) = weak.upgrade() {
                refresh_queue_view(&window, &library.borrow(), &queue.borrow());
            }
        });
    }
    {
        let queue = Rc::clone(&playback_queue);
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let asset_copy_tx = asset_copy_tx.clone();
        let weak = window.as_weak();
        window.on_save_queue_as_playlist(move |title| {
            let Some(window) = weak.upgrade() else { return };
            let model_snapshot = library.borrow();
            let tracks = queue
                .borrow()
                .ordered_tracks()
                .filter_map(|queued| {
                    model_snapshot.all().iter().find_map(|playlist| {
                        playlist
                            .get("tracks")
                            .and_then(serde_json::Value::as_array)
                            .and_then(|items| {
                                items.iter().find(|item| {
                                    item.get("id").and_then(serde_json::Value::as_str)
                                        == Some(queued.id.as_str())
                                })
                            })
                            .cloned()
                    })
                })
                .collect::<Vec<_>>();
            drop(model_snapshot);
            let mut model = library.borrow_mut();
            let source_snapshot = tracks.clone();
            let Some(playlist_id) = model.create_playlist_from_tracks(title.as_str(), tracks)
            else {
                window.set_library_status(
                    "Не удалось сохранить очередь: нет доступных треков или не задано название"
                        .into(),
                );
                return;
            };
            let destination_tracks = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut copy_jobs = Vec::new();
            for (source_track, destination_track) in
                source_snapshot.iter().zip(destination_tracks.iter())
            {
                let source_path = source_track
                    .get("localPath")
                    .and_then(serde_json::Value::as_str)
                    .map(PathBuf::from)
                    .filter(|path| storage::is_managed_file(&download_root, path));
                let Some(source_path) = source_path else {
                    continue;
                };
                let Some(destination_track_id) = destination_track
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                else {
                    continue;
                };
                copy_jobs.push(ManagedAssetCopyJob {
                    playlist_id: playlist_id.clone(),
                    track_id: destination_track_id.to_owned(),
                    source_path,
                });
            }
            if let Err(error) =
                spawn_managed_asset_copies(&asset_copy_tx, download_root.clone(), copy_jobs)
            {
                window.set_library_status(
                    format!("Не удалось запустить копирование офлайн-файлов: {error}").into(),
                );
            }
            persist(&model, &data_dir);
            let current_playlist = window.get_selected_playlist_id().to_string();
            let current_track = (
                window.get_selected_track_id(),
                window.get_selected_track_title(),
                window.get_selected_track_artist(),
                window.get_selected_track_cover(),
            );
            refresh_window(
                &window,
                &model,
                (!current_playlist.is_empty()).then_some(current_playlist.as_str()),
            );
            if current_playlist.is_empty() {
                window.set_selected_track_id(current_track.0);
                window.set_selected_track_title(current_track.1);
                window.set_selected_track_artist(current_track.2);
                window.set_selected_track_cover(current_track.3);
            }
            window.set_library_status(format!("Очередь сохранена как «{}»", title.trim()).into());
            drop(model);
        });
    }

    for (direction, is_previous) in [(-1isize, true), (1isize, false)] {
        let library = Rc::clone(&library);
        let queue = Rc::clone(&playback_queue);
        let audio_player = audio_player.clone();
        let weak = window.as_weak();
        if is_previous {
            window.on_previous_track(move || {
                navigate_local_track(&library, &queue, &audio_player, &weak, direction, false);
            });
        } else {
            window.on_next_track(move || {
                navigate_local_track(&library, &queue, &audio_player, &weak, direction, false);
            });
        }
    }
    {
        let library = Rc::clone(&library);
        let queue_for_selection = Rc::clone(&playback_queue);
        let audio_player_for_selection = audio_player.clone();
        let media_tx = provider_media_tx.clone();
        let single_cancellation = Rc::clone(&single_download_cancellation);
        let manual_cancellation_for_selection = Rc::clone(&manual_download_cancellation);
        let download_root = data_dir.join("downloads");
        let download_data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_select_track(move |track_id| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if let Some(previous) = manual_cancellation_for_selection.borrow().as_ref() {
                previous.cancel();
            }
            window.set_selected_track_download_in_progress(false);
            if let Some(previous) = single_cancellation.borrow_mut().take() {
                previous.cancel();
            }
            // A selection change is an explicit playback transition: do not
            // leave the previous local/provider source audible while the next
            // provider stream is resolving or falling back to a full download.
            if let Some(player) = &audio_player_for_selection {
                player.borrow_mut().stop();
            }
            window.set_is_playing(false);
            window.set_playback_progress(0.0);
            let playlist_id = window.get_selected_playlist_id().to_string();
            let mut model = library.borrow_mut();
            let track = model
                .all()
                .iter()
                .find(|p| {
                    p.get("id").and_then(serde_json::Value::as_str) == Some(playlist_id.as_str())
                })
                .and_then(|p| p.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|t| {
                        t.get("id").and_then(serde_json::Value::as_str) == Some(track_id.as_str())
                    })
                })
                .cloned();
            if let Some(mut track) = track {
                // A previous process may have finalized the file but exited before
                // persisting localPath. Recover it before making another provider call.
                if matches!(
                    track.get("source").and_then(serde_json::Value::as_str),
                    Some("vk" | "yandex")
                ) && !track
                    .get("localPath")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|path| Path::new(path).is_file())
                {
                    if let Ok(Some(path)) = playlist_player_native::download::recover_download_path(
                        &download_root,
                        &playlist_id,
                        track_id.as_str(),
                    ) {
                        let path_text = path.to_string_lossy().to_string();
                        if model.set_downloaded_path(
                            &playlist_id,
                            track_id.as_str(),
                            &path_text,
                            None,
                        ) {
                            persist(&model, &download_data_dir);
                            track["localPath"] = json!(path_text);
                        }
                    }
                }
                let mut queue = queue_for_selection.borrow_mut();
                if queue.select(track_id.as_str()).is_none() {
                    // Provider tracks enter the queue when their offline cache
                    // becomes available; local tracks already in the queue only
                    // move the selection and must retain the current shuffle order.
                    rebuild_playback_queue(
                        &mut queue,
                        &model,
                        &playlist_id,
                        Some(track_id.as_str()),
                    );
                }
                refresh_queue_view(&window, &model, &queue);
                if let Some(path) = track
                    .get("localPath")
                    .and_then(serde_json::Value::as_str)
                    .filter(|path| Path::new(path).is_file())
                {
                    if let Some(player) = &audio_player_for_selection {
                        match player.borrow_mut().play(path) {
                            Ok(()) => window.set_is_playing(true),
                            Err(error) => {
                                window.set_is_playing(false);
                                window.set_library_status(
                                    format!("Не удалось воспроизвести трек: {}", error).into(),
                                );
                                tracing::warn!(%error, path, "local playback failed");
                            }
                        }
                    } else {
                        window.set_library_status("Аудиоустройство вывода недоступно".into());
                    }
                } else if matches!(
                    track.get("source").and_then(serde_json::Value::as_str),
                    Some("vk" | "yandex")
                ) {
                    if track
                        .get("localPath")
                        .and_then(serde_json::Value::as_str)
                        .is_some()
                    {
                        window.set_library_status(
                            "Локальная копия не найдена; загружаем трек заново…".into(),
                        );
                    }
                    let track_snapshot = track.clone();
                    let playlist_snapshot = playlist_id.clone();
                    let track_snapshot_id = track_id.to_string();
                    let tx = media_tx.clone();
                    let root = download_root.clone();
                    let cancellation =
                        playlist_player_native::download::DownloadCancellation::default();
                    *single_cancellation.borrow_mut() = Some(cancellation.clone());
                    let worker_cancellation = cancellation.clone();
                    window.set_is_playing(false);
                    window.set_library_status(
                        "Подготавливаем поток и одновременно сохраняем offline-копию…".into(),
                    );
                    let spawn_result = std::thread::Builder::new()
                        .name("provider-track-playback".into())
                        .spawn(move || {
                            let mut resolver = playlist_player_native::provider_media::ProviderResolver::new();
                            match playlist_player_native::provider_stream::ProviderStreamSession::start(
                                &mut resolver,
                                &track_snapshot,
                                &root,
                                &playlist_snapshot,
                                &track_snapshot_id,
                                worker_cancellation.clone(),
                                {
                                    let progress_tx = tx.clone();
                                    let progress_playlist = playlist_snapshot.clone();
                                    let progress_track = track_snapshot_id.clone();
                                    move |downloaded_bytes, total_bytes| {
                                        let _ = progress_tx.send(ProviderMediaEvent::SingleProgress {
                                            playlist_id: progress_playlist.clone(),
                                            track_id: progress_track.clone(),
                                            downloaded_bytes,
                                            total_bytes,
                                        });
                                    }
                                },
                            ) {
                                Ok(session) => {
                                    let _ = tx.send(ProviderMediaEvent::StreamingReady {
                                        playlist_id: playlist_snapshot.clone(),
                                        track_id: track_snapshot_id.clone(),
                                        result: Ok(session.source),
                                    });
                                    let cached = session.completion.recv()
                                        .unwrap_or_else(|_| Err("Поток завершился без результата загрузки".into()))
                                        .map(|downloaded| downloaded.path);
                                    let _ = tx.send(ProviderMediaEvent::StreamCached {
                                        playlist_id: playlist_snapshot,
                                        track_id: track_snapshot_id,
                                        result: cached,
                                    });
                                }
                                Err(stream_error) => {
                                    if worker_cancellation.is_cancelled() {
                                        return;
                                    }
                                    tracing::debug!(error = %stream_error, "direct stream unavailable; using complete-download fallback");
                                    let progress_tx = tx.clone();
                                    let progress_playlist = playlist_snapshot.clone();
                                    let progress_track = track_snapshot_id.clone();
                                    let result = playlist_player_native::provider_media::download_track_with_progress(
                                        &track_snapshot,
                                        &root,
                                        &playlist_snapshot,
                                        &track_snapshot_id,
                                        &worker_cancellation,
                                        move |downloaded_bytes, total_bytes| {
                                            let _ = progress_tx.send(ProviderMediaEvent::SingleProgress {
                                                playlist_id: progress_playlist.clone(),
                                                track_id: progress_track.clone(),
                                                downloaded_bytes,
                                                total_bytes,
                                            });
                                        },
                                    )
                                    .map(|downloaded| downloaded.path)
                                    .map_err(|error| format!("{error:#}"));
                                    let _ = tx.send(ProviderMediaEvent::Single {
                                        playlist_id: playlist_snapshot,
                                        track_id: track_snapshot_id,
                                        result,
                                    });
                                }
                            }
                        });
                    if let Err(error) = spawn_result {
                        window.set_library_status(
                            format!("Не удалось запустить загрузку: {error}").into(),
                        );
                    }
                } else {
                    window.set_library_status(
                        "Для воспроизведения этого трека сначала импортируйте аудиофайл".into(),
                    );
                }
                window.set_selected_track_id(track_id.clone());
                window.set_selected_track_title(
                    track
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                window.set_selected_track_artist(
                    track
                        .get("artist")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .into(),
                );
                let provider_downloadable = matches!(
                    track.get("source").and_then(serde_json::Value::as_str),
                    Some("vk" | "yandex")
                );
                window.set_selected_track_downloadable(provider_downloadable);
                window.set_selected_track_is_offline(
                    provider_downloadable
                        && track
                            .get("localPath")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|path| Path::new(path).is_file()),
                );
                window.set_selected_track_has_custom_cover(
                    track
                        .get("customCoverPath")
                        .and_then(serde_json::Value::as_str)
                        .is_some(),
                );
                window.set_selected_track_cover(
                    track
                        .get("customCoverPath")
                        .or_else(|| track.get("coverPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(cached_cover_image)
                        .unwrap_or_default(),
                );
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_update_track(move |playlist_id, track_id, title, artist| {
            let mut model = library.borrow_mut();
            if model.update_track(
                playlist_id.as_str(),
                track_id.as_str(),
                title.as_str(),
                artist.as_str(),
            ) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(playlist_id.as_str()));
                    window.set_selected_track_id(track_id);
                    window.set_selected_track_title(title.trim().into());
                    window.set_selected_track_artist(artist.trim().into());
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let covers_dir = data_dir.join("covers");
        let weak = window.as_weak();
        window.on_pick_playlist_cover(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let Some(source) = rfd::FileDialog::new()
                .add_filter("Изображения", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file()
            else {
                return;
            };
            match playlist_player_native::media::import_cover(&source, &covers_dir) {
                Ok(path) => {
                    let mut model = library.borrow_mut();
                    let old_cover = model
                        .all()
                        .iter()
                        .find(|playlist| {
                            playlist.get("id").and_then(serde_json::Value::as_str)
                                == Some(playlist_id.as_str())
                        })
                        .and_then(|playlist| playlist.get("customCover"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned);
                    if model.set_playlist_cover(&playlist_id, &path) {
                        if let Some(old_cover) = old_cover {
                            cleanup_unreferenced_assets(&model, &data_dir, &[old_cover]);
                        }
                        persist(&model, &data_dir);
                        refresh_window(&window, &model, Some(&playlist_id));
                        window.set_library_status("Обложка плейлиста обновлена".into());
                    }
                }
                Err(error) => window
                    .set_library_status(format!("Не удалось установить обложку: {error:#}").into()),
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_reset_playlist_cover(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let mut model = library.borrow_mut();
            let old_cover = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("customCover"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            if model.reset_playlist_cover(&playlist_id) {
                if let Some(path) = old_cover {
                    cleanup_unreferenced_assets(&model, &data_dir, &[path]);
                }
                persist(&model, &data_dir);
                refresh_window(&window, &model, Some(&playlist_id));
                window.set_library_status("Пользовательская обложка плейлиста сброшена".into());
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let covers_dir = data_dir.join("covers");
        let weak = window.as_weak();
        window.on_pick_track_cover(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            if playlist_id.is_empty() || track_id.is_empty() {
                return;
            }
            let Some(source) = rfd::FileDialog::new()
                .add_filter("Изображения", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file()
            else {
                return;
            };
            match playlist_player_native::media::import_cover(&source, &covers_dir) {
                Ok(path) => {
                    let mut model = library.borrow_mut();
                    let old_cover = model
                        .all()
                        .iter()
                        .find(|playlist| {
                            playlist.get("id").and_then(serde_json::Value::as_str)
                                == Some(playlist_id.as_str())
                        })
                        .and_then(|playlist| playlist.get("tracks"))
                        .and_then(serde_json::Value::as_array)
                        .and_then(|tracks| {
                            tracks.iter().find(|track| {
                                track.get("id").and_then(serde_json::Value::as_str)
                                    == Some(track_id.as_str())
                            })
                        })
                        .and_then(|track| track.get("customCoverPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned);
                    if model.set_track_cover(&playlist_id, &track_id, &path) {
                        if let Some(old_cover) = old_cover {
                            cleanup_unreferenced_assets(&model, &data_dir, &[old_cover]);
                        }
                        persist(&model, &data_dir);
                        refresh_window(&window, &model, Some(&playlist_id));
                        window.set_selected_track_id(track_id.into());
                        window.set_library_status("Обложка трека обновлена".into());
                    }
                }
                Err(error) => window.set_library_status(
                    format!("Не удалось установить обложку трека: {error:#}").into(),
                ),
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_reset_track_cover(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            let mut model = library.borrow_mut();
            let old_cover = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .and_then(|track| track.get("customCoverPath"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            if model.reset_track_cover(&playlist_id, &track_id) {
                if let Some(path) = old_cover {
                    cleanup_unreferenced_assets(&model, &data_dir, &[path]);
                }
                persist(&model, &data_dir);
                refresh_window(&window, &model, Some(&playlist_id));
                window.set_selected_track_id(track_id.into());
                window.set_library_status("Пользовательская обложка трека сброшена".into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_fill_provider_link_from_clipboard(move || {
            if let Some(window) = weak.upgrade() {
                window.set_provider_link_url(read_clipboard_text().unwrap_or_default().into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_open_vk_link_dialog(move || {
            let Some(window) = weak.upgrade() else { return };
            if window.get_selected_track_id().is_empty()
                || window.get_selected_playlist_id().is_empty()
            {
                window.set_library_status("Сначала выберите трек в плейлисте".into());
                return;
            }
            let clipboard = read_clipboard_text().unwrap_or_default();
            let initial = match providers::ProviderLink::parse(&clipboard) {
                Ok(providers::ProviderLink::VkTrack { .. }) => clipboard,
                Err(_) if providers::is_vk_short_link(&clipboard) => clipboard,
                _ => String::new(),
            };
            window.set_vk_link_url(initial.into());
            window.set_vk_link_dialog_open(true);
        });
    }
    {
        let weak = window.as_weak();
        let tx = provider_media_tx.clone();
        window.on_submit_vk_track_link(move |input| {
            let Some(window) = weak.upgrade() else { return };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            let link = input.to_string();
            if playlist_id.is_empty() || track_id.is_empty() {
                window.set_library_status("Сначала выберите трек в плейлисте".into());
                window.set_vk_link_dialog_open(false);
                return;
            }
            match providers::ProviderLink::parse(&link) {
                Ok(providers::ProviderLink::VkTrack { .. }) => {}
                Err(_) if providers::is_vk_short_link(&link) => {}
                Ok(_) => {
                    window.set_library_status("Нужна ссылка на отдельный аудиотрек VK".into());
                    return;
                }
                Err(error) => {
                    window.set_library_status(error.into());
                    return;
                }
            }
            window.set_vk_link_dialog_open(false);
            window.set_library_status("Получаем метаданные трека VK…".into());
            let tx = tx.clone();
            let spawn = std::thread::Builder::new()
                .name("vk-track-link-import".into())
                .spawn(move || {
                    let result = providers::import_link(&link)
                        .and_then(|(_, tracks)| {
                            tracks
                                .into_iter()
                                .next()
                                .context("VK не вернул метаданные трека")
                        })
                        .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(ProviderMediaEvent::VkTrackImported {
                        playlist_id,
                        track_id,
                        result,
                    });
                });
            if let Err(error) = spawn {
                window
                    .set_library_status(format!("Не удалось запустить импорт VK: {error}").into());
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_open_track_transfer(move |move_track| {
            if let Some(window) = weak.upgrade() {
                window.set_track_transfer_move(move_track);
                window.set_track_transfer_open(true);
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let asset_copy_tx = asset_copy_tx.clone();
        let playback_queue = Rc::clone(&playback_queue);
        let selected = Rc::clone(&selected_track_ids);
        let weak = window.as_weak();
        window.on_transfer_track(move |destination_playlist_id, move_track| {
            let Some(window) = weak.upgrade() else { return };
            let source_playlist_id = window.get_selected_playlist_id().to_string();
            let single_id = window.get_selected_track_id().to_string();
            let ids = {
                let selected = selected.borrow();
                if selected.is_empty() { vec![single_id] } else { selected.clone() }
            };
            let destination_playlist_id = destination_playlist_id.to_string();
            if ids.is_empty() { return; }
            let current_id = playback_queue.borrow().current().map(|track| track.id.clone());
            if move_track && ids.iter().any(|id| {
                current_id.as_deref() == Some(id.as_str())
            }) {
                window.set_library_status("Остановите текущий трек перед его перемещением".into());
                return;
            }
            let mut model = library.borrow_mut();
            let selected_set = ids.iter().cloned().collect::<std::collections::HashSet<_>>();
            let ordered_ids = model.all().iter()
                .find(|playlist| playlist.get("id").and_then(serde_json::Value::as_str) == Some(source_playlist_id.as_str()))
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .map(|tracks| tracks.iter().filter_map(|track| {
                    let id = track.get("id").and_then(serde_json::Value::as_str)?;
                    selected_set.contains(id).then(|| id.to_owned())
                }).collect::<Vec<_>>())
                .unwrap_or_default();
            let mut transferred = 0usize;
            let mut asset_paths = Vec::new();
            let mut copy_jobs = Vec::new();
            let mut copy_warnings = 0usize;
            for track_id in ordered_ids.iter().rev() {
                let source_track = model.all().iter()
                    .find(|playlist| playlist.get("id").and_then(serde_json::Value::as_str) == Some(source_playlist_id.as_str()))
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str) == Some(track_id.as_str())
                    }))
                    .cloned();
                let Some(source_track) = source_track else { continue };
                asset_paths.extend(track_asset_paths(&source_track));
                let source_offline = source_track.get("localPath")
                    .and_then(serde_json::Value::as_str)
                    .map(PathBuf::from)
                    .filter(|path| storage::is_managed_file(&download_root, path));
                let source_vk_id = source_track.get("vkAudioId").and_then(serde_json::Value::as_str);
                let source_yandex_id = source_track.get("ymId").and_then(serde_json::Value::as_str);
                let source_local_path = source_track.get("localPath").and_then(serde_json::Value::as_str);
                let duplicate_has_valid_local_file = model.all().iter()
                    .find(|playlist| playlist.get("id").and_then(serde_json::Value::as_str) == Some(destination_playlist_id.as_str()))
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| tracks.iter().find(|existing| {
                        let same_provider = if let Some(id) = source_vk_id {
                            existing.get("vkAudioId").and_then(serde_json::Value::as_str) == Some(id)
                        } else if let Some(id) = source_yandex_id {
                            existing.get("ymId").and_then(serde_json::Value::as_str) == Some(id)
                        } else {
                            false
                        };
                        same_provider || source_local_path.is_some_and(|path| {
                            existing.get("localPath").and_then(serde_json::Value::as_str) == Some(path)
                        })
                    }))
                    .and_then(|existing| existing.get("localPath"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|path| Path::new(path).is_file());
                if let Some(new_id) = model.transfer_track(
                    &source_playlist_id,
                    track_id,
                    &destination_playlist_id,
                    move_track,
                ) {
                    if let Some(source_path) = source_offline.filter(|_| !duplicate_has_valid_local_file) {
                        // Keep the source file referenced until the background copy
                        // completes; if spawning/copying fails, playback still works.
                        model.set_track_downloaded_path(
                            &destination_playlist_id,
                            &new_id,
                            &source_path.to_string_lossy(),
                        );
                        copy_jobs.push(ManagedAssetCopyJob {
                            playlist_id: destination_playlist_id.clone(),
                            track_id: new_id.clone(),
                            source_path,
                        });
                    }
                    if move_track {
                        playback_queue.borrow_mut().remove_track(track_id);
                    }
                    transferred += 1;
                }
            }
            let copy_job_count = copy_jobs.len();
            if let Err(error) = spawn_managed_asset_copies(&asset_copy_tx, download_root.clone(), copy_jobs) {
                tracing::warn!(%error, "could not start bulk transferred playlist asset copies");
                copy_warnings += copy_job_count;
            }
            cleanup_unreferenced_assets(&model, &data_dir, &asset_paths);
            if transferred == 0 {
                window.set_library_status(
                    "Выбранные треки уже есть в целевом плейлисте или перенос невозможен".into(),
                );
                return;
            }
            persist(&model, &data_dir);
            selected.borrow_mut().clear();
            refresh_window(&window, &model, Some(&source_playlist_id));
            window.set_selected_track_count(0);
            window.set_library_status(if copy_warnings > 0 {
                format!("{} треков обработано; для {copy_warnings} не удалось скопировать офлайн-файл, сохранена исходная ссылка", transferred)
            } else if move_track {
                format!("Перемещено треков: {transferred}")
            } else {
                format!("Скопировано треков: {transferred}")
            }.into());
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let weak = window.as_weak();
        let notification_timer_for_remove = Rc::clone(&notification_timer);
        window.on_remove_playlist_downloads(move |playlist_id| {
            let playlist_id = playlist_id.to_string();
            let Some(window) = weak.upgrade() else {
                return;
            };
            let mut model = library.borrow_mut();
            let candidates = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .map(|tracks| {
                    tracks
                        .iter()
                        .filter(|track| {
                            matches!(
                                track.get("source").and_then(serde_json::Value::as_str),
                                Some("vk" | "yandex")
                            )
                        })
                        .filter_map(|track| {
                            let track_id = track.get("id")?.as_str()?.to_owned();
                            let path = track.get("localPath")?.as_str()?.to_owned();
                            playlist_player_native::storage::is_managed_file(
                                &download_root,
                                Path::new(&path),
                            )
                            .then_some((track_id, path))
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if candidates.is_empty() {
                window.set_library_status("В этом плейлисте нет управляемых офлайн-копий".into());
                return;
            }
            let mut track_ids_by_path = std::collections::HashMap::<String, Vec<String>>::new();
            let mut cleared = 0;
            for (track_id, path) in &candidates {
                if model.clear_downloaded_path(&playlist_id, track_id) {
                    cleared += 1;
                    track_ids_by_path
                        .entry(path.clone())
                        .or_default()
                        .push(track_id.clone());
                }
            }
            let mut removed = 0;
            let mut cleanup_errors = Vec::new();
            for (path, track_ids) in track_ids_by_path {
                if model.path_is_referenced(&path) {
                    continue;
                }
                match storage::remove_managed_file(&download_root, Path::new(&path)) {
                    Ok(true) => removed += 1,
                    Ok(false) => {}
                    Err(error) => {
                        // Restore every track that shared this cache file. A
                        // failed deletion must not leave some entries offline
                        // and others falsely marked as uncached.
                        for track_id in track_ids {
                            let _ = model.set_downloaded_path(&playlist_id, &track_id, &path, None);
                        }
                        cleanup_errors.push(format!("{error:#}"));
                    }
                }
            }
            persist(&model, &data_dir);
            refresh_window(&window, &model, Some(&playlist_id));
            if cleanup_errors.is_empty() {
                window.set_library_status(
                    format!("Офлайн-копии удалены: файлов {removed}, треков обновлено {cleared}")
                        .into(),
                );
                show_notification(
                    &window,
                    &notification_timer_for_remove,
                    "Офлайн-копии удалены",
                    &format!("Файлов {removed} · треков обновлено {cleared}"),
                    0,
                );
            } else {
                window.set_library_status(
                    format!(
                        "Удалено файлов: {removed}. Ошибки очистки: {}",
                        cleanup_errors.join("; ")
                    )
                    .into(),
                );
                show_notification(
                    &window,
                    &notification_timer_for_remove,
                    "Ошибка очистки",
                    &format!(
                        "Удалено файлов: {removed} · ошибок: {}",
                        cleanup_errors.len()
                    ),
                    2,
                );
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_auto_match_from_library(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let mut model = library.borrow_mut();
            let matched = model.auto_match_from_library(&playlist_id);
            if matched > 0 {
                persist(&model, &data_dir);
                refresh_window(&window, &model, Some(&playlist_id));
                window.set_library_status(
                    format!("Автоматически восстановлено локальных треков: {matched}").into(),
                );
            } else {
                window.set_library_status(
                    "Однозначных совпадений в других плейлистах не найдено".into(),
                );
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        window.on_open_selected_track_source(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            let track = {
                let model = library.borrow();
                model
                    .all()
                    .iter()
                    .find(|playlist| {
                        playlist.get("id").and_then(serde_json::Value::as_str)
                            == Some(playlist_id.as_str())
                    })
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .and_then(|tracks| {
                        tracks.iter().find(|track| {
                            track.get("id").and_then(serde_json::Value::as_str)
                                == Some(track_id.as_str())
                        })
                    })
                    .cloned()
            };
            let source = track.as_ref().and_then(|track| {
                match track.get("source").and_then(serde_json::Value::as_str)? {
                    "vk" => track
                        .get("vkAudioId")
                        .and_then(serde_json::Value::as_str)
                        .map(|id| format!("https://vk.com/audio{id}")),
                    "yandex" => track
                        .get("ymId")
                        .and_then(serde_json::Value::as_str)
                        .map(|id| format!("https://music.yandex.ru/track/{id}")),
                    "spotify" => track
                        .get("spotifyID")
                        .and_then(serde_json::Value::as_str)
                        .map(|id| format!("https://open.spotify.com/track/{id}")),
                    _ => None,
                }
            });
            let Some(source) = source else {
                window
                    .set_library_status("У выбранного трека нет внешней ссылки на источник".into());
                return;
            };
            match open_external_url(&source) {
                Ok(()) => window.set_library_status("Ссылка источника открыта в браузере".into()),
                Err(error) => window
                    .set_library_status(format!("Не удалось открыть источник: {error:#}").into()),
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let download_root = data_dir.join("downloads");
        let cancellation = Rc::clone(&manual_download_cancellation);
        let tx = provider_media_tx.clone();
        let weak = window.as_weak();
        window.on_download_selected_track(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            if playlist_id.is_empty() || track_id.is_empty() || cancellation.borrow().is_some() {
                return;
            }
            let track = library
                .borrow()
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .cloned();
            let Some(track) = track else {
                return;
            };
            if !matches!(
                track.get("source").and_then(serde_json::Value::as_str),
                Some("vk" | "yandex")
            ) {
                window.set_library_status(
                    "Офлайн-загрузка доступна для треков VK и Яндекс Музыки".into(),
                );
                return;
            }
            if track
                .get("localPath")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|path| Path::new(path).is_file())
            {
                window.set_library_status("Трек уже доступен офлайн".into());
                return;
            }
            let token = playlist_player_native::download::DownloadCancellation::default();
            *cancellation.borrow_mut() = Some(token.clone());
            window.set_selected_track_download_in_progress(true);
            window.set_library_status("Скачиваем трек для офлайн-прослушивания…".into());
            let tx = tx.clone();
            let playlist_snapshot = playlist_id.clone();
            let track_snapshot = track_id.clone();
            let root = download_root.clone();
            let spawn_result = std::thread::Builder::new()
                .name("single-track-offline-download".to_owned())
                .spawn(move || {
                    let result = playlist_player_native::provider_media::download_track(
                        &track,
                        &root,
                        &playlist_snapshot,
                        &track_snapshot,
                        &token,
                    )
                    .map(|downloaded| downloaded.path)
                    .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(ProviderMediaEvent::TrackDownloaded {
                        playlist_id: playlist_snapshot,
                        track_id: track_snapshot,
                        result,
                    });
                });
            if let Err(error) = spawn_result {
                *cancellation.borrow_mut() = None;
                window.set_selected_track_download_in_progress(false);
                window.set_library_status(
                    format!("Не удалось запустить офлайн-загрузку: {error}").into(),
                );
            }
        });
    }
    {
        let cancellation = Rc::clone(&manual_download_cancellation);
        let weak = window.as_weak();
        window.on_cancel_selected_track_download(move || {
            if let Some(token) = cancellation.borrow().as_ref() {
                token.cancel();
                if let Some(window) = weak.upgrade() {
                    window.set_library_status("Отменяем загрузку трека…".into());
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let weak = window.as_weak();
        window.on_remove_selected_track_download(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            let local_path = library
                .borrow()
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .filter(|track| {
                    matches!(
                        track.get("source").and_then(serde_json::Value::as_str),
                        Some("vk" | "yandex")
                    )
                })
                .and_then(|track| track.get("localPath"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let Some(local_path) = local_path else {
                return;
            };
            let mut model = library.borrow_mut();
            if !model.clear_downloaded_path(&playlist_id, &track_id) {
                return;
            }
            if !model.local_path_is_referenced(&local_path) && Path::new(&local_path).exists() {
                if let Err(error) = playlist_player_native::download::remove_managed_download(
                    &download_root,
                    &playlist_id,
                    &track_id,
                    Path::new(&local_path),
                ) {
                    let _ = model.set_downloaded_path(&playlist_id, &track_id, &local_path, None);
                    window.set_library_status(
                        format!("Не удалось удалить офлайн-файл: {error:#}").into(),
                    );
                    return;
                }
            }
            persist(&model, &data_dir);
            refresh_window(&window, &model, Some(&playlist_id));
            window.set_selected_track_id(track_id.into());
            window.set_library_status("Офлайн-копия удалена; потоковый источник сохранён".into());
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let covers_dir = data_dir.join("covers");
        let weak = window.as_weak();
        window.on_relink_selected_track(move || {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let playlist_id = window.get_selected_playlist_id().to_string();
            let track_id = window.get_selected_track_id().to_string();
            if playlist_id.is_empty() || track_id.is_empty() {
                window.set_library_status("Сначала выберите трек в плейлисте".into());
                return;
            }
            let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Аудиофайлы",
                    &[
                        "mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "alac", "ogg", "opus",
                    ],
                )
                .pick_file()
            else {
                return;
            };
            match playlist_player_native::media::read_metadata(&path, &covers_dir) {
                Ok(metadata) => {
                    let mut model = library.borrow_mut();
                    if !model.relink_local_file(
                        &playlist_id,
                        &track_id,
                        &metadata.path,
                        metadata.cover_path.as_deref(),
                    ) {
                        window.set_library_status(
                            "Трек больше не найден в выбранном плейлисте".into(),
                        );
                        return;
                    }
                    persist(&model, &data_dir);
                    let cover = model
                        .all()
                        .iter()
                        .find(|playlist| {
                            playlist.get("id").and_then(serde_json::Value::as_str)
                                == Some(playlist_id.as_str())
                        })
                        .and_then(|playlist| playlist.get("tracks"))
                        .and_then(serde_json::Value::as_array)
                        .and_then(|tracks| {
                            tracks.iter().find(|track| {
                                track.get("id").and_then(serde_json::Value::as_str)
                                    == Some(track_id.as_str())
                            })
                        })
                        .and_then(|track| {
                            track
                                .get("customCoverPath")
                                .or_else(|| track.get("coverPath"))
                        })
                        .and_then(serde_json::Value::as_str)
                        .map(cached_cover_image)
                        .unwrap_or_default();
                    refresh_window(&window, &model, Some(&playlist_id));
                    window.set_selected_track_cover(cover);
                    window.set_library_status(
                        format!(
                            "Файл привязан: {}",
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or("аудиофайл")
                        )
                        .into(),
                    );
                }
                Err(error) => {
                    window.set_library_status(
                        format!("Не удалось привязать аудиофайл: {error:#}").into(),
                    );
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let weak = window.as_weak();
        let data_dir = data_dir.clone();
        let covers_dir = data_dir.join("covers");
        window.on_check_local_files(move || {
            let Some(window) = weak.upgrade() else { return };
            let report = library.borrow().local_file_report();
            if report.tracked == 0 || report.missing == 0 {
                let message = if report.tracked == 0 {
                    "В библиотеке нет привязанных локальных файлов".to_owned()
                } else {
                    format!(
                        "Локальные файлы в порядке: {} · повторные ссылки: {}",
                        report.tracked, report.duplicate_references
                    )
                };
                window.set_library_status(message.into());
                return;
            }

            let Some(folder) = rfd::FileDialog::new().set_title("Папка с восстановленными аудиофайлами").pick_folder() else {
                window.set_library_status(
                    format!("Отсутствуют файлы: {} · восстановление отменено", report.missing).into()
                );
                return;
            };
            let groups = match playlist_player_native::media::scan_folder(&folder) {
                Ok(groups) => groups,
                Err(error) => {
                    window.set_library_status(format!("Не удалось просканировать папку: {error:#}").into());
                    return;
                }
            };
            let mut candidates = Vec::new();
            let mut scan_errors = 0usize;
            for path in groups.into_iter().flat_map(|group| group.files) {
                match playlist_player_native::media::read_metadata(&path, &covers_dir) {
                    Ok(meta) => candidates.push(playlist_player_native::library::LocalTrackCandidate {
                        title: meta.title,
                        artist: meta.artist,
                        duration: meta.duration,
                        path: meta.path,
                        cover_path: meta.cover_path,
                    }),
                    Err(error) => {
                        scan_errors += 1;
                        tracing::debug!(path = %path.display(), %error, "skipping unreadable recovery candidate");
                    }
                }
            }
            let mut model = library.borrow_mut();
            let repaired = model.relink_missing_local_files(&candidates);
            let remaining = model.local_file_report().missing;
            if repaired > 0 {
                persist(&model, &data_dir);
                refresh_window(&window, &model, None);
            }
            window.set_library_status(
                format!(
                    "Восстановлено: {} · осталось отсутствующих: {} · неоднозначные совпадения пропущены · ошибок чтения: {}",
                    repaired, remaining, scan_errors
                ).into()
            );
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let download_root = data_dir.join("downloads");
        let asset_copy_tx = asset_copy_tx.clone();
        let weak = window.as_weak();
        window.on_toggle_favorite(move |track_id| {
            let selected = weak
                .upgrade()
                .map(|w| w.get_selected_playlist_id().to_string())
                .unwrap_or_default();
            let mut model = library.borrow_mut();
            let source_track = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(selected.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .cloned();
            let assets = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(selected.as_str())
                })
                .and_then(|playlist| playlist.get("tracks"))
                .and_then(serde_json::Value::as_array)
                .and_then(|tracks| {
                    tracks.iter().find(|track| {
                        track.get("id").and_then(serde_json::Value::as_str)
                            == Some(track_id.as_str())
                    })
                })
                .map(track_asset_paths)
                .unwrap_or_default();
            if let Some(added) = model.toggle_favorite(&selected, track_id.as_str()) {
                if added {
                    let source_path = source_track
                        .as_ref()
                        .and_then(|track| track.get("localPath"))
                        .and_then(serde_json::Value::as_str)
                        .map(PathBuf::from)
                        .filter(|path| storage::is_managed_file(&download_root, path));
                    let favorite_track_id = model
                        .all()
                        .iter()
                        .find(|playlist| {
                            playlist.get("id").and_then(serde_json::Value::as_str)
                                == Some(FAVORITES_ID)
                        })
                        .and_then(|playlist| playlist.get("tracks"))
                        .and_then(serde_json::Value::as_array)
                        .and_then(|tracks| tracks.first())
                        .and_then(|track| track.get("id"))
                        .and_then(serde_json::Value::as_str);
                    if let (Some(source_path), Some(favorite_track_id)) =
                        (source_path, favorite_track_id)
                    {
                        if let Err(error) = spawn_managed_asset_copy(
                            &asset_copy_tx,
                            download_root.clone(),
                            source_path,
                            FAVORITES_ID.to_owned(),
                            favorite_track_id.to_owned(),
                        ) {
                            tracing::warn!(%error, "could not start favorite offline asset copy");
                        }
                    }
                } else {
                    cleanup_unreferenced_assets(&model, &data_dir, &assets);
                }
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(&selected));
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_move_track(move |track_id, offset| {
            let selected = weak
                .upgrade()
                .map(|w| w.get_selected_playlist_id().to_string())
                .unwrap_or_default();
            let mut model = library.borrow_mut();
            if model.move_track(&selected, track_id.as_str(), offset) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(&selected));
                }
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_sort_tracks(move |mode| {
            let selected = weak
                .upgrade()
                .map(|w| w.get_selected_playlist_id().to_string())
                .unwrap_or_default();
            let mut model = library.borrow_mut();
            if model.sort_tracks(&selected, mode.as_str()) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(&selected));
                }
            }
        });
    }

    let back_window = window.as_weak();
    let back_library = Rc::clone(&library);
    window.on_back_to_library(move || {
        if let Some(window) = back_window.upgrade() {
            let model = back_library.borrow();
            refresh_window(&window, &model, None);
        }
    });

    // Download every imported VK/Yandex item in the selected playlist. Work is
    // sequential to avoid provider throttling; completed files are committed even
    // when the user cancels the remaining queue.
    {
        let library = Rc::clone(&library);
        let cancellation_slot = Rc::clone(&playlist_download_cancellation);
        let tx = provider_media_tx.clone();
        let retry_ids = Rc::clone(&failed_download_retry_ids);
        let download_data_dir = data_dir.clone();
        let root = download_data_dir.join("downloads");
        let weak = window.as_weak();
        window.on_download_playlist(move || {
            let requested_retry = retry_ids.borrow_mut().take();
            if cancellation_slot.borrow().is_some() {
                return;
            }
            let Some(window) = weak.upgrade() else { return };
            let playlist_id = window.get_selected_playlist_id().to_string();
            if playlist_id.is_empty() {
                window.set_library_status("Сначала откройте плейлист".into());
                return;
            }
            window.set_failed_downloads(ModelRc::new(VecModel::from(
                Vec::<DownloadFailureInfo>::new(),
            )));
            // Reconcile the managed cache before starting network work. This closes
            // the small crash window between finalizing an audio file and persisting
            // its localPath in library.json.
            let mut recovered = 0usize;
            let mut recovered_track_ids = Vec::new();
            let tracks = {
                let mut model = library.borrow_mut();
                let candidates = model
                    .all()
                    .iter()
                    .find(|playlist| {
                        playlist.get("id").and_then(serde_json::Value::as_str)
                            == Some(playlist_id.as_str())
                    })
                    .and_then(|playlist| playlist.get("tracks"))
                    .and_then(serde_json::Value::as_array)
                    .map(|tracks| {
                        tracks
                            .iter()
                            .filter(|track| {
                                matches!(
                                    track.get("source").and_then(serde_json::Value::as_str),
                                    Some("vk" | "yandex")
                                )
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();

                let mut pending = Vec::new();
                let mut changed = false;
                for track in candidates {
                    let Some(track_id) = track.get("id").and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    let existing = track
                        .get("localPath")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|path| Path::new(path).is_file());
                    if existing {
                        continue;
                    }
                    match playlist_player_native::download::recover_download_path(
                        &root,
                        &playlist_id,
                        track_id,
                    ) {
                        Ok(Some(path)) => {
                            if model.set_downloaded_path(
                                &playlist_id,
                                track_id,
                                &path.to_string_lossy(),
                                None,
                            ) {
                                recovered += 1;
                                recovered_track_ids.push(track_id.to_owned());
                                changed = true;
                            } else {
                                pending.push(track);
                            }
                        }
                        Ok(None) | Err(_) => pending.push(track),
                    }
                }
                if changed {
                    persist(&model, &download_data_dir);
                }
                pending
            };
            let tracks = if let Some(requested) = requested_retry {
                tracks
                    .into_iter()
                    .filter(|track| {
                        track
                            .get("id")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|id| requested.contains(id))
                    })
                    .collect::<Vec<_>>()
            } else {
                tracks
            };
            if tracks.is_empty() {
                let status = if recovered > 0 {
                    format!("Восстановлено из кэша {recovered} треков; новых загрузок не требуется")
                } else {
                    "В плейлисте нет онлайн-треков, требующих загрузки".to_owned()
                };
                window.set_library_status(status.into());
                if recovered > 0 {
                    let model = library.borrow();
                    refresh_window(&window, &model, Some(&playlist_id));
                }
                return;
            }
            if recovered > 0 {
                window.set_library_status(
                    format!(
                        "Восстановлено из кэша {recovered} треков; загружаем ещё {}…",
                        tracks.len()
                    )
                    .into(),
                );
            }
            let cancellation = playlist_player_native::download::DownloadCancellation::default();
            *cancellation_slot.borrow_mut() = Some(cancellation.clone());
            window.set_playlist_download_in_progress(true);
            let initial_total = recovered + tracks.len();
            window.set_playlist_download_progress(if initial_total == 0 {
                0.0
            } else {
                recovered as f32 / initial_total as f32
            });
            window
                .set_library_status(format!("Подготовка загрузки {} треков…", tracks.len()).into());
            let tx = tx.clone();
            let root = root.clone();
            let playlist_snapshot = playlist_id.clone();
            let recovered_offset = recovered;
            let recovered_track_ids_for_worker = recovered_track_ids.clone();
            let spawn_result = std::thread::Builder::new()
                .name("provider-playlist-download".into())
                .spawn(move || {
                    let report = match playlist_player_native::download::http_client() {
                        Ok(client) => {
                            // Keep one authenticated provider session for the entire batch.
                            // This preserves VK cookies/anonymous token and reuses Yandex's
                            // connection pool instead of rebuilding clients per track.
                            let mut resolver =
                                playlist_player_native::provider_media::ProviderResolver::new();
                            playlist_player_native::download::download_playlist(
                                &client,
                                &root,
                                &playlist_snapshot,
                                &tracks,
                                &cancellation,
                                |track| resolver.resolve_track(track),
                                |progress| {
                                    let _ = tx.send(ProviderMediaEvent::PlaylistProgress {
                                        playlist_id: playlist_snapshot.clone(),
                                        completed: recovered_offset + progress.completed,
                                        total: recovered_offset + progress.total,
                                        track_id: progress.track_id,
                                        downloaded_bytes: progress.downloaded_bytes,
                                        total_bytes: progress.total_bytes,
                                        downloaded_path: progress.downloaded_path,
                                    });
                                },
                            )
                        }
                        Err(error) => {
                            let mut report =
                                playlist_player_native::download::PlaylistDownloadReport::default();
                            report
                                .failed
                                .push(playlist_player_native::download::DownloadFailure {
                                    track_id: String::new(),
                                    message: format!("{error:#}"),
                                });
                            report
                        }
                    };
                    let _ = tx.send(ProviderMediaEvent::PlaylistFinished {
                        playlist_id: playlist_snapshot,
                        recovered_track_ids: recovered_track_ids_for_worker,
                        report,
                    });
                });
            if let Err(error) = spawn_result {
                cancellation_slot.borrow_mut().take();
                window.set_playlist_download_in_progress(false);
                window.set_library_status(format!("Не удалось запустить загрузку: {error}").into());
            }
        });
    }
    {
        let retry_ids = Rc::clone(&failed_download_retry_ids);
        let weak = window.as_weak();
        window.on_retry_failed_download(move |track_id| {
            let Some(window) = weak.upgrade() else { return };
            let track_id = track_id.to_string();
            if track_id.is_empty() {
                return;
            }
            *retry_ids.borrow_mut() = Some(std::collections::HashSet::from([track_id]));
            window.invoke_download_playlist();
        });
    }
    {
        let cancellation_slot = Rc::clone(&playlist_download_cancellation);
        let weak = window.as_weak();
        window.on_cancel_playlist_download(move || {
            if let Some(cancellation) = cancellation_slot.borrow().as_ref() {
                cancellation.cancel();
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        "Останавливаем загрузку после текущего сетевого шага…".into(),
                    );
                }
            }
        });
    }

    // Stage import files until the user confirms a destination.
    {
        let pending = Rc::clone(&pending_import);
        let weak = window.as_weak();
        window.on_import_files(move || {
            let Some(paths) = rfd::FileDialog::new()
                .add_filter(
                    "Аудиофайлы",
                    &[
                        "mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "alac", "ogg", "opus",
                    ],
                )
                .pick_files()
            else {
                return;
            };
            if paths.is_empty() {
                return;
            }
            *pending.borrow_mut() = Some(PendingImport {
                files: paths,
                folder_groups: Vec::new(),
                preflight_errors: Vec::new(),
                tracks: Vec::new(),
                suggested_title: "Импортированная музыка".to_owned(),
                source_url: None,
            });
            if let Some(window) = weak.upgrade() {
                let current = window.get_selected_playlist_id().to_string();
                window.set_import_dialog_has_folder_groups(false);
                window.set_import_dialog_has_loose_files(true);
                window.set_import_dialog_title("Импорт аудиофайлов".into());
                window.set_import_new_playlist_title("Импортированная музыка".into());
                window.set_import_selected_playlist_id(if current.is_empty() {
                    "__new__".into()
                } else {
                    current.into()
                });
                window.set_import_dialog_open(true);
            }
        });
    }
    {
        let pending = Rc::clone(&pending_import);
        let weak = window.as_weak();
        window.on_import_files_to_playlist(move |playlist_id| {
            let Some(paths) = rfd::FileDialog::new()
                .add_filter(
                    "Аудиофайлы",
                    &[
                        "mp3", "m4a", "aac", "wav", "aif", "aiff", "flac", "alac", "ogg", "opus",
                    ],
                )
                .pick_files()
            else {
                return;
            };
            if paths.is_empty() {
                return;
            }
            *pending.borrow_mut() = Some(PendingImport {
                files: paths,
                folder_groups: Vec::new(),
                preflight_errors: Vec::new(),
                tracks: Vec::new(),
                suggested_title: "Новая музыка".to_owned(),
                source_url: None,
            });
            if let Some(window) = weak.upgrade() {
                window.set_import_dialog_has_folder_groups(false);
                window.set_import_dialog_has_loose_files(true);
                window.set_import_dialog_title("Добавить аудиофайлы".into());
                window.set_import_new_playlist_title("Новая музыка".into());
                window.set_import_selected_playlist_id(playlist_id);
                window.set_import_dialog_open(true);
            }
        });
    }
    {
        let busy = Rc::clone(&import_busy);
        let tx = folder_tx.clone();
        let weak = window.as_weak();
        window.on_import_folder(move || {
            if *busy.borrow() {
                return;
            }
            let Some(roots) = rfd::FileDialog::new().pick_folders() else {
                return;
            };
            if roots.is_empty() {
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Сканируем папки с музыкой…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("playlist-folder-scan".to_owned())
                .spawn(move || {
                    let mut groups = Vec::new();
                    let title = roots
                        .first()
                        .and_then(|root| root.file_name())
                        .and_then(|value| value.to_str())
                        .unwrap_or("Музыка")
                        .to_owned();
                    let mut errors = Vec::new();
                    for root in roots {
                        match playlist_player_native::media::scan_folder(&root) {
                            Ok(found) => groups.extend(found),
                            Err(error) => errors.push(format!("{}: {error:#}", root.display())),
                        }
                    }
                    groups.sort_by(|left, right| left.name.cmp(&right.name));
                    if tx.send((groups, Vec::new(), title, errors)).is_err() {
                        tracing::debug!("folder scan result receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                tracing::error!(%error, "could not start folder scan");
            }
        });
    }
    {
        let library = Rc::clone(&library);
        let data_dir = data_dir.clone();
        let weak = window.as_weak();
        window.on_toggle_remove_missing_on_sync(move |playlist_id| {
            let playlist_id = playlist_id.to_string();
            let mut model = library.borrow_mut();
            let current = model
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .and_then(|playlist| playlist.get("removeMissingOnSync"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if model.set_remove_missing_on_sync(&playlist_id, !current) {
                persist(&model, &data_dir);
                if let Some(window) = weak.upgrade() {
                    refresh_window(&window, &model, Some(&playlist_id));
                    window.set_library_status(if current {
                        "Пропавшие треки будут сохраняться при обновлении".into()
                    } else {
                        "Пропавшие треки будут удаляться при обновлении".into()
                    });
                }
            }
        });
    }
    {
        let library_for_sync = Rc::clone(&library);
        let syncing = Rc::clone(&syncing_playlists);
        let tx = playlist_sync_tx.clone();
        let weak = window.as_weak();
        window.on_sync_playlist(move |playlist_id, match_source_order| {
            let playlist_id = playlist_id.to_string();
            if !syncing.borrow_mut().insert(playlist_id.clone()) {
                return;
            }
            let playlist = library_for_sync
                .borrow()
                .all()
                .iter()
                .find(|playlist| {
                    playlist.get("id").and_then(serde_json::Value::as_str)
                        == Some(playlist_id.as_str())
                })
                .cloned();
            let Some(playlist) = playlist else {
                syncing.borrow_mut().remove(&playlist_id);
                return;
            };
            let source_url = playlist
                .get("sourceURL")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            let spotify_id = playlist
                .get("spotifyID")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            if source_url.is_none() && spotify_id.is_none() {
                syncing.borrow_mut().remove(&playlist_id);
                return;
            }
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Обновляем плейлист из источника…".into());
            }
            let tx = tx.clone();
            let sync_id = playlist_id.clone();
            let spawn_result = std::thread::Builder::new()
                .name("provider-playlist-sync".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<Vec<serde_json::Value>> {
                        if let Some(spotify_id) = spotify_id {
                            let mut client = providers::spotify::SpotifyClient::new()?;
                            if spotify_id == "spotify-saved-tracks" {
                                return client.saved_tracks().map(|(_, tracks)| tracks);
                            }
                            return client.fetch_playlist(&spotify_id).map(|(_, tracks)| tracks);
                        }
                        let source_url =
                            source_url.context("У плейлиста отсутствует ссылка на источник")?;
                        match providers::ProviderLink::parse(&source_url)
                            .map_err(anyhow::Error::msg)?
                        {
                            providers::ProviderLink::VkPlaylist {
                                owner_id,
                                playlist_id,
                                access_key,
                            } => providers::vk::VkClient::new()?
                                .fetch_playlist(
                                    owner_id,
                                    playlist_id,
                                    access_key.as_deref(),
                                    Some(&source_url),
                                )
                                .map(|(_, tracks)| tracks),
                            providers::ProviderLink::YandexPlaylist { owner, kind } => {
                                yandex_client_for_playlist()?
                                    .fetch_playlist(&owner, kind)
                                    .map(|(_, tracks)| tracks)
                            }
                            providers::ProviderLink::YandexUuidPlaylist { uuid } => {
                                yandex_client_for_playlist()?
                                    .fetch_uuid_playlist(&uuid)
                                    .map(|(_, tracks)| tracks)
                            }
                            providers::ProviderLink::SpotifyPlaylist { id } => {
                                let mut client = providers::spotify::SpotifyClient::new()?;
                                client.fetch_playlist(&id).map(|(_, tracks)| tracks)
                            }
                            _ => anyhow::bail!(
                                "Ссылка источника не является поддерживаемым плейлистом"
                            ),
                        }
                    })()
                    .map_err(|error| format!("{error:#}"));
                    let event = match result {
                        Ok(tracks) => PlaylistSyncEvent::Loaded {
                            playlist_id: sync_id,
                            tracks,
                            match_source_order,
                        },
                        Err(error) => PlaylistSyncEvent::Failed {
                            playlist_id: sync_id,
                            error,
                        },
                    };
                    if tx.send(event).is_err() {
                        tracing::debug!("provider playlist sync receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                syncing.borrow_mut().remove(&playlist_id);
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить синхронизацию: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let busy = Rc::clone(&import_busy);
        let tx = provider_tx.clone();
        let weak = window.as_weak();
        let import_source = Rc::clone(&provider_import_source);
        window.on_import_provider_link(move |link| {
            let link = link.trim().to_owned();
            if link.is_empty() || *busy.borrow() {
                return;
            }
            let source_url = match providers::ProviderLink::parse(&link) {
                Ok(
                    providers::ProviderLink::VkPlaylist { .. }
                    | providers::ProviderLink::YandexPlaylist { .. }
                    | providers::ProviderLink::YandexUuidPlaylist { .. }
                    | providers::ProviderLink::SpotifyPlaylist { .. },
                ) => Some(link.clone()),
                _ => None,
            };
            *import_source.borrow_mut() = source_url;
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Получаем метаданные из VK / Яндекс Музыки…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("playlist-provider-import".to_owned())
                .spawn(move || {
                    let result = providers::expand_vk_short_link(&link)
                        .and_then(|expanded| {
                            let source_url = match providers::ProviderLink::parse(&expanded) {
                                Ok(
                                    providers::ProviderLink::VkPlaylist { .. }
                                    | providers::ProviderLink::YandexPlaylist { .. }
                                    | providers::ProviderLink::YandexUuidPlaylist { .. }
                                    | providers::ProviderLink::SpotifyPlaylist { .. },
                                ) => Some(expanded.clone()),
                                _ => None,
                            };
                            providers::import_link(&expanded)
                                .map(|(title, tracks)| (title, tracks, source_url))
                        })
                        .map_err(|error| format!("{error:#}"));
                    if tx.send(result).is_err() {
                        tracing::debug!("provider import result receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                tracing::error!(%error, "could not start provider import");
                if let Some(window) = weak.upgrade() {
                    window
                        .set_library_status(format!("Не удалось запустить импорт: {error}").into());
                }
            }
        });
    }
    {
        let tx = spotify_auth_tx.clone();
        let busy = Rc::clone(&spotify_auth_busy);
        let weak = window.as_weak();
        window.on_spotify_connect(move |client_id| {
            if *busy.borrow() {
                return;
            }
            let client_id = client_id.trim().to_owned();
            if client_id.is_empty() {
                if let Some(window) = weak.upgrade() {
                    window.set_spotify_account_status(
                        "Укажи Spotify Client ID из Spotify Developer Dashboard".into(),
                    );
                }
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_spotify_account_status("Ожидаем подтверждения в браузере…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("spotify-oauth-pkce".into())
                .spawn(move || match providers::spotify::connect(&client_id) {
                    Ok(()) => {
                        let _ = tx.send(SpotifyAuthEvent::Connected);
                    }
                    Err(error) => {
                        let _ = tx.send(SpotifyAuthEvent::Failed(format!("{error:#}")));
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_spotify_account_status(
                        format!("Не удалось запустить авторизацию: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_spotify_disconnect(move || match credential_store::clear_spotify_tokens() {
            Ok(()) => {
                if let Some(window) = weak.upgrade() {
                    window.set_spotify_account_status("Аккаунт не подключён".into());
                    window.set_library_status(
                        "Учётные данные Spotify удалены из Windows Credential Manager".into(),
                    );
                }
            }
            Err(error) => {
                if let Some(window) = weak.upgrade() {
                    window.set_spotify_account_status(
                        format!("Не удалось отключить Spotify: {error:#}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = spotify_playlist_tx.clone();
        let busy = Rc::clone(&import_busy);
        let weak = window.as_weak();
        window.on_spotify_fetch_playlists(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_spotify_account_status("Загружаем плейлисты Spotify…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("spotify-playlist-list".into())
                .spawn(move || {
                    let result = providers::spotify::SpotifyClient::new()
                        .and_then(|mut client| client.account_playlists())
                        .map(SpotifyPlaylistEvent::Loaded)
                        .unwrap_or_else(|error| SpotifyPlaylistEvent::Failed(format!("{error:#}")));
                    let _ = tx.send(result);
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_spotify_account_status(
                        format!("Не удалось запустить загрузку: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let import_source = Rc::clone(&provider_import_source);
        let weak = window.as_weak();
        window.on_spotify_import_playlist(move |playlist_id| {
            let playlist_id = playlist_id.to_string();
            if playlist_id.is_empty() || *busy.borrow() {
                return;
            }
            *import_source.borrow_mut() =
                Some(format!("https://open.spotify.com/playlist/{playlist_id}"));
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Загружаем треки плейлиста Spotify…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("spotify-playlist-import".into())
                .spawn(move || {
                    let result = providers::spotify::SpotifyClient::new()
                        .and_then(|mut client| client.fetch_playlist(&playlist_id))
                        .map(|(title, tracks)| (title, tracks, None))
                        .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(result);
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                import_source.borrow_mut().take();
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить импорт Spotify: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let playlists = Rc::clone(&spotify_playlists_state);
        let selected = Rc::clone(&spotify_selected_ids);
        let weak = window.as_weak();
        window.on_spotify_toggle_playlist(move |playlist_id| {
            let mut selected = selected.borrow_mut();
            if !playlists
                .borrow()
                .iter()
                .any(|playlist| playlist.id == playlist_id.as_str())
            {
                return;
            }
            if !selected.insert(playlist_id.to_string()) {
                selected.remove(playlist_id.as_str());
            }
            let rows = spotify_playlist_rows(&playlists.borrow(), &selected);
            drop(selected);
            if let Some(window) = weak.upgrade() {
                window.set_spotify_playlists(ModelRc::new(VecModel::from(rows)));
            }
        });
    }
    {
        let selected = Rc::clone(&spotify_selected_ids);
        let playlists = Rc::clone(&spotify_playlists_state);
        let weak = window.as_weak();
        window.on_spotify_clear_selection(move || {
            selected.borrow_mut().clear();
            let rows = spotify_playlist_rows(&playlists.borrow(), &selected.borrow());
            if let Some(window) = weak.upgrade() {
                window.set_spotify_playlists(ModelRc::new(VecModel::from(rows)));
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let selected = Rc::clone(&spotify_selected_ids);
        let weak = window.as_weak();
        window.on_spotify_import_selected(move || {
            if *busy.borrow() {
                return;
            }
            let ids = selected.borrow().iter().cloned().collect::<Vec<_>>();
            if ids.is_empty() {
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        "Выбери плейлисты Spotify для пакетного импорта".into(),
                    );
                }
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status(
                    format!("Импортируем {} плейлистов Spotify…", ids.len()).into(),
                );
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("spotify-bulk-playlist-import".into())
                .spawn(move || {
                    let result = providers::spotify::SpotifyClient::new()
                        .and_then(|mut client| client.fetch_playlists(&ids))
                        .map(|(title, tracks)| (title, tracks, None))
                        .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(result);
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить пакетный импорт: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let weak = window.as_weak();
        window.on_spotify_import_likes(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Получаем сохранённые треки Spotify…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("spotify-liked-import".into())
                .spawn(move || {
                    let result = providers::spotify::SpotifyClient::new()
                        .and_then(|mut client| client.saved_tracks())
                        .map(|(title, tracks)| (title, tracks, None))
                        .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(result);
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить импорт Spotify: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = yandex_auth_tx.clone();
        let busy = Rc::clone(&yandex_auth_busy);
        let cancel = Arc::clone(&yandex_auth_cancel);
        let weak = window.as_weak();
        window.on_yandex_connect(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            cancel.store(false, Ordering::Relaxed);
            if let Some(window) = weak.upgrade() {
                window.set_yandex_auth_code("Подготовка…".into());
                window.set_yandex_auth_url("".into());
                window.set_yandex_account_status("Ожидаем подтверждения в Яндекс ID".into());
            }
            let tx = tx.clone();
            let cancel_worker = Arc::clone(&cancel);
            let spawn_result = std::thread::Builder::new()
                .name("yandex-device-auth".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<()> {
                        let oauth = YandexOAuth::new()?;
                        let authorization =
                            oauth.begin_device_authorization("Playlist Player для Windows")?;
                        if tx
                            .send(YandexAuthEvent::Device {
                                user_code: authorization.user_code.clone(),
                                verification_url: authorization.verification_url.clone(),
                                expires_in: authorization.expires_in,
                            })
                            .is_err()
                        {
                            return Ok(());
                        }
                        let deadline = std::time::Instant::now()
                            + Duration::from_secs(authorization.expires_in);
                        let mut interval = authorization.interval.max(2);
                        loop {
                            if cancel_worker.load(Ordering::Relaxed) {
                                let _ = tx.send(YandexAuthEvent::Cancelled);
                                return Ok(());
                            }
                            if std::time::Instant::now() >= deadline {
                                anyhow::bail!("время подтверждения истекло");
                            }
                            match oauth.poll_device_authorization(&authorization)? {
                                DevicePoll::Pending { interval: next } => {
                                    interval = next.max(interval).max(2);
                                    for _ in 0..interval * 10 {
                                        if cancel_worker.load(Ordering::Relaxed) {
                                            let _ = tx.send(YandexAuthEvent::Cancelled);
                                            return Ok(());
                                        }
                                        std::thread::sleep(Duration::from_millis(100));
                                    }
                                }
                                DevicePoll::Authorized {
                                    access_token,
                                    refresh_token,
                                    expires_in,
                                } => {
                                    let expires_at = (expires_in > 0).then(|| {
                                        SystemTime::now()
                                            .duration_since(UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_secs()
                                            .saturating_add(expires_in)
                                    });
                                    credential_store::store_yandex_tokens(&YandexTokens {
                                        access_token,
                                        refresh_token,
                                        expires_at,
                                    })?;
                                    let _ = tx.send(YandexAuthEvent::Connected);
                                    return Ok(());
                                }
                                DevicePoll::Denied => anyhow::bail!("вход отклонён пользователем"),
                                DevicePoll::Expired => anyhow::bail!("код подтверждения истёк"),
                            }
                        }
                    })();
                    if let Err(error) = result {
                        let _ = tx.send(YandexAuthEvent::Failed(format!("{error:#}")));
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_yandex_account_status(
                        format!("Не удалось запустить авторизацию: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let cancel = Arc::clone(&yandex_auth_cancel);
        let busy = Rc::clone(&yandex_auth_busy);
        let weak = window.as_weak();
        window.on_yandex_cancel_connect(move || {
            if !*busy.borrow() {
                return;
            }
            cancel.store(true, Ordering::Relaxed);
            if let Some(window) = weak.upgrade() {
                window.set_yandex_account_status("Отменяем авторизацию…".into());
            }
        });
    }
    {
        let weak = window.as_weak();
        let selected = Rc::clone(&yandex_selected_ids);
        let playlists = Rc::clone(&yandex_playlists_state);
        window.on_yandex_disconnect(move || match credential_store::clear_yandex_tokens() {
            Ok(()) => {
                selected.borrow_mut().clear();
                playlists.borrow_mut().clear();
                if let Some(window) = weak.upgrade() {
                    window.set_yandex_account_status("Аккаунт не подключён".into());
                    window.set_yandex_auth_code("".into());
                    window.set_yandex_auth_url("".into());
                    window.set_yandex_playlists(ModelRc::new(VecModel::from(Vec::<
                        YandexPlaylistInfo,
                    >::new(
                    ))));
                    window.set_library_status(
                        "Учётные данные Яндекс ID удалены из Windows Credential Manager".into(),
                    );
                }
            }
            Err(error) => {
                if let Some(window) = weak.upgrade() {
                    window.set_yandex_account_status(
                        format!("Не удалось отключить аккаунт: {error:#}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let weak = window.as_weak();
        window.on_yandex_import_likes(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Загружаем «Мне нравится» из Яндекс Музыки…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("yandex-liked-tracks".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<(String, Vec<serde_json::Value>)> {
                        let mut tokens = credential_store::load_yandex_tokens()?
                            .context("Сначала подключите аккаунт Яндекс ID в настройках")?;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        let needs_refresh =
                            tokens.expires_at.is_none_or(|expires| expires <= now + 90);
                        if needs_refresh {
                            if let Some(refresh_token) = tokens.refresh_token.clone() {
                                let (access, refresh, expires_in) =
                                    YandexOAuth::new()?.refresh(&refresh_token)?;
                                tokens.access_token = access;
                                if refresh.is_some() {
                                    tokens.refresh_token = refresh;
                                }
                                tokens.expires_at =
                                    (expires_in > 0).then(|| now.saturating_add(expires_in));
                                credential_store::store_yandex_tokens(&tokens)?;
                            } else if tokens.expires_at.is_some_and(|expires| expires <= now) {
                                anyhow::bail!(
                                    "Срок действия токена истёк. Переподключите Яндекс ID."
                                );
                            }
                        }
                        providers::yandex::YandexClient::new(tokens.access_token)?
                            .fetch_liked_tracks()
                    })()
                    .map(|(title, tracks)| (title, tracks, None))
                    .map_err(|error| format!("{error:#}"));
                    if tx.send(result).is_err() {
                        tracing::debug!("Yandex liked-tracks result receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window
                        .set_library_status(format!("Не удалось запустить импорт: {error}").into());
                }
            }
        });
    }
    {
        let tx = yandex_playlist_tx.clone();
        let busy = Rc::clone(&import_busy);
        let weak = window.as_weak();
        window.on_yandex_fetch_playlists(move || {
            if *busy.borrow() {
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Получаем список плейлистов Яндекс Музыки…".into());
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("yandex-account-playlists".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<Vec<serde_json::Value>> {
                        let mut tokens = credential_store::load_yandex_tokens()?
                            .context("Сначала подключите аккаунт Яндекс ID в настройках")?;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        if tokens.expires_at.is_none_or(|expires| expires <= now + 90) {
                            if let Some(refresh_token) = tokens.refresh_token.clone() {
                                let (access, refresh, expires_in) =
                                    YandexOAuth::new()?.refresh(&refresh_token)?;
                                tokens.access_token = access;
                                if refresh.is_some() {
                                    tokens.refresh_token = refresh;
                                }
                                tokens.expires_at =
                                    (expires_in > 0).then(|| now.saturating_add(expires_in));
                                credential_store::store_yandex_tokens(&tokens)?;
                            } else if tokens.expires_at.is_some_and(|expires| expires <= now) {
                                anyhow::bail!(
                                    "Срок действия токена истёк. Переподключите Яндекс ID."
                                );
                            }
                        }
                        providers::yandex::YandexClient::new(tokens.access_token)?
                            .fetch_account_playlists()
                    })();
                    let event = match result {
                        Ok(entries) => YandexPlaylistEvent::Loaded(entries),
                        Err(error) => YandexPlaylistEvent::Failed(format!("{error:#}")),
                    };
                    if tx.send(event).is_err() {
                        tracing::debug!("Yandex account playlist receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить загрузку плейлистов: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let import_source = Rc::clone(&provider_import_source);
        let weak = window.as_weak();
        window.on_yandex_import_playlist(move |playlist_id| {
            if *busy.borrow() {
                return;
            }
            let Some((owner, kind)) = playlist_id.split_once(':') else {
                if let Some(window) = weak.upgrade() {
                    window
                        .set_library_status("Некорректный идентификатор плейлиста Яндекса".into());
                }
                return;
            };
            let Ok(kind) = kind.parse::<u64>() else {
                return;
            };
            *import_source.borrow_mut() = Some(format!(
                "https://music.yandex.ru/users/{owner}/playlists/{kind}"
            ));
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status("Загружаем выбранный плейлист Яндекс Музыки…".into());
            }
            let tx = tx.clone();
            let owner = owner.to_owned();
            let spawn_result = std::thread::Builder::new()
                .name("yandex-account-playlist-import".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<(String, Vec<serde_json::Value>)> {
                        let mut tokens = credential_store::load_yandex_tokens()?
                            .context("Сначала подключите аккаунт Яндекс ID в настройках")?;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        if tokens.expires_at.is_none_or(|expires| expires <= now + 90) {
                            if let Some(refresh_token) = tokens.refresh_token.clone() {
                                let (access, refresh, expires_in) =
                                    YandexOAuth::new()?.refresh(&refresh_token)?;
                                tokens.access_token = access;
                                if refresh.is_some() {
                                    tokens.refresh_token = refresh;
                                }
                                tokens.expires_at =
                                    (expires_in > 0).then(|| now.saturating_add(expires_in));
                                credential_store::store_yandex_tokens(&tokens)?;
                            } else if tokens.expires_at.is_some_and(|expires| expires <= now) {
                                anyhow::bail!(
                                    "Срок действия токена истёк. Переподключите Яндекс ID."
                                );
                            }
                        }
                        providers::yandex::YandexClient::new(tokens.access_token)?
                            .fetch_playlist(&owner, kind)
                    })()
                    .map(|(title, tracks)| (title, tracks, None))
                    .map_err(|error| format!("{error:#}"));
                    if tx.send(result).is_err() {
                        tracing::debug!("Yandex account playlist import receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                import_source.borrow_mut().take();
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить импорт плейлиста: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let selected = Rc::clone(&yandex_selected_ids);
        let playlists = Rc::clone(&yandex_playlists_state);
        let weak = window.as_weak();
        window.on_yandex_toggle_playlist(move |playlist_id| {
            let id = playlist_id.to_string();
            {
                let mut selected_ids = selected.borrow_mut();
                if !selected_ids.insert(id.clone()) {
                    selected_ids.remove(&id);
                }
            }
            let updated = {
                let selected_ids = selected.borrow();
                let mut playlists = playlists.borrow_mut();
                for item in playlists.iter_mut() {
                    item.is_selected = selected_ids.contains(item.id.as_str());
                }
                playlists.clone()
            };
            if let Some(window) = weak.upgrade() {
                window.set_yandex_playlists(ModelRc::new(VecModel::from(updated)));
            }
        });
    }
    {
        let selected = Rc::clone(&yandex_selected_ids);
        let playlists = Rc::clone(&yandex_playlists_state);
        let weak = window.as_weak();
        window.on_yandex_clear_selection(move || {
            selected.borrow_mut().clear();
            let updated = {
                let mut playlists = playlists.borrow_mut();
                for item in playlists.iter_mut() {
                    item.is_selected = false;
                }
                playlists.clone()
            };
            if let Some(window) = weak.upgrade() {
                window.set_yandex_playlists(ModelRc::new(VecModel::from(updated)));
                window.set_library_status("Выбор плейлистов Яндекса очищен".into());
            }
        });
    }
    {
        let tx = provider_tx.clone();
        let busy = Rc::clone(&import_busy);
        let selected = Rc::clone(&yandex_selected_ids);
        let playlists = Rc::clone(&yandex_playlists_state);
        let weak = window.as_weak();
        window.on_yandex_import_selected(move || {
            if *busy.borrow() {
                return;
            }
            let ids = playlists
                .borrow()
                .iter()
                .filter(|playlist| selected.borrow().contains(playlist.id.as_str()))
                .map(|playlist| playlist.id.to_string())
                .collect::<Vec<_>>();
            if ids.is_empty() {
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        "Выберите плейлисты Яндекса для пакетного импорта".into(),
                    );
                }
                return;
            }
            *busy.borrow_mut() = true;
            if let Some(window) = weak.upgrade() {
                window.set_library_status(
                    format!("Импортируем {} плейлистов Яндекса…", ids.len()).into(),
                );
            }
            let tx = tx.clone();
            let spawn_result = std::thread::Builder::new()
                .name("yandex-bulk-playlist-import".to_owned())
                .spawn(move || {
                    let result = (|| -> anyhow::Result<(String, Vec<serde_json::Value>)> {
                        let mut tokens = credential_store::load_yandex_tokens()?
                            .context("Сначала подключите аккаунт Яндекс ID в настройках")?;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        if tokens.expires_at.is_none_or(|expires| expires <= now + 90) {
                            if let Some(refresh_token) = tokens.refresh_token.clone() {
                                let (access, refresh, expires_in) =
                                    YandexOAuth::new()?.refresh(&refresh_token)?;
                                tokens.access_token = access;
                                if refresh.is_some() {
                                    tokens.refresh_token = refresh;
                                }
                                tokens.expires_at =
                                    (expires_in > 0).then(|| now.saturating_add(expires_in));
                                credential_store::store_yandex_tokens(&tokens)?;
                            } else if tokens.expires_at.is_some_and(|expires| expires <= now) {
                                anyhow::bail!(
                                    "Срок действия токена истёк. Переподключите Яндекс ID."
                                );
                            }
                        }
                        let client = providers::yandex::YandexClient::new(tokens.access_token)?;
                        let mut all_tracks = Vec::new();
                        for id in &ids {
                            let (owner, kind) =
                                id.split_once(':').context("Некорректный ID плейлиста")?;
                            let kind = kind.parse::<u64>().context("Некорректный тип плейлиста")?;
                            let (_, mut tracks) = client.fetch_playlist(owner, kind)?;
                            all_tracks.append(&mut tracks);
                        }
                        anyhow::ensure!(
                            !all_tracks.is_empty(),
                            "Выбранные плейлисты не содержат доступных треков"
                        );
                        Ok((
                            format!("Импорт Яндекс Музыки · {} плейлистов", ids.len()),
                            all_tracks,
                        ))
                    })()
                    .map(|(title, tracks)| (title, tracks, None))
                    .map_err(|error| format!("{error:#}"));
                    let _ = tx.send(result);
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                if let Some(window) = weak.upgrade() {
                    window.set_library_status(
                        format!("Не удалось запустить пакетный импорт: {error}").into(),
                    );
                }
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_yandex_open_auth_url(move || {
            let Some(window) = weak.upgrade() else { return };
            let url = window.get_yandex_auth_url().to_string();
            if url.is_empty() {
                window.set_yandex_account_status("Ссылка авторизации отсутствует".into());
                return;
            }
            match open_external_url(&url) {
                Ok(()) => window
                    .set_yandex_account_status("Открыта страница подтверждения Яндекс ID".into()),
                Err(error) => window.set_yandex_account_status(
                    format!("Не удалось открыть страницу подтверждения: {error:#}").into(),
                ),
            }
        });
    }
    {
        let weak = window.as_weak();
        window.on_yandex_copy_auth_code(move || {
            let Some(window) = weak.upgrade() else { return };
            let code = window.get_yandex_auth_code().to_string();
            if code.is_empty() {
                window.set_yandex_account_status("Код авторизации отсутствует".into());
                return;
            }
            match write_clipboard_text(&code) {
                Ok(()) => window.set_yandex_account_status("Код подтверждения скопирован".into()),
                Err(error) => window.set_yandex_account_status(
                    format!("Не удалось скопировать код: {error:#}").into(),
                ),
            }
        });
    }
    {
        let pending = Rc::clone(&pending_import);
        let covers_dir = data_dir.join("covers");
        let tx = import_tx.clone();
        let busy = Rc::clone(&import_busy);
        let weak = window.as_weak();
        window.on_confirm_import(move |destination, new_title| {
            if *busy.borrow() {
                return;
            }
            let Some(job) = pending.borrow_mut().take() else {
                return;
            };
            *busy.borrow_mut() = true;
            let tx = tx.clone();
            let destination = destination.to_string();
            let provider_tracks = job.tracks;
            let files = job.files;
            let folder_groups = job.folder_groups;
            let mut preflight_errors = job.preflight_errors;
            let source_url = job.source_url;
            let new_title = if new_title.trim().is_empty() {
                job.suggested_title
            } else {
                new_title.to_string()
            };
            let total_files = files.len()
                + folder_groups
                    .iter()
                    .map(|group| group.files.len())
                    .sum::<usize>();
            if let Some(window) = weak.upgrade() {
                window.set_library_status(format!("Обрабатываем {total_files} файлов…").into());
            }
            // Clone per invocation: this callback is FnMut and may run for many imports.
            let covers_dir = covers_dir.clone();
            let spawn_result = std::thread::Builder::new()
                .name("playlist-import".to_owned())
                .spawn(move || {
                    let (mut tracks, file_errors) = import_audio_paths(&files, &covers_dir);
                    preflight_errors.extend(file_errors);
                    let mut errors = preflight_errors;
                    let mut folder_tracks = Vec::new();
                    for group in folder_groups {
                        let (group_tracks, mut group_errors) =
                            import_audio_paths(&group.files, &covers_dir);
                        errors.append(&mut group_errors);
                        if !group_tracks.is_empty() {
                            folder_tracks.push((group.name, group_tracks));
                        }
                    }
                    tracks.extend(provider_tracks);
                    if tx
                        .send((
                            destination,
                            new_title,
                            tracks,
                            errors,
                            source_url,
                            folder_tracks,
                        ))
                        .is_err()
                    {
                        tracing::debug!("import result receiver was dropped");
                    }
                });
            if let Err(error) = spawn_result {
                *busy.borrow_mut() = false;
                tracing::error!(%error, "could not start background import");
            }
        });
    }
    {
        let pending = Rc::clone(&pending_import);
        let weak = window.as_weak();
        window.on_cancel_import(move || {
            pending.borrow_mut().take();
            if let Some(window) = weak.upgrade() {
                window.set_import_dialog_open(false);
                window.set_import_dialog_has_folder_groups(false);
                window.set_import_dialog_has_loose_files(true);
            }
        });
    }

    // Publish Windows Now Playing metadata and receive native transport controls.
    // The Win32 hotkey listener is started only if SMTC cannot attach.
    #[cfg(windows)]
    {
        let session = Rc::new(RefCell::new(None::<WindowsMediaSession>));
        let fallback = Rc::new(RefCell::new(None::<media_keys::MediaKeyListener>));
        let fallback_attempted = Rc::new(RefCell::new(false));
        let library_for_media = Rc::clone(&library);
        let weak = window.as_weak();
        let media_session_timer = slint::Timer::default();
        media_session_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(250),
            move || {
                let Some(window) = weak.upgrade() else { return };

                if session.borrow().is_none() && !*fallback_attempted.borrow() {
                    if let Some(hwnd) = native_window_handle(&window) {
                        match WindowsMediaSession::new(hwnd) {
                            Ok(media_session) => {
                                *session.borrow_mut() = Some(media_session);
                                tracing::info!("Windows System Media Transport Controls enabled");
                            }
                            Err(error) => {
                                tracing::warn!(%error, "Windows media session unavailable; using multimedia-key fallback");
                                *fallback.borrow_mut() = Some(media_keys::start());
                                *fallback_attempted.borrow_mut() = true;
                            }
                        }
                    }
                }

                if let Some(media_session) = session.borrow_mut().as_mut() {
                    media_session.dispatch_events(&window);
                    media_session.update(&window, &library_for_media.borrow());
                } else if let Some(listener) = fallback.borrow().as_ref() {
                    while let Ok(command) = listener.try_recv() {
                        match command {
                            media_keys::MediaCommand::TogglePlayback => window.invoke_toggle_playback(),
                            media_keys::MediaCommand::Previous => window.invoke_previous_track(),
                            media_keys::MediaCommand::Next => window.invoke_next_track(),
                        }
                    }
                }
            },
        );
    }

    let playback_history = Rc::new(RefCell::new(
        playlist_player_native::history::PlaybackHistory::new(storage::load_state(
            &data_dir,
            "history.json",
        )?),
    ));
    refresh_history_widgets(&window, &playback_history.borrow(), &library.borrow());
    let completion_timer = slint::Timer::default();
    if let Some(player) = audio_player.clone() {
        let sleep_timer_for_tick = Rc::clone(&sleep_timer);
        let library_for_completion = Rc::clone(&library);
        let queue_for_completion = Rc::clone(&playback_queue);
        let history_for_tick = Rc::clone(&playback_history);
        let history_data_dir = data_dir.clone();
        let history_library = Rc::clone(&library);
        let weak = window.as_weak();
        completion_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(200),
            move || {
                let (position, duration, completed, playing, decoder_error, seek_error) = {
                    let mut player = player.borrow_mut();
                    player.update_buffering();
                    let duration = player.duration();
                    let position = player.position();
                    let playing = player.is_playing();
                    let completed = player.take_completion();
                    let decoder_error = player.take_streaming_error();
                    let seek_error = player.take_streaming_seek_error();
                    (
                        position,
                        duration,
                        completed,
                        playing,
                        decoder_error,
                        seek_error,
                    )
                };
                if let Some(window) = weak.upgrade() {
                    let playlist_id = window.get_selected_playlist_id().to_string();
                    let track_id = window.get_selected_track_id().to_string();
                    let track = history_library
                        .borrow()
                        .all()
                        .iter()
                        .find(|playlist| {
                            playlist.get("id").and_then(serde_json::Value::as_str)
                                == Some(playlist_id.as_str())
                        })
                        .and_then(|playlist| playlist.get("tracks"))
                        .and_then(serde_json::Value::as_array)
                        .and_then(|tracks| {
                            tracks.iter().find(|track| {
                                track.get("id").and_then(serde_json::Value::as_str)
                                    == Some(track_id.as_str())
                            })
                        })
                        .cloned();
                    let mut history = history_for_tick.borrow_mut();
                    let started = track.as_ref().is_some_and(|track| {
                        history.observe(&playlist_id, track, playing, position)
                    });
                    let flush = history.should_flush();
                    if started || flush {
                        refresh_history_widgets(&window, &history, &history_library.borrow());
                        if let Err(error) = storage::save_state(
                            &history_data_dir,
                            "history.json",
                            history.document(),
                        ) {
                            tracing::warn!(%error, "could not persist native playback history");
                        }
                    }
                }
                if let Some(error) = decoder_error {
                    player.borrow_mut().stop();
                    if let Some(window) = weak.upgrade() {
                        window.set_is_playing(false);
                        window.set_playback_progress(0.0);
                        window.set_library_status(
                            format!("Ошибка декодирования аудиопотока: {error}").into(),
                        );
                    }
                    return;
                }
                if let Some(error) = seek_error {
                    tracing::warn!(%error, "asynchronous audio seek failed");
                    if let Some(window) = weak.upgrade() {
                        window.set_library_status(
                            format!("Не удалось перемотать трек: {error}").into(),
                        );
                    }
                }
                let expired = sleep_timer_for_tick
                    .borrow_mut()
                    .take_expired(std::time::Instant::now());
                if expired {
                    player.borrow_mut().stop();
                    if let Some(window) = weak.upgrade() {
                        window.set_sleep_timer_mode(0);
                        window.set_is_playing(false);
                        window.set_playback_progress(0.0);
                    }
                } else if let Some(window) = weak.upgrade() {
                    let progress = duration
                        .filter(|value| !value.is_zero())
                        .map(|value| (position.as_secs_f32() / value.as_secs_f32()).clamp(0.0, 1.0))
                        .unwrap_or(0.0);
                    window.set_playback_progress(progress);
                    window.set_playback_position_label(format_duration(position.as_secs()).into());
                    window.set_playback_duration_label(
                        duration
                            .map(|value| format_duration(value.as_secs()))
                            .unwrap_or_else(|| "—:—".to_owned())
                            .into(),
                    );
                    window.set_is_playing(playing);
                }
                if completed
                    && (expired || sleep_timer_for_tick.borrow_mut().take_track_completion())
                {
                    player.borrow_mut().stop();
                    if let Some(window) = weak.upgrade() {
                        window.set_sleep_timer_mode(0);
                        window.set_is_playing(false);
                        window.set_playback_progress(0.0);
                    }
                } else if completed && !expired {
                    navigate_local_track(
                        &library_for_completion,
                        &queue_for_completion,
                        &Some(Rc::clone(&player)),
                        &weak,
                        1,
                        true,
                    );
                    if let Some(window) = weak.upgrade() {
                        if !player.borrow().is_playing() {
                            window.set_is_playing(false);
                            window.set_playback_progress(0.0);
                        }
                    }
                }
            },
        );
    }

    let spectrum_timer = slint::Timer::default();
    if let (Some(analyzer), Some(meter)) = (spectrum_analyzer, level_meter_analyzer) {
        let weak = window.as_weak();
        let mut last_sequence = 0_u64;
        spectrum_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(16),
            move || {
                let Some(window) = weak.upgrade() else { return };
                let frame = analyzer.snapshot();
                if frame.sequence == last_sequence {
                    return;
                }
                last_sequence = frame.sequence;
                let (levels, peaks) = if window.get_spectrum_pre_eq() {
                    (frame.pre_eq, frame.pre_peaks)
                } else {
                    (frame.post_eq, frame.post_peaks)
                };
                window.set_spectrum_levels(ModelRc::new(VecModel::from(levels.to_vec())));
                window.set_spectrum_peaks(ModelRc::new(VecModel::from(peaks.to_vec())));
                window.set_spectrum_pre_dbfs(ModelRc::new(VecModel::from(
                    frame.pre_eq_dbfs.to_vec(),
                )));
                window.set_spectrum_post_dbfs(ModelRc::new(VecModel::from(
                    frame.post_eq_dbfs.to_vec(),
                )));
                window.set_spectrum_pre_peak_dbfs(ModelRc::new(VecModel::from(
                    frame.pre_peak_dbfs.to_vec(),
                )));
                window.set_spectrum_post_peak_dbfs(ModelRc::new(VecModel::from(
                    frame.post_peak_dbfs.to_vec(),
                )));
                let levels = meter.snapshot();
                let (pre, post) = (levels.pre_eq, levels.post_eq);
                window.set_meter_pre_left(
                    format!(
                        "RMS {:.1} · SP {:.1} · TP {:.1}",
                        pre.left.rms_dbfs, pre.left.sample_peak_dbfs, pre.left.true_peak_dbtp
                    )
                    .into(),
                );
                window.set_meter_pre_right(
                    format!(
                        "RMS {:.1} · SP {:.1} · TP {:.1}",
                        pre.right.rms_dbfs, pre.right.sample_peak_dbfs, pre.right.true_peak_dbtp
                    )
                    .into(),
                );
                window.set_meter_post_left(
                    format!(
                        "RMS {:.1} · SP {:.1} · TP {:.1}",
                        post.left.rms_dbfs, post.left.sample_peak_dbfs, post.left.true_peak_dbtp
                    )
                    .into(),
                );
                window.set_meter_post_right(
                    format!(
                        "RMS {:.1} · SP {:.1} · TP {:.1}",
                        post.right.rms_dbfs, post.right.sample_peak_dbfs, post.right.true_peak_dbtp
                    )
                    .into(),
                );
                window.set_meter_pre_l((pre.left.rms_dbfs / 60.0 + 1.0).clamp(0.0, 1.0));
                window.set_meter_pre_r((pre.right.rms_dbfs / 60.0 + 1.0).clamp(0.0, 1.0));
                window.set_meter_post_l((post.left.rms_dbfs / 60.0 + 1.0).clamp(0.0, 1.0));
                window.set_meter_post_r((post.right.rms_dbfs / 60.0 + 1.0).clamp(0.0, 1.0));
            },
        );
    }

    window.run()?;
    Ok(())
}

#[cfg(test)]
mod playback_queue_metadata_tests {
    use super::queue_track_from_metadata;
    use std::fs;

    #[test]
    fn uncached_provider_tracks_are_valid_queue_entries() {
        for source in ["vk", "yandex"] {
            let track = serde_json::json!({
                "id": format!("{source}-track"),
                "source": source,
                "title": "Online track"
            });
            let queued = queue_track_from_metadata(&track).expect("provider track is queueable");
            assert_eq!(queued.id, format!("{source}-track"));
            assert!(queued.path.as_os_str().is_empty());
        }
    }

    #[test]
    fn provider_queue_entry_uses_only_an_existing_offline_copy() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("cached.mp3");
        fs::write(&path, b"offline audio").unwrap();
        let track = serde_json::json!({
            "id": "yandex-cached",
            "source": "yandex",
            "localPath": path
        });
        let queued = queue_track_from_metadata(&track).unwrap();
        assert_eq!(queued.path, path);

        let stale = serde_json::json!({
            "id": "vk-stale",
            "source": "vk",
            "localPath": directory.path().join("missing.mp3")
        });
        assert!(queue_track_from_metadata(&stale)
            .unwrap()
            .path
            .as_os_str()
            .is_empty());
    }

    #[test]
    fn local_queue_entry_requires_an_existing_file() {
        let track = serde_json::json!({
            "id": "local-missing",
            "source": "local",
            "localPath": "missing-track.mp3"
        });
        assert!(queue_track_from_metadata(&track).is_none());
    }
}

#[cfg(test)]
mod eq_preference_migration_tests {
    use super::{
        eq_settings_from_external_json, eq_settings_from_preferences, eq_settings_to_external_json,
        eq_settings_to_preferences, eq_user_preset_names, remove_eq_user_preset,
        upsert_eq_user_preset,
    };
    use playlist_player_native::eq::{EqBand, EqFilterType, EqSettings};

    #[test]
    fn five_band_preferences_expand_in_frequency_order() {
        let preferences = serde_json::json!({
            "eqBands": [
                {"frequencyHz": 90.0, "gainDb": 1.0},
                {"frequencyHz": 220.0, "gainDb": 2.0},
                {"frequencyHz": 1200.0, "gainDb": 3.0},
                {"frequencyHz": 3000.0, "gainDb": 4.0},
                {"frequencyHz": 16000.0, "gainDb": 5.0}
            ]
        });
        let settings = eq_settings_from_preferences(&preferences);
        let expected_targets = [3, 5, 9, 11, 15];
        for (gain, target) in (1..=5).zip(expected_targets) {
            assert_eq!(settings.bands[target].gain_db, gain as f32);
        }
        assert!(settings
            .bands
            .windows(2)
            .all(|pair| { pair[0].frequency_hz <= pair[1].frequency_hz }));
    }

    #[test]
    fn eight_band_preferences_expand_into_ordered_sixteen_band_layout() {
        let preferences = serde_json::json!({
            "eqBands": [
                {"frequencyHz": 32.0, "gainDb": 1.0},
                {"frequencyHz": 90.0, "gainDb": 2.0},
                {"frequencyHz": 220.0, "gainDb": 3.0},
                {"frequencyHz": 520.0, "gainDb": 4.0},
                {"frequencyHz": 1200.0, "gainDb": 5.0},
                {"frequencyHz": 3000.0, "gainDb": 6.0},
                {"frequencyHz": 7200.0, "gainDb": 7.0},
                {"frequencyHz": 16000.0, "gainDb": 8.0}
            ]
        });
        let settings = eq_settings_from_preferences(&preferences);
        let expected_targets = [1, 3, 5, 7, 9, 11, 13, 15];
        for (gain, target) in (1..=8).zip(expected_targets) {
            assert_eq!(settings.bands[target].gain_db, gain as f32);
        }
        assert_eq!(settings.bands[0].frequency_hz, 20.0);
        assert_eq!(settings.bands[15].gain_db, 8.0);
        assert!(settings
            .bands
            .windows(2)
            .all(|pair| { pair[0].frequency_hz <= pair[1].frequency_hz }));
    }

    #[test]
    fn electron_eq_json_round_trips_active_bands_and_rejects_malformed_input() {
        let mut settings = EqSettings {
            enabled: false,
            output_gain_db: -3.5,
            ..EqSettings::default()
        };
        for band in &mut settings.bands {
            band.active = false;
        }
        settings.bands[0] = EqBand::with_options(80.0, -4.0, 0.8, EqFilterType::HighPass, false)
            .with_slope(24)
            .with_active(true);
        settings.bands[5] = EqBand::with_options(1200.0, 5.5, 1.4, EqFilterType::Peaking, true)
            .with_slope(12)
            .with_active(true);
        settings.bands[9] = EqBand::with_options(9000.0, 2.0, 0.7, EqFilterType::HighShelf, false)
            .with_slope(36)
            .with_active(true);
        let document = eq_settings_to_external_json(settings);
        let restored = eq_settings_from_external_json(&document).unwrap();
        assert!(!restored.enabled);
        assert_eq!(restored.output_gain_db, -3.5);
        assert_eq!(restored.bands.iter().filter(|band| band.active).count(), 3);
        let high_pass = restored
            .bands
            .iter()
            .find(|band| band.frequency_hz == 80.0)
            .unwrap();
        let peaking = restored
            .bands
            .iter()
            .find(|band| band.frequency_hz == 1200.0)
            .unwrap();
        let high_shelf = restored
            .bands
            .iter()
            .find(|band| band.frequency_hz == 9000.0)
            .unwrap();
        assert_eq!(high_pass.filter_type, EqFilterType::HighPass);
        assert_eq!(peaking.gain_db, 5.5);
        assert_eq!(peaking.slope, 12);
        assert_eq!(peaking.q, 1.4);
        assert_eq!(high_shelf.filter_type, EqFilterType::HighShelf);

        let mut malformed = document.clone();
        malformed["slopes"][0] = serde_json::json!(268);
        assert!(eq_settings_from_external_json(&malformed).is_err());
        let mut mismatched = document;
        mismatched["q"].as_array_mut().unwrap().pop();
        assert!(eq_settings_from_external_json(&mismatched).is_err());
    }

    #[test]
    fn user_eq_preset_round_trips_all_band_parameters() {
        let mut settings = EqSettings {
            enabled: false,
            output_gain_db: -2.5,
            ..EqSettings::default()
        };
        settings.bands[4] = EqBand::with_options(330.0, 5.5, 0.72, EqFilterType::Notch, true)
            .with_slope(36)
            .with_active(false);
        let serialized = eq_settings_to_preferences(settings);
        let restored = eq_settings_from_preferences(&serialized);
        assert_eq!(restored, settings);
    }

    #[test]
    fn user_eq_presets_upsert_case_insensitively_and_delete() {
        let mut settings = EqSettings::default();
        settings.bands[8].gain_db = 4.0;
        let mut presets = serde_json::json!([]);
        upsert_eq_user_preset(&mut presets, "Night", settings).unwrap();
        settings.bands[8].gain_db = -3.0;
        upsert_eq_user_preset(&mut presets, "night", settings).unwrap();
        assert_eq!(presets.as_array().unwrap().len(), 1);
        assert_eq!(eq_user_preset_names(&presets), vec!["night"]);
        assert_eq!(
            eq_settings_from_preferences(&presets[0]).bands[8].gain_db,
            -3.0
        );
        assert!(remove_eq_user_preset(&mut presets, "NIGHT"));
        assert!(presets.as_array().unwrap().is_empty());
        assert!(!remove_eq_user_preset(&mut presets, "missing"));
    }

    #[test]
    fn user_eq_preset_names_ignore_malformed_and_empty_entries() {
        let presets = serde_json::json!([
            {"name":"Warm"},
            {"name":"  "},
            {"title":"legacy"},
            null
        ]);
        assert_eq!(eq_user_preset_names(&presets), vec!["Warm"]);
    }

    #[test]
    fn user_eq_presets_enforce_name_and_count_limits() {
        let settings = EqSettings::default();
        let mut presets = serde_json::json!([]);
        assert!(upsert_eq_user_preset(&mut presets, " ", settings).is_err());
        assert!(upsert_eq_user_preset(&mut presets, &"x".repeat(49), settings).is_err());
        for index in 0..32 {
            upsert_eq_user_preset(&mut presets, &format!("Preset {index}"), settings).unwrap();
        }
        assert!(upsert_eq_user_preset(&mut presets, "Preset 32", settings).is_err());
        // Updating an existing name remains possible at the limit.
        upsert_eq_user_preset(&mut presets, "preset 0", settings).unwrap();
    }
}
