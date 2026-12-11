use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueTrack {
    pub id: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaybackQueue {
    tracks: Vec<QueueTrack>,
    current: Option<usize>,
}

impl PlaybackQueue {
    pub fn replace(&mut self, tracks: Vec<QueueTrack>, selected_id: Option<&str>) {
        self.tracks = tracks;
        self.current = selected_id
            .and_then(|id| self.tracks.iter().position(|track| track.id == id))
            .or_else(|| (!self.tracks.is_empty()).then_some(0));
    }

    pub fn current(&self) -> Option<&QueueTrack> {
        self.current.and_then(|index| self.tracks.get(index))
    }

    pub fn select(&mut self, id: &str) -> Option<&QueueTrack> {
        self.current = self.tracks.iter().position(|track| track.id == id);
        self.current()
    }

    pub fn next(&mut self) -> Option<&QueueTrack> {
        let index = self.current?;
        if index + 1 >= self.tracks.len() {
            return None;
        }
        self.current = Some(index + 1);
        self.current()
    }

    pub fn previous(&mut self) -> Option<&QueueTrack> {
        let index = self.current?;
        if index == 0 {
            return None;
        }
        self.current = Some(index - 1);
        self.current()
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
    use super::{PlaybackQueue, QueueTrack};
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
    fn queue_starts_at_selected_track_and_moves_in_order() {
        let mut queue = PlaybackQueue::default();
        queue.replace(tracks(), Some("b"));
        assert_eq!(queue.current().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(queue.next().map(|track| track.id.as_str()), Some("c"));
        assert_eq!(queue.next(), None);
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
        assert_eq!(queue.next(), None);
    }
}
