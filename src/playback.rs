use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
};

/// Keeps the device stream alive for the lifetime of the player.
pub struct AudioPlayer {
    _stream: OutputStream,
    output: OutputStreamHandle,
    sink: Sink,
    current_path: Option<PathBuf>,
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
        self.sink.stop();
        self.sink = Sink::try_new(&self.output).context("could not create playback sink")?;
        self.sink.append(decoder);
        self.sink.play();
        self.current_path = Some(path.to_path_buf());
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
}
