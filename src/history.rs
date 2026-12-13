//! Persistent native playback history and per-track listening statistics.
//!
//! Legacy history content is retained verbatim. Native statistics are stored
//! alongside it under a namespaced key so unknown legacy fields survive.

use serde_json::{json, Value};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const HISTORY_KEY: &str = "nativePlaybackStats";
const MAX_TRACKS: usize = 2_000;
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct PlaybackHistory {
    document: Value,
    active_key: Option<String>,
    last_position: Option<u64>,
    dirty: bool,
    last_flush: Instant,
}

impl PlaybackHistory {
    pub fn new(document: Option<Value>) -> Self {
        Self {
            document: document.unwrap_or_else(|| json!({})),
            active_key: None,
            last_position: None,
            dirty: false,
            last_flush: Instant::now(),
        }
    }

    pub fn document(&self) -> &Value {
        &self.document
    }

    /// Observe the currently selected track. Returns true when a new play
    /// session starts; callers can persist that transition immediately.
    pub fn observe(
        &mut self,
        playlist_id: &str,
        track: &Value,
        playing: bool,
        position: Duration,
    ) -> bool {
        if !playing || playlist_id.is_empty() {
            self.last_position = None;
            return false;
        }
        let Some(track_id) = track.get("id").and_then(Value::as_str) else {
            self.last_position = None;
            return false;
        };
        let key = format!("{playlist_id}\u{1f}{track_id}");
        let started = self.active_key.as_deref() != Some(key.as_str());
        let position = position.as_secs();

        if started {
            self.active_key = Some(key);
            self.last_position = Some(position);
            let now = unix_now();
            let entry = self.entry_mut(playlist_id, track_id);
            let count = entry.get("playCount").and_then(Value::as_u64).unwrap_or(0);
            entry["playCount"] = json!(count.saturating_add(1));
            entry["lastPlayedAt"] = json!(now);
            entry["title"] = track.get("title").cloned().unwrap_or_else(|| json!(""));
            entry["artist"] = track.get("artist").cloned().unwrap_or_else(|| json!(""));
            entry["source"] = track
                .get("source")
                .cloned()
                .unwrap_or_else(|| json!("local"));
            if let Some(duration) = track_duration(track) {
                entry["durationSeconds"] = json!(duration);
            }
            self.dirty = true;
            return true;
        }

        if let Some(previous) = self.last_position {
            let listened = position.saturating_sub(previous);
            // A large jump is a seek, not listening time. Timer cadence is 200 ms;
            // allow scheduling jitter but do not credit arbitrary seek distances.
            if listened > 0 && listened <= 2 {
                let entry = self.entry_mut(playlist_id, track_id);
                let total = entry
                    .get("listenedSeconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                entry["listenedSeconds"] = json!(total.saturating_add(listened));
                self.dirty = true;
            }
        }
        self.last_position = Some(position);
        false
    }

    pub fn should_flush(&mut self) -> bool {
        if self.dirty && self.last_flush.elapsed() >= FLUSH_INTERVAL {
            self.dirty = false;
            self.last_flush = Instant::now();
            true
        } else {
            false
        }
    }

    fn entry_mut(&mut self, playlist_id: &str, track_id: &str) -> &mut Value {
        if !self.document.is_object() {
            let legacy = std::mem::replace(&mut self.document, json!({}));
            self.document["legacyHistory"] = legacy;
        }
        if !self.document.get(HISTORY_KEY).is_some_and(Value::is_object) {
            self.document[HISTORY_KEY] = json!({"tracks": []});
        }
        if !self.document[HISTORY_KEY]
            .get("tracks")
            .is_some_and(Value::is_array)
        {
            self.document[HISTORY_KEY]["tracks"] = json!([]);
        }
        let tracks = self.document[HISTORY_KEY]["tracks"]
            .as_array_mut()
            .expect("tracks array was initialized");
        if let Some(index) = tracks.iter().position(|entry| {
            entry.get("playlistId").and_then(Value::as_str) == Some(playlist_id)
                && entry.get("trackId").and_then(Value::as_str) == Some(track_id)
        }) {
            return &mut tracks[index];
        }
        tracks.push(json!({
            "playlistId": playlist_id,
            "trackId": track_id,
            "playCount": 0,
            "listenedSeconds": 0
        }));
        if tracks.len() > MAX_TRACKS {
            tracks.remove(0);
        }
        tracks.last_mut().expect("new history entry exists")
    }
}

fn track_duration(track: &Value) -> Option<u64> {
    track
        .get("duration")
        .and_then(Value::as_u64)
        .or_else(|| track.get("durationSeconds").and_then(Value::as_u64))
        .or_else(|| {
            track
                .get("durationMs")
                .and_then(Value::as_u64)
                .map(|milliseconds| milliseconds / 1_000)
        })
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track() -> Value {
        json!({
            "id": "track-1",
            "title": "Test track",
            "artist": "Test artist",
            "source": "yandex",
            "durationMs": 180_000
        })
    }

    #[test]
    fn records_play_count_and_listened_time_without_counting_seek_jumps() {
        let mut history = PlaybackHistory::new(None);
        assert!(history.observe("playlist-1", &track(), true, Duration::ZERO));
        assert!(!history.observe("playlist-1", &track(), true, Duration::from_secs(1)));
        assert!(!history.observe("playlist-1", &track(), true, Duration::from_secs(2)));
        assert!(!history.observe("playlist-1", &track(), true, Duration::from_secs(40)));
        let entry = &history.document()[HISTORY_KEY]["tracks"][0];
        assert_eq!(entry["playCount"], 1);
        assert_eq!(entry["listenedSeconds"], 2);
        assert_eq!(entry["durationSeconds"], 180);
        assert_eq!(entry["title"], "Test track");
    }

    #[test]
    fn preserves_legacy_history_and_unknown_fields() {
        let mut history = PlaybackHistory::new(Some(json!({
            "legacyEntries": [{"track": "old"}],
            "futureField": {"keep": true}
        })));
        history.observe("playlist-1", &track(), true, Duration::ZERO);
        assert_eq!(history.document()["legacyEntries"][0]["track"], "old");
        assert_eq!(history.document()["futureField"]["keep"], true);
        assert_eq!(
            history.document()[HISTORY_KEY]["tracks"][0]["trackId"],
            "track-1"
        );
    }

    #[test]
    fn wraps_non_object_legacy_history_without_data_loss() {
        let legacy = json!([{"old": true}]);
        let mut history = PlaybackHistory::new(Some(legacy.clone()));
        history.observe("playlist-1", &track(), true, Duration::ZERO);
        assert_eq!(history.document()["legacyHistory"], legacy);
    }

    #[test]
    fn pause_does_not_accumulate_elapsed_position() {
        let mut history = PlaybackHistory::new(None);
        history.observe("playlist-1", &track(), true, Duration::from_secs(5));
        history.observe("playlist-1", &track(), false, Duration::from_secs(5));
        history.observe("playlist-1", &track(), true, Duration::from_secs(5));
        history.observe("playlist-1", &track(), true, Duration::from_secs(6));
        assert_eq!(
            history.document()[HISTORY_KEY]["tracks"][0]["listenedSeconds"],
            1
        );
    }
}
