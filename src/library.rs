use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const FAVORITES_ID: &str = "favorites";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalFileReport {
    pub tracked: usize,
    pub missing: usize,
    pub duplicate_references: usize,
}

fn local_path_identity(path: &str) -> String {
    let path = std::fs::canonicalize(path)
        .unwrap_or_else(|_| PathBuf::from(path))
        .to_string_lossy()
        .replace('\\', "/");
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path
    }
}

#[derive(Clone, Debug)]
pub struct LocalTrackCandidate {
    pub title: String,
    pub artist: String,
    pub duration: u64,
    pub path: String,
    pub cover_path: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    playlists: Vec<Value>,
}

impl Library {
    pub fn new(mut playlists: Vec<Value>) -> Self {
        for playlist in &mut playlists {
            if !playlist.is_object() {
                *playlist = json!({"id": Uuid::new_v4().to_string(), "title": "Без названия", "tracks": []});
            }
            if !playlist
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| !id.is_empty())
            {
                playlist["id"] = json!(Uuid::new_v4().to_string());
            }
            if !playlist
                .get("title")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("null"))
            {
                playlist["title"] = json!("Без названия");
            }
            if !playlist.get("tracks").is_some_and(Value::is_array) {
                playlist["tracks"] = json!([]);
            }
            if let Some(tracks) = playlist.get_mut("tracks").and_then(Value::as_array_mut) {
                for track in tracks {
                    if !track.is_object() {
                        *track = json!({});
                    }
                    if !track
                        .get("id")
                        .and_then(Value::as_str)
                        .is_some_and(|id| !id.is_empty())
                    {
                        track["id"] = json!(Uuid::new_v4().to_string());
                    }
                    if !track
                        .get("title")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("null"))
                    {
                        track["title"] = json!("Без названия");
                    }
                    if !track
                        .get("artist")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        track["artist"] = json!("Неизвестный исполнитель");
                    }
                }
            }
        }
        Self { playlists }
    }

    pub fn all(&self) -> &[Value] {
        &self.playlists
    }

    pub fn into_vec(self) -> Vec<Value> {
        self.playlists
    }

    pub fn ordered(&self) -> Vec<&Value> {
        let mut rows: Vec<(usize, &Value)> = self.playlists.iter().enumerate().collect();
        rows.sort_by(|(ai, a), (bi, b)| {
            let af = a.get("id").and_then(Value::as_str) == Some(FAVORITES_ID);
            let bf = b.get("id").and_then(Value::as_str) == Some(FAVORITES_ID);
            bf.cmp(&af)
                .then_with(|| {
                    b.get("isPinned")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                        .cmp(&a.get("isPinned").and_then(Value::as_bool).unwrap_or(false))
                })
                .then_with(|| {
                    let ao = a
                        .get("playlistOrder")
                        .and_then(Value::as_i64)
                        .unwrap_or(*ai as i64);
                    let bo = b
                        .get("playlistOrder")
                        .and_then(Value::as_i64)
                        .unwrap_or(*bi as i64);
                    ao.cmp(&bo)
                })
                .then_with(|| ai.cmp(bi))
        });
        rows.into_iter().map(|(_, p)| p).collect()
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.playlists
            .iter()
            .position(|p| p.get("id").and_then(Value::as_str) == Some(id))
    }

    /// Create a playlist from a snapshot of queue metadata. Track IDs are
    /// regenerated so the new playlist owns independent library entries.
    pub fn create_playlist_from_tracks(
        &mut self,
        title: &str,
        tracks: Vec<Value>,
    ) -> Option<String> {
        let title = title.trim();
        if title.is_empty() || tracks.is_empty() {
            return None;
        }
        let mut copied = Vec::with_capacity(tracks.len());
        for mut track in tracks {
            if !track.is_object() {
                continue;
            }
            let source_id = track.get("id").and_then(Value::as_str).unwrap_or_default();
            if source_id.is_empty() {
                continue;
            }
            track["id"] = json!(Uuid::new_v4().to_string());
            copied.push(track);
        }
        if copied.is_empty() {
            return None;
        }
        let id = self.create_playlist(title);
        let Some(index) = self.index(&id) else {
            return None;
        };
        self.playlists[index]["tracks"] = Value::Array(copied);
        Some(id)
    }

    pub fn create_playlist(&mut self, title: &str) -> String {
        let id = Uuid::new_v4().to_string();
        let title = if title.trim().is_empty() {
            "Новый плейлист"
        } else {
            title.trim()
        };
        let order = self
            .playlists
            .iter()
            .filter(|p| p.get("id").and_then(Value::as_str) != Some(FAVORITES_ID))
            .count() as i64;
        self.playlists
            .push(json!({"id": id, "title": title, "tracks": [], "playlistOrder": order}));
        self.reindex();
        id
    }

    pub fn set_remove_missing_on_sync(&mut self, id: &str, enabled: bool) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists[index]["removeMissingOnSync"] = json!(enabled);
        true
    }

    pub fn set_source_url(&mut self, id: &str, source_url: &str) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let Some(playlist) = self.playlists[index].as_object_mut() else {
            return false;
        };
        playlist.insert("sourceURL".to_owned(), json!(source_url));
        true
    }

    pub fn set_playlist_cover(&mut self, id: &str, path: &str) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists[index]["customCover"] = json!(path);
        true
    }

    pub fn reset_playlist_cover(&mut self, id: &str) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists[index]
            .as_object_mut()
            .is_some_and(|playlist| playlist.remove("customCover").is_some())
    }

    pub fn set_track_cover(&mut self, playlist_id: &str, track_id: &str, path: &str) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        track["customCoverPath"] = json!(path);
        true
    }

    pub fn reset_track_cover(&mut self, playlist_id: &str, track_id: &str) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        track
            .as_object_mut()
            .is_some_and(|track| track.remove("customCoverPath").is_some())
    }

    pub fn rename_playlist(&mut self, id: &str, title: &str) -> bool {
        if title.trim().is_empty() {
            return false;
        }
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists[index]["title"] = json!(title.trim());
        true
    }

    pub fn delete_playlist(&mut self, id: &str) -> bool {
        if id == FAVORITES_ID {
            return false;
        }
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists.remove(index);
        self.reindex();
        true
    }

    pub fn set_pinned(&mut self, id: &str, pinned: bool) -> bool {
        if id == FAVORITES_ID {
            return false;
        }
        let Some(index) = self.index(id) else {
            return false;
        };
        self.playlists[index]["isPinned"] = json!(pinned);
        self.reindex();
        true
    }

    pub fn move_playlist(&mut self, id: &str, offset: i32) -> bool {
        if id == FAVORITES_ID || offset == 0 {
            return false;
        }
        let ordered = self
            .ordered()
            .into_iter()
            .filter(|p| p.get("id").and_then(Value::as_str) != Some(FAVORITES_ID))
            .filter_map(|p| p.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect::<Vec<_>>();
        let Some(from) = ordered.iter().position(|value| value == id) else {
            return false;
        };
        let to = from as i32 + offset;
        if to < 0 || to >= ordered.len() as i32 {
            return false;
        }
        let Some(a) = self.index(&ordered[from]) else {
            return false;
        };
        let Some(b) = self.index(&ordered[to as usize]) else {
            return false;
        };
        let ap = self.playlists[a]
            .get("isPinned")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let bp = self.playlists[b]
            .get("isPinned")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if ap != bp {
            return false;
        }
        let moved = self.playlists.remove(a);
        let insert_at = self
            .index(&ordered[to as usize])
            .unwrap_or(self.playlists.len());
        self.playlists.insert(insert_at, moved);
        self.reindex();
        true
    }

    pub fn duplicate_playlist(&mut self, id: &str) -> Option<String> {
        let source = self.playlists.get(self.index(id)?).cloned()?;
        let new_id = Uuid::new_v4().to_string();
        let mut copy = source;
        copy["id"] = json!(new_id);
        let title = copy
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Плейлист");
        copy["title"] = json!(format!("{title} (копия)"));
        copy.as_object_mut()?.remove("isPinned");
        copy.as_object_mut()?.remove("playlistOrder");
        if let Some(tracks) = copy.get_mut("tracks").and_then(Value::as_array_mut) {
            for track in tracks {
                track["id"] = json!(Uuid::new_v4().to_string());
            }
        }
        self.playlists.push(copy);
        self.reindex();
        Some(new_id)
    }

    /// Copy or move track metadata between playlists. The application layer
    /// relocates managed offline audio and updates the destination path; external
    /// local files and shared artwork references remain untouched.
    pub fn transfer_track(
        &mut self,
        source_playlist_id: &str,
        track_id: &str,
        destination_playlist_id: &str,
        move_track: bool,
    ) -> Option<String> {
        if source_playlist_id == destination_playlist_id {
            return None;
        }
        let source_index = self.index(source_playlist_id)?;
        let destination_index = self.index(destination_playlist_id)?;
        let source_tracks = self.playlists[source_index]
            .get("tracks")
            .and_then(Value::as_array)?;
        let track_index = source_tracks
            .iter()
            .position(|track| track.get("id").and_then(Value::as_str) == Some(track_id))?;
        let mut track = source_tracks[track_index].clone();
        let key = provider_key(&track);
        let local_path = track
            .get("localPath")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let duplicate_id = self.playlists[destination_index]
            .get("tracks")
            .and_then(Value::as_array)
            .and_then(|tracks| {
                tracks.iter().find(|existing| {
                    (key != "unknown" && provider_key(existing) == key)
                        || local_path.as_deref().is_some_and(|path| {
                            existing.get("localPath").and_then(Value::as_str) == Some(path)
                        })
                })
            })
            .and_then(|existing| existing.get("id").and_then(Value::as_str))
            .map(str::to_owned);
        if let Some(duplicate_id) = duplicate_id {
            if move_track {
                self.playlists[source_index]["tracks"]
                    .as_array_mut()?
                    .remove(track_index);
                return Some(duplicate_id);
            }
            return None;
        }

        if move_track {
            self.playlists[source_index]["tracks"]
                .as_array_mut()?
                .remove(track_index);
        } else {
            track["id"] = json!(Uuid::new_v4().to_string());
        }
        let new_id = track.get("id").and_then(Value::as_str)?.to_owned();
        let destination_index = self.index(destination_playlist_id)?;
        self.playlists[destination_index]["tracks"]
            .as_array_mut()?
            .insert(0, track);
        Some(new_id)
    }

    pub fn delete_track(&mut self, playlist_id: &str, track_id: &str) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(tracks) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
        else {
            return false;
        };
        let before = tracks.len();
        tracks.retain(|t| t.get("id").and_then(Value::as_str) != Some(track_id));
        tracks.len() != before
    }

    pub fn update_track(
        &mut self,
        playlist_id: &str,
        track_id: &str,
        title: &str,
        artist: &str,
    ) -> bool {
        if title.trim().is_empty() {
            return false;
        }
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|t| t.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        track["title"] = json!(title.trim());
        track["artist"] = json!(if artist.trim().is_empty() {
            "Неизвестный исполнитель"
        } else {
            artist.trim()
        });
        true
    }

    /// Attach a completed provider download to the original library entry.
    /// Provider identity and all unknown metadata remain untouched.
    /// Attach an offline copy to a provider track. Kept as a dedicated API
    /// for download completion; relinking an existing file uses the broader
    /// propagation behavior below.
    pub fn clear_downloaded_path(&mut self, playlist_id: &str, track_id: &str) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        if !matches!(
            track.get("source").and_then(Value::as_str),
            Some("vk" | "yandex")
        ) {
            return false;
        }
        let removed = track
            .as_object_mut()
            .is_some_and(|track| track.remove("localPath").is_some());
        if let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
            .and_then(Value::as_object_mut)
        {
            track.remove("isOfflineDownload");
        }
        removed
    }

    pub fn referenced_asset_paths(&self) -> std::collections::HashSet<String> {
        let mut referenced = std::collections::HashSet::new();
        for playlist in &self.playlists {
            if let Some(path) = playlist.get("customCover").and_then(Value::as_str) {
                referenced.insert(path.to_owned());
            }
            if let Some(tracks) = playlist.get("tracks").and_then(Value::as_array) {
                for track in tracks {
                    for field in ["localPath", "coverPath", "customCoverPath"] {
                        if let Some(path) = track.get(field).and_then(Value::as_str) {
                            referenced.insert(path.to_owned());
                        }
                    }
                }
            }
        }
        referenced
    }

    pub fn path_is_referenced(&self, path: &str) -> bool {
        self.playlists.iter().any(|playlist| {
            let playlist_cover = playlist
                .get("customCover")
                .and_then(Value::as_str)
                .is_some_and(|value| value == path);
            let track_asset = playlist
                .get("tracks")
                .and_then(Value::as_array)
                .is_some_and(|tracks| {
                    tracks.iter().any(|track| {
                        ["localPath", "coverPath", "customCoverPath"]
                            .iter()
                            .any(|field| track.get(*field).and_then(Value::as_str) == Some(path))
                    })
                });
            playlist_cover || track_asset
        })
    }

    pub fn local_path_is_referenced(&self, path: &str) -> bool {
        self.playlists.iter().any(|playlist| {
            playlist
                .get("tracks")
                .and_then(Value::as_array)
                .is_some_and(|tracks| {
                    tracks
                        .iter()
                        .any(|track| track.get("localPath").and_then(Value::as_str) == Some(path))
                })
        })
    }

    pub fn set_downloaded_path(
        &mut self,
        playlist_id: &str,
        track_id: &str,
        local_path: &str,
        cover_path: Option<&str>,
    ) -> bool {
        self.relink_local_file(playlist_id, track_id, local_path, cover_path)
    }

    /// Update one cloned playlist entry without propagating the new cache
    /// location to other entries that still reference the original file.
    pub fn set_track_downloaded_path(
        &mut self,
        playlist_id: &str,
        track_id: &str,
        local_path: &str,
    ) -> bool {
        if local_path.trim().is_empty() {
            return false;
        }
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        track["localPath"] = json!(local_path);
        true
    }

    /// Relink a local file and propagate the new path to every reference that
    /// pointed at the same old file. This keeps duplicated playlist entries in
    /// sync while preserving provider IDs and all unrelated metadata.
    pub fn link_vk_track(
        &mut self,
        playlist_id: &str,
        track_id: &str,
        remote_track: &Value,
    ) -> bool {
        let Some(vk_audio_id) = remote_track
            .get("vkAudioId")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        else {
            return false;
        };
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
            .and_then(|tracks| {
                tracks
                    .iter_mut()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        track["source"] = json!("vk");
        track["vkAudioId"] = json!(vk_audio_id);
        if track
            .get("duration")
            .and_then(Value::as_u64)
            .is_none_or(|duration| duration == 0)
        {
            if let Some(duration) = remote_track.get("duration").and_then(Value::as_u64) {
                track["duration"] = json!(duration);
            }
        }
        if track
            .get("coverURL")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            if let Some(cover) = remote_track
                .get("coverURL")
                .and_then(Value::as_str)
                .filter(|cover| !cover.trim().is_empty())
            {
                track["coverURL"] = json!(cover);
            }
        }
        true
    }

    pub fn relink_local_file(
        &mut self,
        playlist_id: &str,
        track_id: &str,
        local_path: &str,
        cover_path: Option<&str>,
    ) -> bool {
        if local_path.trim().is_empty() {
            return false;
        }
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(track) = self.playlists[index]
            .get("tracks")
            .and_then(Value::as_array)
            .and_then(|tracks| {
                tracks
                    .iter()
                    .find(|track| track.get("id").and_then(Value::as_str) == Some(track_id))
            })
        else {
            return false;
        };
        let old_path = track
            .get("localPath")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let old_identity = old_path.as_deref().map(local_path_identity);
        let new_path = local_path.to_owned();
        let mut updated = false;

        for playlist in &mut self.playlists {
            let is_selected_playlist =
                playlist.get("id").and_then(Value::as_str) == Some(playlist_id);
            let Some(tracks) = playlist.get_mut("tracks").and_then(Value::as_array_mut) else {
                continue;
            };
            for track in tracks {
                let matches = is_selected_playlist
                    && track.get("id").and_then(Value::as_str) == Some(track_id);
                let same_file = old_identity.as_ref().is_some_and(|identity| {
                    track
                        .get("localPath")
                        .and_then(Value::as_str)
                        .is_some_and(|path| local_path_identity(path) == *identity)
                });
                if matches || same_file {
                    track["localPath"] = json!(new_path);
                    if let Some(cover) = cover_path.filter(|value| !value.trim().is_empty()) {
                        track["coverPath"] = json!(cover);
                    }
                    updated = true;
                }
            }
        }
        updated
    }

    pub fn move_track(&mut self, playlist_id: &str, track_id: &str, offset: i32) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(tracks) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
        else {
            return false;
        };
        let Some(from) = tracks
            .iter()
            .position(|t| t.get("id").and_then(Value::as_str) == Some(track_id))
        else {
            return false;
        };
        let to = from as i32 + offset;
        if to < 0 || to >= tracks.len() as i32 {
            return false;
        }
        let track = tracks.remove(from);
        tracks.insert(to as usize, track);
        true
    }

    pub fn sort_tracks(&mut self, playlist_id: &str, mode: &str) -> bool {
        let Some(index) = self.index(playlist_id) else {
            return false;
        };
        let Some(tracks) = self.playlists[index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
        else {
            return false;
        };
        match mode {
            "reverse" => tracks.reverse(),
            "title" => tracks.sort_by(|a, b| {
                text(a, "title")
                    .to_lowercase()
                    .cmp(&text(b, "title").to_lowercase())
            }),
            "artist" => tracks.sort_by(|a, b| {
                text(a, "artist")
                    .to_lowercase()
                    .cmp(&text(b, "artist").to_lowercase())
            }),
            "duration" => tracks
                .sort_by_key(|t| t.get("duration").and_then(Value::as_f64).unwrap_or(0.0) as i64),
            _ => return false,
        }
        true
    }

    pub fn toggle_favorite(&mut self, source_playlist_id: &str, track_id: &str) -> Option<bool> {
        let source_index = self.index(source_playlist_id)?;
        let track = self.playlists[source_index]
            .get("tracks")?
            .as_array()?
            .iter()
            .find(|t| t.get("id").and_then(Value::as_str) == Some(track_id))?
            .clone();
        let key = favorite_key(&track);
        if self.index(FAVORITES_ID).is_none() {
            self.playlists.insert(
                0,
                json!({"id": FAVORITES_ID, "title": "Избранное", "tracks": []}),
            );
        }
        let fav_index = self.index(FAVORITES_ID)?;
        let existing = self.playlists[fav_index]
            .get("tracks")?
            .as_array()?
            .iter()
            .position(|t| favorite_key(t) == key);
        if let Some(position) = existing {
            self.playlists[fav_index]["tracks"]
                .as_array_mut()?
                .remove(position);
            Some(false)
        } else {
            let mut copy = track;
            copy["id"] = json!(Uuid::new_v4().to_string());
            copy["addedManually"] = json!(true);
            self.playlists[fav_index]["tracks"]
                .as_array_mut()?
                .insert(0, copy);
            Some(true)
        }
    }

    /// Create or reuse the special playlist used for individually imported files.
    pub fn singles_id(&mut self) -> String {
        if let Some(id) = self
            .playlists
            .iter()
            .find(|p| p.get("isSinglesBucket").and_then(Value::as_bool) == Some(true))
            .and_then(|p| p.get("id"))
            .and_then(Value::as_str)
        {
            return id.to_owned();
        }
        let id = self.create_playlist("Отдельные треки");
        if let Some(index) = self.index(&id) {
            self.playlists[index]["isSinglesBucket"] = json!(true);
        }
        id
    }

    /// Add imported local tracks without copying or taking ownership of source audio.
    /// Re-importing the same canonical path into one playlist is idempotent.
    /// Add VK/Yandex entries while preserving provider IDs and metadata.
    /// Re-importing the same provider item into a playlist is idempotent.
    pub fn add_provider_tracks(&mut self, playlist_id: &str, tracks: Vec<Value>) -> usize {
        let Some(index) = self.index(playlist_id) else {
            return 0;
        };
        let existing = self.playlists[index]
            .get("tracks")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(provider_key)
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        let mut seen = existing;
        let mut added = Vec::new();
        for mut track in tracks {
            if !track.is_object() {
                continue;
            }
            let key = provider_key(&track);
            if key == "unknown" || !seen.insert(key) {
                continue;
            }
            if track.get("id").and_then(Value::as_str).is_none() {
                track["id"] = json!(Uuid::new_v4().to_string());
            }
            if track
                .get("title")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
            {
                track["title"] = json!("Без названия");
            }
            if track
                .get("artist")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
            {
                track["artist"] = json!("Неизвестный исполнитель");
            }
            added.push(track);
        }
        let count = added.len();
        if count > 0 {
            self.playlists[index]["tracks"]
                .as_array_mut()
                .expect("normalized track array")
                .extend(added);
        }
        count
    }

    /// Reconcile a provider playlist snapshot while retaining local-only metadata.
    /// Remote entries are emitted in provider order; manual/local additions stay at the end.
    pub fn sync_provider_tracks(
        &mut self,
        playlist_id: &str,
        incoming: Vec<Value>,
        remove_missing: bool,
        match_source_order: bool,
    ) -> SyncReport {
        let Some(index) = self.index(playlist_id) else {
            return SyncReport::default();
        };
        let existing = self.playlists[index]
            .get("tracks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut existing_order = Vec::new();
        let mut existing_by_key = HashMap::new();
        let mut manual = Vec::new();
        for track in existing {
            let source = text(&track, "source");
            let is_manual = source == "local"
                || track.get("addedManually").and_then(Value::as_bool) == Some(true)
                || provider_key(&track) == "unknown";
            if is_manual {
                // Local/manual additions are user-owned library data. A provider
                // snapshot must never delete them.
                manual.push(track);
                continue;
            }
            let key = sync_provider_key(&track);
            if key != "unknown" {
                if !existing_by_key.contains_key(&key) {
                    existing_order.push(key.clone());
                }
                existing_by_key.insert(key, track);
            }
        }

        let mut report = SyncReport::default();
        let mut remote_order = Vec::with_capacity(incoming.len());
        let mut seen = std::collections::HashSet::new();
        for mut remote in incoming {
            if !remote.is_object() {
                continue;
            }
            let key = sync_provider_key(&remote);
            if key == "unknown" || !seen.insert(key.clone()) {
                continue;
            }
            if let Some(mut old) = existing_by_key.remove(&key) {
                if let (Some(old_map), Some(new_map)) = (old.as_object_mut(), remote.as_object()) {
                    for (field, value) in new_map {
                        // Never let an incomplete provider response erase the
                        // user's offline audio or custom artwork references.
                        if field != "id"
                            && !matches!(
                                field.as_str(),
                                "localPath" | "isOfflineDownload" | "coverPath" | "customCoverPath"
                            )
                            && !value.is_null()
                        {
                            old_map.insert(field.clone(), value.clone());
                        }
                    }
                }
                remote_order.push((key, old));
            } else {
                if remote.get("id").and_then(Value::as_str).is_none() {
                    remote["id"] = json!(Uuid::new_v4().to_string());
                }
                remote_order.push((key, remote));
                report.added += 1;
            }
        }

        let mut reconciled =
            Vec::with_capacity(remote_order.len() + existing_by_key.len() + manual.len());
        if match_source_order {
            reconciled.extend(remote_order.into_iter().map(|(_, track)| track));
            if remove_missing {
                report.removed = existing_by_key.len();
            } else {
                reconciled.extend(
                    existing_order
                        .into_iter()
                        .filter_map(|key| existing_by_key.remove(&key)),
                );
            }
        } else {
            let mut leading = Vec::new();
            let mut pending_after = HashMap::<String, Vec<Value>>::new();
            let mut last_existing_key: Option<String> = None;
            let mut updated_by_key = HashMap::new();
            for (key, track) in remote_order {
                if existing_order
                    .iter()
                    .any(|existing_key| existing_key == &key)
                {
                    last_existing_key = Some(key.clone());
                    updated_by_key.insert(key, track);
                } else if let Some(anchor) = last_existing_key.as_ref() {
                    pending_after.entry(anchor.clone()).or_default().push(track);
                } else {
                    leading.push(track);
                }
            }
            reconciled.extend(leading);
            for key in existing_order {
                if let Some(track) = updated_by_key.remove(&key) {
                    reconciled.push(track);
                    if let Some(inserted) = pending_after.remove(&key) {
                        reconciled.extend(inserted);
                    }
                } else if let Some(track) = existing_by_key.remove(&key) {
                    if !remove_missing {
                        reconciled.push(track);
                    } else {
                        report.removed += 1;
                    }
                }
            }
            // Every retained entry was emitted in the original sequence above;
            // do not append HashMap values because that would make order unstable.
            if remove_missing {
                report.removed += existing_by_key.len();
            }
        }
        reconciled.extend(manual);
        self.playlists[index]["tracks"] = Value::Array(reconciled);
        report
    }

    pub fn add_local_tracks(&mut self, playlist_id: &str, tracks: Vec<Value>) -> usize {
        let Some(index) = self.index(playlist_id) else {
            return 0;
        };
        let existing = self.playlists[index]
            .get("tracks")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|track| track.get("localPath").and_then(Value::as_str))
                    .map(local_path_identity)
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        let mut seen = existing;
        let mut added = Vec::new();
        for mut track in tracks {
            let Some(path) = track.get("localPath").and_then(Value::as_str) else {
                continue;
            };
            if !seen.insert(local_path_identity(path)) {
                continue;
            }
            if !track.is_object() {
                continue;
            }
            if track.get("id").and_then(Value::as_str).is_none() {
                track["id"] = json!(Uuid::new_v4().to_string());
            }
            if track.get("source").and_then(Value::as_str).is_none() {
                track["source"] = json!("local");
            }
            if track
                .get("title")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
            {
                track["title"] = json!("Без названия");
            }
            if track
                .get("artist")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
            {
                track["artist"] = json!("Неизвестный исполнитель");
            }
            added.push(track);
        }
        let count = added.len();
        if count > 0 {
            self.playlists[index]["tracks"]
                .as_array_mut()
                .expect("normalized track array")
                .splice(0..0, added);
        }
        count
    }

    /// Inspect local media references without mutating the library.
    pub fn local_file_report(&self) -> LocalFileReport {
        let mut report = LocalFileReport::default();
        let mut seen = std::collections::HashSet::new();
        for track in self.playlists.iter().flat_map(|playlist| {
            playlist
                .get("tracks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        }) {
            let Some(path) = track.get("localPath").and_then(Value::as_str) else {
                if track.get("source").and_then(Value::as_str) == Some("local") {
                    report.tracked += 1;
                    report.missing += 1;
                }
                continue;
            };
            if path.trim().is_empty() {
                if track.get("source").and_then(Value::as_str) == Some("local") {
                    report.tracked += 1;
                    report.missing += 1;
                }
                continue;
            }
            report.tracked += 1;
            if !std::path::Path::new(path).is_file() {
                report.missing += 1;
            }
            if !seen.insert(local_path_identity(path)) {
                report.duplicate_references += 1;
            }
        }
        report
    }

    /// Repair missing local tracks using a unique strict or relaxed match
    /// against files already present elsewhere in the library.
    pub fn auto_match_from_library(&mut self, playlist_id: &str) -> usize {
        let Some(target_index) = self.index(playlist_id) else {
            return 0;
        };
        let mut candidates_by_path = HashMap::<PathBuf, LocalTrackCandidate>::new();
        for (index, playlist) in self.playlists.iter().enumerate() {
            if index == target_index {
                continue;
            }
            let Some(tracks) = playlist.get("tracks").and_then(Value::as_array) else {
                continue;
            };
            for track in tracks {
                if track.get("source").and_then(Value::as_str) != Some("local") {
                    continue;
                }
                let Some(path) = track
                    .get("localPath")
                    .and_then(Value::as_str)
                    .filter(|path| Path::new(path).is_file())
                else {
                    continue;
                };
                candidates_by_path
                    .entry(PathBuf::from(path))
                    .or_insert_with(|| LocalTrackCandidate {
                        title: text(track, "title").to_owned(),
                        artist: text(track, "artist").to_owned(),
                        duration: track.get("duration").and_then(Value::as_u64).unwrap_or(0),
                        path: path.to_owned(),
                        cover_path: track
                            .get("customCoverPath")
                            .or_else(|| track.get("coverPath"))
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    });
            }
        }
        let candidates = candidates_by_path.into_values().collect::<Vec<_>>();
        let Some(tracks) = self.playlists[target_index]
            .get_mut("tracks")
            .and_then(Value::as_array_mut)
        else {
            return 0;
        };
        let mut matched = 0;
        for track in tracks {
            if track.get("source").and_then(Value::as_str) != Some("local")
                || track
                    .get("localPath")
                    .and_then(Value::as_str)
                    .is_some_and(|path| Path::new(path).is_file())
            {
                continue;
            }
            let Some(candidate) = unique_local_match(track, &candidates) else {
                continue;
            };
            track["localPath"] = json!(candidate.path);
            if let Some(cover) = candidate.cover_path.as_deref() {
                track["coverPath"] = json!(cover);
            }
            matched += 1;
        }
        matched
    }

    /// Relink missing local references to files discovered in a selected folder.
    /// Strict metadata matches are preferred; relaxed title matches require a
    /// unique candidate within three seconds of the original duration.
    pub fn relink_missing_local_files(&mut self, candidates: &[LocalTrackCandidate]) -> usize {
        let mut unique_candidates = HashMap::<PathBuf, LocalTrackCandidate>::new();
        for candidate in candidates {
            unique_candidates
                .entry(PathBuf::from(&candidate.path))
                .or_insert_with(|| candidate.clone());
        }
        let candidates = unique_candidates.into_values().collect::<Vec<_>>();
        let mut repaired = 0;
        for playlist in &mut self.playlists {
            let Some(tracks) = playlist.get_mut("tracks").and_then(Value::as_array_mut) else {
                continue;
            };
            for track in tracks {
                let source = text(track, "source");
                let provider_playable = match source {
                    "vk" => !text(track, "vkAudioId").is_empty(),
                    "yandex" => {
                        !text(track, "ymId").is_empty() || !text(track, "yandexId").is_empty()
                    }
                    "spotify" => !text(track, "spotifyID").is_empty(),
                    _ => false,
                };
                if provider_playable {
                    continue;
                }
                if track
                    .get("localPath")
                    .and_then(Value::as_str)
                    .is_some_and(|path| Path::new(path).is_file())
                {
                    continue;
                }
                if source != "local" && track.get("localPath").is_none() {
                    continue;
                }
                let Some(candidate) = unique_local_match(track, &candidates) else {
                    continue;
                };
                track["localPath"] = json!(candidate.path);
                if let Some(cover) = candidate.cover_path.as_deref() {
                    track["coverPath"] = json!(cover);
                }
                repaired += 1;
            }
        }
        repaired
    }

    pub fn create_folder_playlist(&mut self, title: &str, tracks: Vec<Value>) -> Option<String> {
        if tracks.is_empty() {
            return None;
        }
        let id = self.create_playlist(title);
        self.add_local_tracks(&id, tracks);
        Some(id)
    }

    fn reindex(&mut self) {
        let ids = self
            .ordered()
            .into_iter()
            .filter(|p| p.get("id").and_then(Value::as_str) != Some(FAVORITES_ID))
            .filter_map(|p| p.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect::<Vec<_>>();
        for (order, id) in ids.iter().enumerate() {
            if let Some(index) = self.index(id) {
                self.playlists[index]["playlistOrder"] = json!(order as i64);
            }
        }
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn matcher_fold(value: &str) -> String {
    value
        .replace('ё', "е")
        .replace('Ё', "Е")
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn matcher_edition_title(value: &str) -> String {
    let mut cleaned = String::with_capacity(value.len());
    let mut depth = 0usize;
    for character in value.chars() {
        match character {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(character),
            _ => {}
        }
    }
    matcher_fold(&cleaned)
}

fn matcher_relaxed_title(value: &str) -> String {
    // This broader fallback removes featured-artist suffixes only after the
    // edition-normalized exact title tier has been exhausted.
    let main_title = value
        .split_whitespace()
        .take_while(|token| {
            let marker = token.trim_matches(|character: char| !character.is_alphanumeric());
            !matches!(marker.to_lowercase().as_str(), "feat" | "ft" | "featuring")
        })
        .collect::<Vec<_>>()
        .join(" ");
    matcher_fold(&main_title)
}

fn matcher_duration_close(left: u64, right: u64) -> bool {
    left == 0 || right == 0 || left.abs_diff(right) <= 3
}

fn unique_local_match<'a>(
    track: &Value,
    candidates: &'a [LocalTrackCandidate],
) -> Option<&'a LocalTrackCandidate> {
    let title = text(track, "title");
    let artist = text(track, "artist");
    if title.trim().is_empty() {
        return None;
    }
    let duration = track.get("duration").and_then(Value::as_u64).unwrap_or(0);
    let strict_key = format!("{}|{}", matcher_fold(artist), matcher_fold(title));
    let strict = candidates
        .iter()
        .filter(|candidate| {
            format!(
                "{}|{}",
                matcher_fold(&candidate.artist),
                matcher_fold(&candidate.title)
            ) == strict_key
                && matcher_duration_close(duration, candidate.duration)
        })
        .collect::<Vec<_>>();
    if strict.len() == 1 {
        return strict.first().copied();
    }
    if strict.len() > 1 {
        return None;
    }
    // Prefer equivalent edition suffixes (for example "(Remastered)" and
    // "[Remastered]") over broad featured-artist title matching. This avoids
    // treating a different track with the same base title as an ambiguity.
    let edition_title = matcher_edition_title(title);
    let edition_matches = candidates
        .iter()
        .filter(|candidate| {
            matcher_edition_title(&candidate.title) == edition_title
                && matcher_duration_close(duration, candidate.duration)
        })
        .collect::<Vec<_>>();
    if edition_matches.len() == 1 {
        return edition_matches.first().copied();
    }
    if !edition_matches.is_empty() {
        return None;
    }

    let relaxed_title = matcher_relaxed_title(title);
    let relaxed = candidates
        .iter()
        .filter(|candidate| {
            matcher_relaxed_title(&candidate.title) == relaxed_title
                && matcher_duration_close(duration, candidate.duration)
        })
        .collect::<Vec<_>>();
    (relaxed.len() == 1).then(|| relaxed[0])
}

fn provider_key(track: &Value) -> String {
    if let Some(id) = track.get("vkAudioId").and_then(Value::as_str) {
        return format!("vk:{id}");
    }
    if let Some(id) = track.get("ymId").and_then(Value::as_str) {
        return format!("yandex:{id}");
    }
    "unknown".to_owned()
}

fn sync_provider_key(track: &Value) -> String {
    if let Some(id) = track.get("vkAudioId").and_then(Value::as_str) {
        let stable = id.split('_').take(2).collect::<Vec<_>>().join("_");
        return format!("vk:{stable}");
    }
    if let Some(id) = track.get("ymId").and_then(Value::as_str) {
        return format!("yandex:{id}");
    }
    "unknown".to_owned()
}

fn favorite_key(track: &Value) -> String {
    if let Some(id) = track.get("vkAudioId").and_then(Value::as_str) {
        return format!("vk:{}", id.split('_').take(2).collect::<Vec<_>>().join("_"));
    }
    for (field, prefix) in [("ymId", "ym"), ("spotifyID", "spotify")] {
        if let Some(id) = track.get(field).and_then(Value::as_str) {
            return format!("{prefix}:{id}");
        }
    }
    format!(
        "meta:{}|{}|{}",
        text(track, "artist").to_lowercase(),
        text(track, "title").to_lowercase(),
        track.get("duration").and_then(Value::as_i64).unwrap_or(0)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Library {
        Library::new(vec![
            json!({"id":"p1","title":"One","tracks":[{"id":"t1","title":"Z","artist":"B","duration":30,"future":"kept"},{"id":"t2","title":"A","artist":"A","duration":10}]}),
            json!({"id":"p2","title":"Two","tracks":[]}),
        ])
    }

    #[test]
    fn queue_snapshot_preserves_repeated_entries_with_independent_track_ids() {
        let mut library = Library::new(vec![]);
        let source_id = library.create_playlist("Source");
        library.add_local_tracks(
            &source_id,
            vec![json!({
                "id": "track-a",
                "title": "Track A",
                "artist": "Artist",
                "localPath": "C:/music/a.flac",
                "customField": "preserved"
            })],
        );
        let source = library
            .all()
            .iter()
            .find(|playlist| playlist["id"] == source_id)
            .unwrap()["tracks"][0]
            .clone();
        let created = library
            .create_playlist_from_tracks(" Queue snapshot ", vec![source.clone(), source])
            .unwrap();
        let snapshot = library
            .all()
            .iter()
            .find(|playlist| playlist["id"] == created)
            .unwrap();
        let copied = snapshot["tracks"].as_array().unwrap();
        assert_eq!(snapshot["title"], "Queue snapshot");
        assert_eq!(copied.len(), 2);
        assert_ne!(copied[0]["id"], "track-a");
        assert_ne!(copied[1]["id"], "track-a");
        assert_ne!(copied[0]["id"], copied[1]["id"]);
        assert_eq!(copied[0]["localPath"], "C:/music/a.flac");
        assert_eq!(copied[0]["customField"], "preserved");
    }

    #[test]
    fn local_import_deduplicates_canonical_file_paths() {
        let directory = tempfile::tempdir().unwrap();
        let audio = directory.path().join("song.mp3");
        std::fs::write(&audio, b"audio").unwrap();
        let alias = directory.path().join(".").join("song.mp3");
        let mut lib = sample();
        let make_track = |path: &std::path::Path, id: &str| json!({"id":id,"source":"local","title":"Song","artist":"Artist","localPath":path});
        assert_eq!(
            lib.add_local_tracks("p1", vec![make_track(&audio, "a"), make_track(&alias, "b")]),
            1
        );
    }

    #[test]
    fn local_file_report_counts_missing_and_duplicate_references() {
        let directory = tempfile::tempdir().unwrap();
        let audio = directory.path().join("present.mp3");
        std::fs::write(&audio, b"audio").unwrap();
        let lib = Library::new(vec![json!({
            "id":"p1","title":"Local","tracks":[
                {"id":"a","localPath":audio},
                {"id":"b","localPath":audio},
                {"id":"c","localPath":directory.path().join("missing.mp3")}
            ]
        })]);
        let report = lib.local_file_report();
        assert_eq!(report.tracked, 3);
        assert_eq!(report.missing, 1);
        assert_eq!(report.duplicate_references, 1);
    }

    #[test]
    fn local_file_report_counts_tracks_without_a_path_as_missing() {
        let lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"a","source":"local","title":"Missing path"},
                {"id":"b","source":"vk","vkAudioId":"-1_2"}
            ]
        })]);
        let report = lib.local_file_report();
        assert_eq!(report.tracked, 1);
        assert_eq!(report.missing, 1);
    }

    #[test]
    fn auto_match_from_library_repairs_only_unique_title_artist_matches() {
        let directory = tempfile::tempdir().unwrap();
        let unique = directory.path().join("unique.mp3");
        let duplicate_a = directory.path().join("duplicate-a.mp3");
        let duplicate_b = directory.path().join("duplicate-b.mp3");
        std::fs::write(&unique, b"audio").unwrap();
        std::fs::write(&duplicate_a, b"audio").unwrap();
        std::fs::write(&duplicate_b, b"audio").unwrap();
        let mut lib = Library::new(vec![
            json!({
                "id":"target",
                "tracks":[
                    {"id":"unique","source":"local","title":"A Song","artist":"An Artist","localPath":"missing-unique.mp3"},
                    {"id":"ambiguous","source":"local","title":"Same Song","artist":"Same Artist","localPath":"missing-ambiguous.mp3"}
                ]
            }),
            json!({"id":"source-a","tracks":[
                {"id":"a","source":"local","title":"a song","artist":"an artist","localPath":unique}
            ]}),
            json!({"id":"source-b","tracks":[
                {"id":"b1","source":"local","title":"Same Song","artist":"Same Artist","localPath":duplicate_a},
                {"id":"b2","source":"local","title":"Same Song","artist":"Same Artist","localPath":duplicate_b}
            ]}),
        ]);

        assert_eq!(lib.auto_match_from_library("target"), 1);
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(tracks[0]["localPath"], unique.to_string_lossy().as_ref());
        assert_eq!(tracks[1]["localPath"], "missing-ambiguous.mp3");
    }

    #[test]
    fn missing_local_files_are_repaired_only_when_metadata_match_is_unique() {
        let directory = tempfile::tempdir().unwrap();
        let recovered = directory.path().join("recovered.mp3");
        std::fs::write(&recovered, b"audio").unwrap();
        let mut lib = Library::new(vec![json!({
            "id":"p1","title":"Local","tracks":[
                {"id":"a","title":"Song","artist":"Artist","localPath":"Z:/old/song.mp3","providerId":"keep"},
                {"id":"b","title":"Ambiguous","artist":"Artist","localPath":"Z:/old/ambiguous.mp3"}
            ]
        })]);
        let candidates = vec![
            LocalTrackCandidate {
                title: "Song".to_owned(),
                artist: "Artist".to_owned(),
                duration: 180,
                path: recovered.to_string_lossy().into_owned(),
                cover_path: Some("cover.jpg".to_owned()),
            },
            LocalTrackCandidate {
                title: "Ambiguous".to_owned(),
                artist: "Artist".to_owned(),
                duration: 180,
                path: "one.mp3".to_owned(),
                cover_path: None,
            },
            LocalTrackCandidate {
                title: "Ambiguous".to_owned(),
                artist: "Artist".to_owned(),
                duration: 180,
                path: "two.mp3".to_owned(),
                cover_path: None,
            },
        ];
        assert_eq!(lib.relink_missing_local_files(&candidates), 1);
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(
            tracks[0]["localPath"],
            json!(recovered.to_string_lossy().to_string())
        );
        assert_eq!(tracks[0]["coverPath"], json!("cover.jpg"));
        assert_eq!(tracks[0]["providerId"], json!("keep"));
        assert_eq!(tracks[1]["localPath"], json!("Z:/old/ambiguous.mp3"));
    }

    #[test]
    fn linking_vk_audio_preserves_track_metadata_and_fills_missing_fields() {
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"local","source":"local","title":"My title","artist":"My artist","duration":0}
            ]
        })]);
        let remote = json!({
            "vkAudioId":"-123_456_key",
            "duration":211,
            "coverURL":"https://vk.example/cover.jpg",
            "title":"Different remote title"
        });
        assert!(lib.link_vk_track("p1", "local", &remote));
        let track = &lib.all()[0]["tracks"][0];
        assert_eq!(track["vkAudioId"], "-123_456_key");
        assert_eq!(track["duration"], 211);
        assert_eq!(track["coverURL"], "https://vk.example/cover.jpg");
        assert_eq!(track["title"], "My title");
        assert_eq!(track["source"], "vk");
    }

    #[test]
    fn relink_uses_relaxed_titles_but_rejects_duration_mismatches() {
        let directory = tempfile::tempdir().unwrap();
        let recovered = directory.path().join("remastered.mp3");
        std::fs::write(&recovered, b"audio").unwrap();
        let mut lib = Library::new(vec![json!({
            "id":"p1","tracks":[
                {"id":"a","source":"local","title":"Song (Remastered)","artist":"Original Artist","duration":180,"localPath":"missing-a.mp3"},
                {"id":"b","source":"local","title":"Song","artist":"Other Artist","duration":240,"localPath":"missing-b.mp3"}
            ]
        })]);
        let candidates = vec![
            LocalTrackCandidate {
                title: "Song [Remastered]".into(),
                artist: "Different Artist".into(),
                duration: 182,
                path: recovered.to_string_lossy().into_owned(),
                cover_path: None,
            },
            LocalTrackCandidate {
                title: "Song feat. Guest".into(),
                artist: "Other Artist".into(),
                duration: 180,
                path: "wrong-duration.mp3".into(),
                cover_path: None,
            },
        ];

        assert_eq!(lib.relink_missing_local_files(&candidates), 1);
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(tracks[0]["localPath"], recovered.to_string_lossy().as_ref());
        assert_eq!(tracks[1]["localPath"], "missing-b.mp3");
    }

    #[test]
    fn create_rename_delete_playlist() {
        let mut lib = sample();
        let id = lib.create_playlist(" New ");
        assert_eq!(lib.all().last().unwrap()["title"], "New");
        assert!(lib.rename_playlist(&id, "Renamed"));
        assert_eq!(lib.all().last().unwrap()["title"], "Renamed");
        assert!(lib.delete_playlist(&id));
        assert!(!lib.delete_playlist(FAVORITES_ID));
    }

    #[test]
    fn provider_import_preserves_source_metadata_and_deduplicates_by_provider_id() {
        let mut lib = sample();
        let track = json!({"source":"yandex","ymId":"77","title":"Song","artist":"Artist","coverURL":"https://img.example/cover"});
        assert_eq!(lib.add_provider_tracks("p1", vec![track.clone(), track]), 1);
        let imported = &lib.all()[0]["tracks"][2];
        assert_eq!(imported["source"], "yandex");
        assert_eq!(imported["ymId"], "77");
        assert_eq!(imported["coverURL"], "https://img.example/cover");
        assert!(imported["id"].as_str().is_some());
    }

    #[test]
    fn relinking_a_shared_local_file_updates_all_references_and_preserves_provider_data() {
        let directory = tempfile::tempdir().unwrap();
        let old_path = directory.path().join("missing.mp3");
        let new_path = directory.path().join("restored.mp3");
        let mut lib = Library::new(vec![
            json!({"id":"p1","tracks":[
                {"id":"t1","localPath":old_path,"source":"yandex","ymId":"42","future":true}
            ]}),
            json!({"id":"p2","tracks":[
                {"id":"t2","localPath":old_path,"source":"yandex","ymId":"42"}
            ]}),
        ]);

        assert!(lib.relink_local_file("p1", "t1", new_path.to_str().unwrap(), Some("cover.jpg")));
        for playlist in lib.all() {
            let track = &playlist["tracks"][0];
            assert_eq!(track["localPath"], new_path.to_str().unwrap());
            assert_eq!(track["coverPath"], "cover.jpg");
            assert_eq!(track["source"], "yandex");
            assert_eq!(track["ymId"], "42");
        }
        assert_eq!(lib.all()[0]["tracks"][0]["future"], true);
    }

    #[test]
    fn provider_sync_preserves_offline_metadata_and_inserts_new_tracks_in_source_order() {
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"local-a","source":"yandex","ymId":"1","title":"Old title","artist":"Artist","localPath":"cache/a.mp3","isOfflineDownload":true,"customCoverPath":"covers/a.png","futureField":"keep"},
                {"id":"local-b","source":"yandex","ymId":"2","title":"Second","artist":"Artist"},
                {"id":"manual","source":"local","title":"Manual","artist":"Artist","addedManually":true}
            ]
        })]);

        let report = lib.sync_provider_tracks(
            "p1",
            vec![
                json!({"source":"yandex","ymId":"1","title":"Updated title","artist":"Artist"}),
                json!({"source":"yandex","ymId":"3","title":"New track","artist":"Artist"}),
                json!({"source":"yandex","ymId":"2","title":"Second updated","artist":"Artist"}),
            ],
            false,
            true,
        );

        assert_eq!(
            report,
            SyncReport {
                added: 1,
                removed: 0
            }
        );
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 4);
        assert_eq!(tracks[0]["id"], "local-a");
        assert_eq!(tracks[0]["title"], "Updated title");
        assert_eq!(tracks[0]["localPath"], "cache/a.mp3");
        assert_eq!(tracks[0]["isOfflineDownload"], true);
        assert_eq!(tracks[0]["customCoverPath"], "covers/a.png");
        assert_eq!(tracks[0]["futureField"], "keep");
        assert_eq!(tracks[1]["ymId"], "3");
        assert_eq!(tracks[2]["id"], "local-b");
        assert_eq!(tracks[2]["title"], "Second updated");
        assert_eq!(tracks[3]["id"], "manual");
    }

    #[test]
    fn provider_sync_preserves_existing_order_without_source_order_and_keeps_offline_path_on_null()
    {
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"first","source":"yandex","ymId":"1","title":"First","localPath":"cache/first.mp3"},
                {"id":"second","source":"yandex","ymId":"2","title":"Second"},
                {"id":"manual","source":"local","title":"Manual"}
            ]
        })]);

        let report = lib.sync_provider_tracks(
            "p1",
            vec![
                json!({"source":"yandex","ymId":"2","title":"Second updated"}),
                json!({"source":"yandex","ymId":"3","title":"Inserted after second"}),
                json!({"source":"yandex","ymId":"1","title":"First updated","localPath":null}),
            ],
            false,
            false,
        );

        assert_eq!(report.added, 1);
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(tracks[0]["id"], "first");
        assert_eq!(tracks[0]["title"], "First updated");
        assert_eq!(tracks[0]["localPath"], "cache/first.mp3");
        assert_eq!(tracks[1]["id"], "second");
        assert_eq!(tracks[2]["ymId"], "3");
        assert_eq!(tracks[3]["id"], "manual");
    }

    #[test]
    fn provider_sync_can_remove_missing_remote_tracks_but_keeps_manual_additions() {
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"keep","source":"vk","vkAudioId":"-10_1_oldkey","title":"Keep","artist":"Artist"},
                {"id":"remove","source":"yandex","ymId":"2","title":"Remove","artist":"Artist"},
                {"id":"manual","source":"local","title":"Manual","artist":"Artist","addedManually":true}
            ]
        })]);

        let report = lib.sync_provider_tracks(
            "p1",
            vec![json!({"source":"vk","vkAudioId":"-10_1_newkey","title":"Updated","artist":"Artist"})],
            true,
            false,
        );

        assert_eq!(
            report,
            SyncReport {
                added: 0,
                removed: 1
            }
        );
        let tracks = lib.all()[0]["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0]["id"], "keep");
        assert_eq!(tracks[0]["title"], "Updated");
        assert_eq!(tracks[1]["id"], "manual");
    }

    #[test]
    fn clearing_offline_path_preserves_shared_files_until_last_reference_is_removed() {
        let path = "downloads/p1/track-1.mp3";
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[
                {"id":"track-1","source":"yandex","ymId":"1","localPath":path,"coverPath":"covers/1.png"},
                {"id":"track-2","source":"yandex","ymId":"1","localPath":path}
            ]
        })]);
        assert!(lib.local_path_is_referenced(path));
        assert!(lib.clear_downloaded_path("p1", "track-1"));
        assert!(lib.local_path_is_referenced(path));
        assert!(lib.clear_downloaded_path("p1", "track-2"));
        assert!(!lib.local_path_is_referenced(path));
        assert_eq!(lib.all()[0]["tracks"][0]["coverPath"], "covers/1.png");
    }

    #[test]
    fn remove_missing_on_sync_preference_is_stored_per_playlist() {
        let mut lib = Library::new(vec![json!({"id":"p1","tracks":[]})]);
        assert!(lib.set_remove_missing_on_sync("p1", true));
        assert_eq!(lib.all()[0]["removeMissingOnSync"], true);
        assert!(lib.set_remove_missing_on_sync("p1", false));
        assert_eq!(lib.all()[0]["removeMissingOnSync"], false);
        assert!(!lib.set_remove_missing_on_sync("missing", true));
    }

    #[test]
    fn cloned_track_path_update_does_not_rewrite_other_playlist_references() {
        let old_path = "downloads/source/track.mp3";
        let new_path = "downloads/destination/track.mp3";
        let mut library = Library::new(vec![
            json!({"id":"source","tracks":[{"id":"source-track","localPath":old_path}]}),
            json!({"id":"destination","tracks":[{"id":"destination-track","localPath":old_path}]}),
        ]);
        assert!(library.set_track_downloaded_path("destination", "destination-track", new_path));
        assert_eq!(library.all()[0]["tracks"][0]["localPath"], old_path);
        assert_eq!(library.all()[1]["tracks"][0]["localPath"], new_path);
    }

    #[test]
    fn track_transfer_copies_or_moves_without_breaking_offline_paths() {
        let path = "downloads/source/track.mp3";
        let mut lib = Library::new(vec![
            json!({"id":"source","tracks":[
                {"id":"track","source":"yandex","ymId":"123","title":"Song","artist":"Artist","localPath":path}
            ]}),
            json!({"id":"destination","tracks":[]}),
        ]);

        let copied_id = lib
            .transfer_track("source", "track", "destination", false)
            .unwrap();
        assert_ne!(copied_id, "track");
        assert_eq!(lib.all()[0]["tracks"].as_array().unwrap().len(), 1);
        assert_eq!(lib.all()[1]["tracks"][0]["id"], copied_id);
        assert_eq!(lib.all()[1]["tracks"][0]["localPath"], path);

        assert_eq!(
            lib.transfer_track("source", "track", "destination", true),
            Some(copied_id)
        );
        assert!(lib.all()[0]["tracks"].as_array().unwrap().is_empty());
        assert_eq!(lib.all()[1]["tracks"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn track_transfer_moves_unique_tracks_and_preserves_their_ids() {
        let mut lib = Library::new(vec![
            json!({"id":"source","tracks":[
                {"id":"track","source":"local","title":"Song","artist":"Artist"}
            ]}),
            json!({"id":"destination","tracks":[]}),
        ]);
        assert_eq!(
            lib.transfer_track("source", "track", "destination", true),
            Some("track".to_owned())
        );
        assert!(lib.all()[0]["tracks"].as_array().unwrap().is_empty());
        assert_eq!(lib.all()[1]["tracks"][0]["id"], "track");
    }

    #[test]
    fn transfer_insert_at_front_can_preserve_source_order_for_bulk_operations() {
        let mut library = Library::new(vec![
            json!({"id":"source","tracks":[
                {"id":"a","source":"local","title":"A"},
                {"id":"b","source":"local","title":"B"}
            ]}),
            json!({"id":"destination","tracks":[]}),
        ]);
        assert!(library
            .transfer_track("source", "b", "destination", false)
            .is_some());
        assert!(library
            .transfer_track("source", "a", "destination", false)
            .is_some());
        let titles = library.all()[1]["tracks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|track| track["title"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(titles, vec!["A", "B"]);
    }

    #[test]
    fn provider_source_url_is_persisted_on_the_target_playlist() {
        let mut lib = Library::new(vec![json!({"id":"p1","tracks":[]} )]);
        assert!(lib.set_source_url("p1", "https://music.yandex.ru/users/demo/playlists/3"));
        assert_eq!(
            lib.all()[0]["sourceURL"],
            "https://music.yandex.ru/users/demo/playlists/3"
        );
        assert!(!lib.set_source_url("missing", "https://example.com/playlist"));
    }

    #[test]
    fn playlist_and_track_cover_paths_can_be_set_and_reset() {
        let mut lib = Library::new(vec![json!({
            "id":"p1",
            "tracks":[{"id":"t1","title":"Song","artist":"Artist"}]
        })]);
        assert!(lib.set_playlist_cover("p1", "covers/playlist.png"));
        assert!(lib.set_track_cover("p1", "t1", "covers/track.png"));
        assert_eq!(lib.all()[0]["customCover"], "covers/playlist.png");
        assert_eq!(
            lib.all()[0]["tracks"][0]["customCoverPath"],
            "covers/track.png"
        );
        assert!(lib.reset_playlist_cover("p1"));
        assert!(lib.reset_track_cover("p1", "t1"));
        assert!(lib.all()[0].get("customCover").is_none());
        assert!(lib.all()[0]["tracks"][0].get("customCoverPath").is_none());
    }

    #[test]
    fn downloaded_path_attaches_to_original_provider_track_without_losing_metadata() {
        let mut lib = Library::new(vec![json!({
            "id":"p1","title":"VK","tracks":[{
                "id":"t1","title":"Song","artist":"Artist","source":"vk",
                "vkAudioId":"-10_20_secret","futureField":{"keep":true}
            }]
        })]);
        assert!(lib.set_downloaded_path("p1", "t1", "Playlists/p1/t1.mp3", Some("covers/t1.jpg")));
        let track = &lib.all()[0]["tracks"][0];
        assert_eq!(track["localPath"], "Playlists/p1/t1.mp3");
        assert_eq!(track["coverPath"], "covers/t1.jpg");
        assert_eq!(track["vkAudioId"], "-10_20_secret");
        assert_eq!(track["futureField"]["keep"], true);
        assert!(!lib.set_downloaded_path("missing", "t1", "x.mp3", None));
    }

    #[test]
    fn pinned_order_is_stable_and_favorites_stay_first() {
        let mut lib = sample();
        lib.set_pinned("p2", true);
        let ids = lib
            .ordered()
            .iter()
            .map(|p| text(p, "id"))
            .collect::<Vec<_>>();
        assert_eq!(ids, vec!["p2", "p1"]);
        lib.move_playlist("p1", -1);
        assert_eq!(text(lib.ordered()[0], "id"), "p2");
        lib.move_playlist("p2", 1);
        assert_eq!(text(lib.ordered()[0], "id"), "p2");
    }

    #[test]
    fn track_edit_move_sort_and_delete_preserve_unknown_fields() {
        let mut lib = sample();
        assert!(lib.update_track("p1", "t1", "Renamed", "Artist"));
        assert!(lib.move_track("p1", "t2", -1));
        assert!(lib.sort_tracks("p1", "title"));
        assert_eq!(lib.all()[0]["tracks"][1]["future"], "kept");
        assert!(lib.delete_track("p1", "t1"));
        assert_eq!(lib.all()[0]["tracks"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn favorites_are_deduplicated_by_provider_identity() {
        let mut lib = sample();
        assert_eq!(lib.toggle_favorite("p1", "t1"), Some(true));
        assert_eq!(lib.toggle_favorite("p1", "t1"), Some(false));
        assert_eq!(lib.all()[0]["id"], FAVORITES_ID);
    }

    #[test]
    fn duplicate_creates_independent_playlist_and_track_ids() {
        let mut lib = sample();
        let id = lib.duplicate_playlist("p1").unwrap();
        let copy = lib.all().iter().find(|p| text(p, "id") == id).unwrap();
        assert_ne!(copy["tracks"][0]["id"], "t1");
        assert_eq!(copy["tracks"][0]["future"], "kept");
        assert!(copy.get("isPinned").is_none());
    }
}
