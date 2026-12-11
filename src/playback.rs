use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};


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
    current_order_index: Option<usize>,
    repeat: RepeatMode,
    shuffle: bool,
}

impl PlaybackQueue {
    pub fn replace(&mut self, tracks: Vec<QueueTrack>, selected_id: Option<&str>) {
        self.tracks = tracks;
        self.order = (0..self.tracks.len()).collect();
        self.shuffle = false;
        self.current_order_index = selected_id
            .and_then(|id| self.tracks.iter().position(|track| track.id == id))
            .and_then(|track_index| self.order.iter().position(|&index| index == track_index))
            .or_else(|| (!self.order.is_empty()).then_some(0));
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
        let current_track = self.current().map(|track| track.id.clone());
        self.order = (0..self.tracks.len()).collect();
        if enabled {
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
        }
        self.shuffle = enabled;
        self.current_order_index = current_track
            .as_deref()
            .and_then(|id| self.tracks.iter().position(|track| track.id == id))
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
    completion_reported: bool,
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
            volume: 1.0,
            completion_reported: false,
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
        self.sink.append(decoder);
        self.sink.play();
        self.current_path = Some(path.to_path_buf());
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
        if self.sink.is_paused() {
            self.sink.play();
            Ok(true)
        } else {
            self.sink.pause();
            Ok(false)
        }
    }

    pub fn stop(&mut self) {
        // Emptying the sink makes the existing toggle path restart the current
        // file from the beginning instead of resuming after the timer expires.
        self.sink.stop();
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.sink.set_volume(self.volume);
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
        !self.sink.is_paused() && !self.sink.empty()
    }

    /// Returns true exactly once when an actively playing track reaches EOF.
    /// Paused sinks and players that have never started a track are ignored.
    pub fn take_completion(&mut self) -> bool {
        if self.current_path.is_none() || self.sink.is_paused() || !self.sink.empty() {
            return false;
        }
        if self.completion_reported {
            return false;
        }
        self.completion_reported = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{PlaybackQueue, QueueTrack, RepeatMode};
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
        assert!(!timer.take_track_completion());
        assert!(timer.take_track_completion());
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
