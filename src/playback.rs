use crate::eq::EqController;
use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

fn next_playback_speed(current: f32) -> f32 {
    match current {
        speed if (speed - 1.0).abs() < 0.01 => 1.25,
        speed if (speed - 1.25).abs() < 0.01 => 1.5,
        speed if (speed - 1.5).abs() < 0.01 => 2.0,
        speed if (speed - 2.0).abs() < 0.01 => 0.75,
        _ => 1.0,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SleepTimerMode {
    #[default]
    Off,
    FifteenMinutes,
    ThirtyMinutes,
    SixtyMinutes,
    AfterTrack,
}

/// Wall-clock sleep timer. The deadline continues to elapse while playback is paused.
#[derive(Clone, Debug, Default)]
pub struct SleepTimer {
    mode: SleepTimerMode,
    deadline: Option<Instant>,
}

impl SleepTimer {
    pub fn mode(&self) -> SleepTimerMode {
        self.mode
    }

    pub fn cycle(&mut self, now: Instant) -> SleepTimerMode {
        self.mode = match self.mode {
            SleepTimerMode::Off => {
                self.deadline = Some(now + Duration::from_secs(15 * 60));
                SleepTimerMode::FifteenMinutes
            }
            SleepTimerMode::FifteenMinutes => {
                self.deadline = Some(now + Duration::from_secs(30 * 60));
                SleepTimerMode::ThirtyMinutes
            }
            SleepTimerMode::ThirtyMinutes => {
                self.deadline = Some(now + Duration::from_secs(60 * 60));
                SleepTimerMode::SixtyMinutes
            }
            SleepTimerMode::SixtyMinutes => {
                self.deadline = None;
                SleepTimerMode::AfterTrack
            }
            SleepTimerMode::AfterTrack => {
                self.deadline = None;
                SleepTimerMode::Off
            }
        };
        self.mode
    }

    /// Returns true once when a wall-clock deadline expires.
    pub fn take_expired(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.cancel();
            return true;
        }
        false
    }

    /// Returns true once when the current track completes in after-track mode.
    pub fn take_track_completion(&mut self) -> bool {
        if self.mode == SleepTimerMode::AfterTrack {
            self.cancel();
            return true;
        }
        false
    }

    pub fn cancel(&mut self) {
        self.mode = SleepTimerMode::Off;
        self.deadline = None;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueTrack {
    pub id: String,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaybackQueue {
    tracks: Vec<QueueTrack>,
    order: Vec<usize>,
    normal_order: Vec<usize>,
    current_order_index: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
}

impl PlaybackQueue {
    pub fn replace(&mut self, tracks: Vec<QueueTrack>, selected_id: Option<&str>) {
        self.tracks = tracks;
        self.order = (0..self.tracks.len()).collect();
        self.normal_order = self.order.clone();
        self.shuffle = false;
        self.current_order_index = selected_id
            .and_then(|id| self.tracks.iter().position(|track| track.id == id))
            .and_then(|track_index| self.order.iter().position(|&index| index == track_index))
            .or_else(|| (!self.order.is_empty()).then_some(0));
    }

    /// Replace the playlist-backed entries while retaining the user's
    /// queue modes. Selecting another track or refreshing a newly cached
    /// provider item must not silently turn Shuffle off.
    pub fn replace_preserving_modes(
        &mut self,
        tracks: Vec<QueueTrack>,
        selected_id: Option<&str>,
        seed: u64,
    ) {
        let shuffle = self.shuffle;
        let repeat = self.repeat;
        self.replace(tracks, selected_id);
        self.repeat = repeat;
        if shuffle {
            self.set_shuffle(true, seed);
        }
    }

    pub fn current(&self) -> Option<&QueueTrack> {
        let track_index = *self.order.get(self.current_order_index?)?;
        self.tracks.get(track_index)
    }

    pub fn select(&mut self, id: &str) -> Option<&QueueTrack> {
        let track_index = self.tracks.iter().position(|track| track.id == id)?;
        self.current_order_index = self.order.iter().position(|&index| index == track_index);
        self.current()
    }

    pub fn advance(&mut self) -> Option<&QueueTrack> {
        let index = self.current_order_index?;
        let next = index + 1;
        if next < self.order.len() {
            self.current_order_index = Some(next);
        } else if self.repeat == RepeatMode::All && !self.order.is_empty() {
            self.current_order_index = Some(0);
        } else {
            return None;
        }
        self.current()
    }

    /// Advances after EOF, honoring repeat-one without changing manual Next.
    pub fn next_on_completion(&mut self) -> Option<&QueueTrack> {
        if self.repeat == RepeatMode::One {
            return self.current();
        }
        self.advance()
    }

    pub fn previous(&mut self) -> Option<&QueueTrack> {
        let index = self.current_order_index?;
        if index > 0 {
            self.current_order_index = Some(index - 1);
        } else if self.repeat == RepeatMode::All && !self.order.is_empty() {
            self.current_order_index = Some(self.order.len() - 1);
        } else {
            return None;
        }
        self.current()
    }

    /// Insert a track immediately after the current item (or at the front
    /// when nothing is selected). The current item never changes.
    pub fn play_next(&mut self, track: QueueTrack) {
        self.insert_track(track, true);
    }

    /// Append a track to the end of the playback order.
    pub fn enqueue(&mut self, track: QueueTrack) {
        self.insert_track(track, false);
    }

    fn insert_track(&mut self, track: QueueTrack, next: bool) {
        // Queue entries have independent identity: enqueueing the same library
        // track twice must still create two independently movable items.
        let current_track_index = self
            .current_order_index
            .and_then(|i| self.order.get(i).copied());
        let insert_at = if next {
            self.current_order_index.map_or(0, |i| i + 1)
        } else {
            self.order.len()
        };
        let normal_insert_at = if next {
            current_track_index
                .and_then(|current| self.normal_order.iter().position(|&i| i == current))
                .map_or(0, |i| i + 1)
        } else {
            self.normal_order.len()
        };
        let track_index = self.tracks.len();
        self.tracks.push(track);
        self.order
            .insert(insert_at.min(self.order.len()), track_index);
        self.normal_order
            .insert(normal_insert_at.min(self.normal_order.len()), track_index);
        if let Some(current) = current_track_index {
            self.current_order_index = self.order.iter().position(|&i| i == current);
        } else if self.current_order_index.is_none() {
            self.current_order_index = Some(insert_at.min(self.order.len() - 1));
        }
    }

    /// Move a queued item using visible playback-order indices.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.order.len() || to >= self.order.len() || from == to {
            return false;
        }
        let current_track_index = self
            .current_order_index
            .and_then(|i| self.order.get(i).copied());
        let item = self.order.remove(from);
        self.order.insert(to, item);
        self.current_order_index =
            current_track_index.and_then(|current| self.order.iter().position(|&i| i == current));
        true
    }

    /// Remove an upcoming item. The currently playing item is protected.
    pub fn remove_item(&mut self, index: usize) -> bool {
        let Some(&track_index) = self.order.get(index) else {
            return false;
        };
        if self.current_order_index == Some(index) {
            return false;
        }
        self.order.remove(index);
        if let Some(current) = self.current_order_index {
            if index < current {
                self.current_order_index = Some(current - 1);
            }
        }
        // Remove the entry from both playback orders before compacting the
        // backing vector. Otherwise disabling shuffle can resurrect a stale
        // index (or silently skip the wrong track) after a queue removal.
        self.normal_order.retain(|&queued| queued != track_index);
        self.tracks.remove(track_index);
        for queued in &mut self.order {
            if *queued > track_index {
                *queued -= 1;
            }
        }
        for queued in &mut self.normal_order {
            if *queued > track_index {
                *queued -= 1;
            }
        }
        true
    }

    /// Remove a queued track by stable ID. The currently playing entry is protected.
    pub fn remove_track(&mut self, id: &str) -> bool {
        let Some(track_index) = self.tracks.iter().position(|track| track.id == id) else {
            return false;
        };
        let Some(order_index) = self.order.iter().position(|&index| index == track_index) else {
            return false;
        };
        self.remove_item(order_index)
    }

    /// Drop every upcoming item while retaining the current track.
    pub fn clear_upcoming(&mut self) {
        let Some(current) = self.current().cloned() else {
            self.tracks.clear();
            self.order.clear();
            self.normal_order.clear();
            self.current_order_index = None;
            self.shuffle = false;
            return;
        };
        self.tracks = vec![current];
        self.order = vec![0];
        self.normal_order = vec![0];
        self.current_order_index = Some(0);
        self.shuffle = false;
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_order_index
    }

    pub fn select_index(&mut self, index: usize) -> Option<&QueueTrack> {
        if index >= self.order.len() {
            return None;
        }
        self.current_order_index = Some(index);
        self.current()
    }

    pub fn ordered_tracks(&self) -> impl Iterator<Item = &QueueTrack> {
        self.order
            .iter()
            .filter_map(|&index| self.tracks.get(index))
    }

    pub fn set_repeat(&mut self, mode: RepeatMode) {
        self.repeat = mode;
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_shuffle(&mut self, enabled: bool, seed: u64) {
        if enabled == self.shuffle || self.order.len() < 2 {
            self.shuffle = enabled;
            return;
        }
        let current_track_index = self
            .current_order_index
            .and_then(|index| self.order.get(index).copied());
        if enabled {
            self.order = self.normal_order.clone();
            // Fisher-Yates with a local xorshift PRNG keeps the queue deterministic
            // in tests and avoids pulling randomness into the audio hot path.
            let mut state = seed.max(1);
            for index in (1..self.order.len()).rev() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let swap = (state as usize) % (index + 1);
                self.order.swap(index, swap);
            }
        } else {
            self.order = self.normal_order.clone();
        }
        self.shuffle = enabled;
        self.current_order_index = current_track_index
            .and_then(|track_index| self.order.iter().position(|&index| index == track_index));
    }

    pub fn is_shuffled(&self) -> bool {
        self.shuffle
    }

    pub fn tracks(&self) -> &[QueueTrack] {
        &self.tracks
    }
}

/// Keeps the device stream alive for the lifetime of the player.
pub struct AudioPlayer {
    _stream: OutputStream,
    output: OutputStreamHandle,
    sink: Sink,
    current_path: Option<PathBuf>,
    duration: Option<Duration>,
    volume: f32,
    speed: f32,
    completion_reported: bool,
    streaming_active: bool,
    streaming_error: Option<Arc<Mutex<Option<String>>>>,
    streaming_seek_error: Option<Arc<Mutex<Option<String>>>>,
    streaming_buffering: Option<Arc<AtomicBool>>,
    user_paused: bool,
    buffering_paused: bool,
    eq: EqController,
}

impl AudioPlayer {
    pub fn new() -> Result<Self> {
        let (stream, output) =
            OutputStream::try_default().context("no default audio output device is available")?;
        let sink = Sink::try_new(&output).context("could not create audio output sink")?;
        Ok(Self {
            _stream: stream,
            output,
            sink,
            current_path: None,
            duration: None,
            volume: 0.8,
            speed: 1.0,
            completion_reported: false,
            streaming_active: false,
            streaming_error: None,
            streaming_seek_error: None,
            streaming_buffering: None,
            user_paused: false,
            buffering_paused: false,
            eq: EqController::default(),
        })
    }

    pub fn play(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if !path.is_file() {
            anyhow::bail!("audio file does not exist: {}", path.display());
        }
        let file = File::open(path)
            .with_context(|| format!("could not open audio file {}", path.display()))?;
        let decoder = Decoder::new(BufReader::new(file))
            .with_context(|| format!("unsupported or damaged audio file {}", path.display()))?;
        self.duration = decoder.total_duration();
        self.sink.stop();
        self.sink = Sink::try_new(&self.output).context("could not create playback sink")?;
        self.sink.set_volume(self.volume);
        self.sink.set_speed(self.speed);
        self.sink
            .append(self.eq.process(decoder.convert_samples::<f32>()));
        self.sink.play();
        self.current_path = Some(path.to_path_buf());
        self.streaming_active = false;
        self.streaming_error = None;
        self.streaming_seek_error = None;
        self.streaming_buffering = None;
        self.user_paused = false;
        self.buffering_paused = false;
        self.completion_reported = false;
        Ok(())
    }

    /// Start a decoder-backed source without requiring a finalized local file.
    /// The source owns its bounded decode queue and performs no blocking work
    /// on Rodio's output callback.
    pub fn play_streaming(&mut self, source: crate::streaming::StreamingSource) -> Result<()> {
        self.sink.stop();
        self.sink = Sink::try_new(&self.output).context("could not create playback sink")?;
        self.sink.set_volume(self.volume);
        self.sink.set_speed(self.speed);
        self.duration = source.total_duration();
        self.streaming_error = Some(source.decoder_error_handle());
        self.streaming_seek_error = Some(source.seek_error_handle());
        self.streaming_buffering = Some(source.buffering_handle());
        self.user_paused = false;
        self.buffering_paused = false;
        self.sink.append(self.eq.process(source));
        self.sink.play();
        self.current_path = None;
        self.streaming_active = true;
        self.completion_reported = false;
        Ok(())
    }

    pub fn toggle(&mut self) -> Result<bool> {
        if self.sink.empty() {
            if let Some(path) = self.current_path.clone() {
                self.play(path)?;
                return Ok(true);
            }
            return Ok(false);
        }
        if self.user_paused {
            self.user_paused = false;
            if !self.is_buffering() {
                self.sink.play();
                self.buffering_paused = false;
            } else {
                self.buffering_paused = true;
            }
            Ok(true)
        } else {
            self.user_paused = true;
            self.buffering_paused = false;
            self.sink.pause();
            Ok(false)
        }
    }

    pub fn stop(&mut self) {
        // Emptying the sink makes the existing toggle path restart the current
        // local file from the beginning instead of resuming after the timer expires.
        // A stopped network stream has no reusable source and must not be reported
        // as a natural EOF by the completion poller.
        self.sink.stop();
        self.streaming_active = false;
        self.streaming_error = None;
        self.streaming_seek_error = None;
        self.streaming_buffering = None;
        self.user_paused = false;
        self.buffering_paused = false;
        self.completion_reported = true;
    }

    pub fn take_streaming_error(&mut self) -> Option<String> {
        self.streaming_error.as_ref()?.lock().ok()?.take()
    }

    pub fn take_streaming_seek_error(&mut self) -> Option<String> {
        self.streaming_seek_error.as_ref()?.lock().ok()?.take()
    }

    pub fn is_buffering(&self) -> bool {
        self.streaming_buffering
            .as_ref()
            .is_some_and(|state| state.load(Ordering::Relaxed))
    }

    /// Pause the sink during network starvation so playback position does not
    /// run ahead while the decoder is emitting temporary silence.
    pub fn update_buffering(&mut self) {
        if self.user_paused || self.streaming_buffering.is_none() {
            return;
        }
        if self.is_buffering() {
            if !self.sink.is_paused() && !self.sink.empty() {
                self.sink.pause();
                self.buffering_paused = true;
            }
        } else if self.buffering_paused && !self.sink.empty() {
            self.sink.play();
            self.buffering_paused = false;
        }
    }

    pub fn eq_controller(&self) -> EqController {
        self.eq.clone()
    }

    pub fn set_eq_enabled(&self, enabled: bool) {
        self.eq.set_enabled(enabled);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.sink.set_volume(self.volume);
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.5, 2.0);
        self.sink.set_speed(self.speed);
    }

    pub fn cycle_speed(&mut self) -> f32 {
        let speed = next_playback_speed(self.speed);
        self.set_speed(speed);
        self.speed
    }

    pub fn seek(&self, position: Duration) -> Result<()> {
        self.sink
            .try_seek(position)
            .map_err(|error| anyhow::anyhow!("audio source does not support seeking: {error:?}"))
    }

    pub fn position(&self) -> Duration {
        self.sink.get_pos()
    }
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }
    pub fn is_playing(&self) -> bool {
        !self.user_paused && !self.sink.empty()
    }

    /// Returns true exactly once when an actively playing track reaches EOF.
    /// Paused sinks and players that have never started a track are ignored.
    pub fn take_completion(&mut self) -> bool {
        if (self.current_path.is_none() && !self.streaming_active)
            || self.user_paused
            || !self.sink.empty()
        {
            return false;
        }
        if self.completion_reported {
            return false;
        }
        self.completion_reported = true;
        self.streaming_active = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{next_playback_speed, PlaybackQueue, QueueTrack, RepeatMode};
    use std::path::PathBuf;

    fn tracks() -> Vec<QueueTrack> {
        ["a", "b", "c"]
            .into_iter()
            .map(|id| QueueTrack {
                id: id.into(),
                path: PathBuf::from(format!("{id}.mp3")),
            })
            .collect()
    }

    #[test]
    fn playback_speed_cycles_through_supported_rates() {
        let mut speed: f32 = 1.0;
        let expected: [f32; 5] = [1.25, 1.5, 2.0, 0.75, 1.0];
        for next in expected {
            speed = next_playback_speed(speed);
            assert!((speed - next).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn sleep_timer_cycles_through_deadline_and_after_track_modes() {
        use super::{SleepTimer, SleepTimerMode};
        use std::time::{Duration, Instant};

        let now = Instant::now();
        let mut timer = SleepTimer::default();
        assert_eq!(timer.cycle(now), SleepTimerMode::FifteenMinutes);
        assert!(!timer.take_expired(now + Duration::from_secs(899)));
        assert!(timer.take_expired(now + Duration::from_secs(900)));
        assert_eq!(timer.mode(), SleepTimerMode::Off);

        assert_eq!(timer.cycle(now), SleepTimerMode::FifteenMinutes);
        assert_eq!(timer.cycle(now), SleepTimerMode::ThirtyMinutes);
        assert_eq!(timer.cycle(now), SleepTimerMode::SixtyMinutes);
        assert_eq!(timer.cycle(now), SleepTimerMode::AfterTrack);
        assert!(timer.take_track_completion());
        assert!(!timer.take_track_completion());
        assert_eq!(timer.mode(), SleepTimerMode::Off);
    }

    #[test]
    fn sleep_timer_can_be_cancelled_before_deadline() {
        use super::{SleepTimer, SleepTimerMode};
        use std::time::Instant;

        let mut timer = SleepTimer::default();
        timer.cycle(Instant::now());
        timer.cancel();
        assert_eq!(timer.mode(), SleepTimerMode::Off);
        assert!(!timer.take_expired(Instant::now()));
        assert_ne!(timer.mode(), SleepTimerMode::FifteenMinutes);
    }

    #[test]
    fn queue_starts_at_selected_track_and_moves_in_order() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(queue.advance().map(|track| track.id.as_str()), Some("c"));
        assert_eq!(queue.advance(), None);
        assert_eq!(queue.previous().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(queue.previous().map(|track| track.id.as_str()), Some("a"));
        assert_eq!(queue.previous(), None);
    }

    #[test]
    fn queue_selects_by_id_and_handles_empty_replacement() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("missing"));
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("a"));
        assert_eq!(queue.select("c").map(|track| track.id.as_str()), Some("c"));
        queue.replace(Vec::new(), None);
        assert_eq!(queue.current(), None);
        assert_eq!(queue.advance(), None);
    }
    #[test]
    fn remove_track_by_id_only_removes_upcoming_entries() {
        let mut queue = PlaybackQueue::default();
        queue.replace(
            vec![
                QueueTrack {
                    id: "a".into(),
                    path: "a.mp3".into(),
                },
                QueueTrack {
                    id: "b".into(),
                    path: "b.mp3".into(),
                },
                QueueTrack {
                    id: "c".into(),
                    path: "c.mp3".into(),
                },
            ],
            Some("a"),
        );
        assert!(!queue.remove_track("a"));
        assert!(queue.remove_track("b"));
        assert_eq!(queue.current().unwrap().id, "a");
        assert_eq!(queue.advance().unwrap().id, "c");
    }

    #[test]
    fn queue_supports_play_next_enqueue_move_remove_and_clear_upcoming() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("a"));
        queue.enqueue(QueueTrack {
            id: "d".into(),
            path: PathBuf::from("d.mp3"),
        });
        queue.play_next(QueueTrack {
            id: "e".into(),
            path: PathBuf::from("e.mp3"),
        });
        assert_eq!(
            queue
                .order
                .iter()
                .map(|&i| queue.tracks[i].id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "e", "b", "c", "d"]
        );
        assert_eq!(queue.current().map(|t| t.id.as_str()), Some("a"));
        assert!(queue.move_item(4, 2));
        assert_eq!(
            queue
                .order
                .iter()
                .map(|&i| queue.tracks[i].id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "e", "d", "b", "c"]
        );
        assert!(queue.remove_item(1));
        assert_eq!(
            queue
                .order
                .iter()
                .map(|&i| queue.tracks[i].id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "d", "b", "c"]
        );
        assert!(!queue.remove_item(0), "current item must be protected");
        assert_eq!(queue.current().map(|t| t.id.as_str()), Some("a"));
        queue.clear_upcoming();
        assert_eq!(
            queue
                .order
                .iter()
                .map(|&i| queue.tracks[i].id.as_str())
                .collect::<Vec<_>>(),
            vec!["a"]
        );
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn queue_insertions_keep_current_selection_and_work_when_empty() {
        let mut queue = PlaybackQueue::default();
        queue.enqueue(QueueTrack {
            id: "a".into(),
            path: PathBuf::from("a.mp3"),
        });
        assert_eq!(queue.current().map(|t| t.id.as_str()), Some("a"));
        queue.play_next(QueueTrack {
            id: "b".into(),
            path: PathBuf::from("b.mp3"),
        });
        assert_eq!(queue.current().map(|t| t.id.as_str()), Some("a"));
        assert_eq!(queue.advance().map(|t| t.id.as_str()), Some("b"));
    }

    #[test]
    fn repeat_all_wraps_in_both_directions_and_repeat_one_holds_track() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("c"));
        queue.set_repeat(RepeatMode::All);
        assert_eq!(queue.advance().map(|track| track.id.as_str()), Some("a"));
        assert_eq!(queue.previous().map(|track| track.id.as_str()), Some("c"));
        queue.set_repeat(RepeatMode::One);
        assert_eq!(
            queue.next_on_completion().map(|track| track.id.as_str()),
            Some("c")
        );
        assert_eq!(queue.advance(), None);
        assert_eq!(queue.select("b").map(|track| track.id.as_str()), Some("b"));
        assert_eq!(queue.advance().map(|track| track.id.as_str()), Some("c"));
        assert_eq!(queue.previous().map(|track| track.id.as_str()), Some("b"));
    }

    #[test]
    fn shuffle_preserves_current_track_and_can_be_disabled() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        queue.set_shuffle(true, 42);
        assert!(queue.is_shuffled());
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("b"));
        let shuffled_order = queue.order.clone();
        queue.set_shuffle(false, 42);
        assert!(!queue.is_shuffled());
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(queue.order, vec![0, 1, 2]);
        assert_eq!(shuffled_order.len(), 3);
    }

    #[test]
    fn shuffle_toggle_restores_play_next_and_enqueue_order_even_with_duplicate_ids() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        queue.play_next(QueueTrack {
            id: "x".into(),
            path: PathBuf::from("x1.mp3"),
        });
        queue.enqueue(QueueTrack {
            id: "x".into(),
            path: PathBuf::from("x2.mp3"),
        });
        let expected = vec!["a.mp3", "b.mp3", "x1.mp3", "c.mp3", "x2.mp3"];
        let visible = |queue: &PlaybackQueue| {
            queue
                .ordered_tracks()
                .map(|track| {
                    track
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default()
                        .to_owned()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            visible(&queue),
            vec!["a.mp3", "b.mp3", "x1.mp3", "c.mp3", "x2.mp3"]
        );
        queue.set_shuffle(true, 77);
        assert_eq!(
            queue.current().map(|track| track.path.as_path()),
            Some(PathBuf::from("b.mp3").as_path())
        );
        queue.set_shuffle(false, 77);
        assert_eq!(visible(&queue), expected);
    }

    #[test]
    fn selecting_an_existing_track_does_not_regenerate_shuffle_order() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("a"));
        queue.set_shuffle(true, 42);
        let shuffled_order = queue.order.clone();

        assert_eq!(queue.select("c").map(|track| track.id.as_str()), Some("c"));
        assert_eq!(queue.order, shuffled_order);
        assert!(queue.is_shuffled());
    }

    #[test]
    fn replacing_tracks_preserves_shuffle_and_repeat_modes() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        queue.set_shuffle(true, 42);
        queue.set_repeat(RepeatMode::All);

        queue.replace_preserving_modes(tracks(), Some("c"), 77);

        assert!(queue.is_shuffled());
        assert_eq!(queue.repeat(), RepeatMode::All);
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("c"));
        assert_eq!(queue.order.len(), queue.tracks.len());
        assert_eq!(queue.normal_order.len(), queue.tracks.len());
    }

    #[test]
    fn replacing_with_empty_tracks_preserves_modes_without_invalid_selection() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        queue.set_shuffle(true, 42);
        queue.set_repeat(RepeatMode::One);

        queue.replace_preserving_modes(Vec::new(), None, 77);

        assert!(queue.is_shuffled());
        assert_eq!(queue.repeat(), RepeatMode::One);
        assert_eq!(queue.current(), None);
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn removing_an_item_while_shuffled_keeps_normal_order_consistent() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        queue.set_shuffle(true, 42);

        let removed_index = queue
            .ordered_tracks()
            .position(|track| track.id == "c")
            .expect("track c must remain in shuffled queue");
        assert!(queue.remove_item(removed_index));
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("b"));

        queue.set_shuffle(false, 42);
        assert_eq!(
            queue
                .ordered_tracks()
                .map(|track| track.id.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
        assert_eq!(queue.order.len(), queue.tracks.len());
        assert_eq!(queue.normal_order.len(), queue.tracks.len());
    }

    #[test]
    fn shuffle_is_repeatable_for_same_seed() {
        let mut first = PlaybackQueue::default();
        let mut second = PlaybackQueue::default();
        first.replace(tracks(), Some("a"));
        second.replace(tracks(), Some("a"));
        first.set_shuffle(true, 1234);
        second.set_shuffle(true, 1234);
        assert_eq!(first.order, second.order);
    }
}
