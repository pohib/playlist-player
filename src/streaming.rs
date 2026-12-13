//! Bounded, background Symphonia decoding for network-backed playback.
//!
//! The decoder runs away from Rodio's audio callback. A small synchronous
//! channel caps queued PCM memory; temporary starvation produces silence
//! rather than blocking the device thread.

use anyhow::{Context, Result};
use rodio::Source;
use std::{
    collections::VecDeque,
    io,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    errors::Error as SymphoniaError,
    formats::{FormatOptions, SeekMode, SeekTo},
    io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    probe::Hint,
    units::Time,
};

const PCM_QUEUE_CHUNKS: usize = 8;
const PCM_CHUNK_SAMPLES: usize = 8 * 1024;

/// Maximum number of decoded samples held in the channel, excluding the
/// current packet being decoded and the packet currently consumed by Rodio.
/// Each message is capped at PCM_CHUNK_SAMPLES, so queued PCM is at most 256 KiB.
pub const PCM_QUEUE_CAPACITY_CHUNKS: usize = PCM_QUEUE_CHUNKS;

struct PcmChunk {
    generation: u64,
    samples: Vec<f32>,
}

struct SeekRequest {
    position: Duration,
}

pub struct StreamingSource {
    receiver: Receiver<PcmChunk>,
    commands: SyncSender<SeekRequest>,
    generation: u64,
    shared_generation: Arc<AtomicU64>,
    seek_pending: Arc<AtomicBool>,
    seek_error: Arc<Mutex<Option<String>>>,
    wake_reader: Option<Arc<dyn Fn() + Send + Sync>>,
    current: VecDeque<f32>,
    channels: u16,
    sample_rate: u32,
    duration: Option<Duration>,
    finished: bool,
    buffering: Arc<AtomicBool>,
    decoder_error: Arc<Mutex<Option<String>>>,
}

impl StreamingSource {
    /// Start decoding an encoded, seekable stream on a dedicated worker.
    ///
    /// The reader may be a local file, a bounded spool reader, or a reader
    /// backed by a network download worker. It must not perform network I/O
    /// from Rodio's callback thread.
    pub fn from_reader<R>(reader: R) -> Result<Self>
    where
        R: MediaSource + 'static,
    {
        Self::from_reader_with_wake(reader, || {})
    }

    /// Start a decoder that can be interrupted while blocked at a growing
    /// stream's edge. The callback only wakes the reader; it never performs I/O.
    pub fn from_reader_with_wake<R>(
        reader: R,
        wake_reader: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self>
    where
        R: MediaSource + 'static,
    {
        let media = MediaSourceStream::new(Box::new(reader), MediaSourceStreamOptions::default());
        let probed = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                media,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .context("Не удалось определить формат аудиопотока")?;
        let mut format = probed.format;
        let track = format
            .default_track()
            .context("В аудиопотоке отсутствует основной трек")?;
        let track_id = track.id;
        let channels = track
            .codec_params
            .channels
            .context("В аудиопотоке не указано число каналов")?
            .count() as u16;
        let sample_rate = track
            .codec_params
            .sample_rate
            .context("В аудиопотоке не указана частота дискретизации")?;
        let duration = track
            .codec_params
            .n_frames
            .map(|frames| Duration::from_secs_f64(frames as f64 / sample_rate as f64));
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .context("Не удалось создать аудиодекодер")?;

        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let (command_sender, command_receiver) = mpsc::sync_channel(1);
        let wake_reader: Arc<dyn Fn() + Send + Sync> = Arc::new(wake_reader);
        let decoder_error = Arc::new(Mutex::new(None));
        let worker_error = Arc::clone(&decoder_error);
        let seek_error = Arc::new(Mutex::new(None));
        let worker_seek_error = Arc::clone(&seek_error);
        let shared_generation = Arc::new(AtomicU64::new(0));
        let worker_generation = Arc::clone(&shared_generation);
        let seek_pending = Arc::new(AtomicBool::new(false));
        let worker_seek_pending = Arc::clone(&seek_pending);
        let buffering = Arc::new(AtomicBool::new(true));
        let worker_buffering = Arc::clone(&buffering);

        thread::Builder::new()
            .name("playlist-audio-decoder".into())
            .spawn(move || {
                let decode_result = decode_packets(
                    &mut *format,
                    &mut *decoder,
                    track_id,
                    sender,
                    command_receiver,
                    worker_buffering,
                    worker_generation,
                    worker_seek_pending,
                    worker_seek_error,
                );
                if let Err(error) = decode_result {
                    if let Ok(mut slot) = worker_error.lock() {
                        *slot = Some(format!("{error:#}"));
                    }
                }
            })
            .context("Не удалось запустить фоновый аудиодекодер")?;

        Ok(Self {
            receiver,
            commands: command_sender,
            generation: 0,
            shared_generation,
            seek_pending,
            seek_error,
            wake_reader: Some(wake_reader),
            current: VecDeque::new(),
            channels,
            sample_rate,
            duration,
            finished: false,
            buffering,
            decoder_error,
        })
    }

    /// Use provider/library metadata when the container does not declare a
    /// reliable frame count. A duration reported by the decoder always wins.
    pub fn set_duration_hint(&mut self, duration: Duration) {
        if self.duration.is_none() && !duration.is_zero() {
            self.duration = Some(duration);
        }
    }

    /// Share buffering state with the player lifecycle monitor.
    pub fn buffering_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.buffering)
    }

    pub fn is_buffering(&self) -> bool {
        self.buffering.load(Ordering::Relaxed)
    }

    /// Share the decoder failure slot with the player lifecycle monitor.
    pub fn decoder_error_handle(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.decoder_error)
    }

    /// Returns an asynchronous decoder failure after queued PCM has drained.
    pub fn take_decoder_error(&self) -> Option<String> {
        self.decoder_error.lock().ok()?.take()
    }

    /// Share asynchronous seek failures with the player lifecycle monitor.
    pub fn seek_error_handle(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.seek_error)
    }

    fn sync_generation(&mut self) {
        let generation = self.shared_generation.load(Ordering::Acquire);
        if generation != self.generation {
            self.generation = generation;
            self.current.clear();
        }
    }

    fn refill(&mut self) -> bool {
        self.sync_generation();
        if self.seek_pending.load(Ordering::Acquire) {
            self.current.clear();
            self.buffering.store(true, Ordering::Relaxed);
            return true;
        }
        if self.finished {
            return false;
        }
        loop {
            match self.receiver.try_recv() {
                Ok(chunk) if chunk.generation == self.generation => {
                    self.buffering.store(false, Ordering::Relaxed);
                    self.current.extend(chunk.samples);
                    return true;
                }
                Ok(_) => continue,
                Err(TryRecvError::Empty) => {
                    self.buffering.store(true, Ordering::Relaxed);
                    return true;
                }
                Err(TryRecvError::Disconnected) => {
                    self.buffering.store(false, Ordering::Relaxed);
                    self.finished = true;
                    return false;
                }
            }
        }
    }

    #[cfg(test)]
    fn from_parts(receiver: Receiver<PcmChunk>, channels: u16, sample_rate: u32) -> Self {
        Self {
            receiver,
            commands: mpsc::sync_channel(1).0,
            generation: 0,
            shared_generation: Arc::new(AtomicU64::new(0)),
            seek_pending: Arc::new(AtomicBool::new(false)),
            seek_error: Arc::new(Mutex::new(None)),
            wake_reader: None,
            current: VecDeque::new(),
            channels,
            sample_rate,
            duration: None,
            finished: false,
            buffering: Arc::new(AtomicBool::new(false)),
            decoder_error: Arc::new(Mutex::new(None)),
        }
    }
}

fn apply_seek(
    format: &mut dyn symphonia::core::formats::FormatReader,
    decoder: &mut dyn symphonia::core::codecs::Decoder,
    track_id: u32,
    request: SeekRequest,
    generation: &mut u64,
    buffering: &AtomicBool,
    shared_generation: &AtomicU64,
    seek_pending: &AtomicBool,
    seek_error: &Mutex<Option<String>>,
) {
    let result = format
        .seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::from(request.position),
                track_id: Some(track_id),
            },
        )
        .map(|_| {
            decoder.reset();
            *generation = generation.wrapping_add(1);
            shared_generation.store(*generation, Ordering::Release);
            buffering.store(true, Ordering::Relaxed);
        })
        .map_err(|error| format!("Не удалось перемотать поток в загруженной области: {error}"));
    if let Err(error) = result {
        if let Ok(mut slot) = seek_error.lock() {
            *slot = Some(error);
        }
    }
    seek_pending.store(false, Ordering::Release);
}

fn decode_packets(
    format: &mut dyn symphonia::core::formats::FormatReader,
    decoder: &mut dyn symphonia::core::codecs::Decoder,
    track_id: u32,
    sender: SyncSender<PcmChunk>,
    commands: Receiver<SeekRequest>,
    buffering: Arc<AtomicBool>,
    shared_generation: Arc<AtomicU64>,
    seek_pending: Arc<AtomicBool>,
    seek_error: Arc<Mutex<Option<String>>>,
) -> Result<()> {
    let mut generation = 0_u64;
    loop {
        match commands.try_recv() {
            Ok(request) => apply_seek(
                format,
                decoder,
                track_id,
                request,
                &mut generation,
                &buffering,
                &shared_generation,
                &seek_pending,
                &seek_error,
            ),
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }

        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymphoniaError::IoError(error)) if error.kind() == io::ErrorKind::WouldBlock => {
                continue
            }
            Err(SymphoniaError::IoError(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(SymphoniaError::ResetRequired) => {
                anyhow::bail!("Аудиопоток потребовал сброса декодера")
            }
            Err(error) => return Err(error).context("Ошибка чтения аудиопакета"),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(error) => return Err(error).context("Ошибка декодирования аудиопакета"),
        };
        let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        samples.copy_interleaved_ref(decoded);
        let packet_generation = generation;
        let mut seek_applied = false;
        for chunk in samples.samples().chunks(PCM_CHUNK_SAMPLES) {
            let mut pending = Some(PcmChunk {
                generation,
                samples: chunk.to_vec(),
            });
            while let Some(chunk) = pending.take() {
                match sender.try_send(chunk) {
                    Ok(()) => buffering.store(false, Ordering::Relaxed),
                    Err(TrySendError::Disconnected(_)) => return Ok(()),
                    Err(TrySendError::Full(chunk)) => {
                        pending = Some(chunk);
                        match commands.recv_timeout(Duration::from_millis(5)) {
                            Ok(request) => {
                                apply_seek(
                                    format,
                                    decoder,
                                    track_id,
                                    request,
                                    &mut generation,
                                    &buffering,
                                    &shared_generation,
                                    &seek_pending,
                                    &seek_error,
                                );
                                seek_applied = true;
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        }
                    }
                }
            }
            if seek_applied || generation != packet_generation {
                break;
            }
        }
    }
    Ok(())
}

impl Iterator for StreamingSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        self.sync_generation();
        if self.seek_pending.load(Ordering::Acquire) {
            self.current.clear();
            self.buffering.store(true, Ordering::Relaxed);
            return Some(0.0);
        }
        if let Some(sample) = self.current.pop_front() {
            return Some(sample);
        }
        if !self.refill() {
            return None;
        }
        self.current.pop_front().or(Some(0.0))
    }
}

impl Source for StreamingSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.seek_pending.store(true, Ordering::Release);
        self.current.clear();
        match self.commands.try_send(SeekRequest { position }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.seek_pending.store(false, Ordering::Release);
                return Err(rodio::source::SeekError::Other(Box::new(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "another seek request is still pending",
                ))));
            }
            Err(TrySendError::Disconnected(_)) => {
                self.seek_pending.store(false, Ordering::Release);
                return Err(rodio::source::SeekError::Other(Box::new(io::Error::other(
                    "decoder worker stopped",
                ))));
            }
        }
        if let Some(wake) = &self.wake_reader {
            wake();
        }
        // The worker performs the actual format seek. Never wait here: Rodio
        // may call try_seek from the UI thread, and the target bytes may not
        // have arrived from the network yet. The callback reports buffering
        // while seek_pending is set; the worker owns the final buffering state.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Cursor, sync::mpsc};

    fn pcm_wave_fixture(seconds: u32) -> Vec<u8> {
        let sample_rate = 8_000_u32;
        let channels = 1_u16;
        let bits_per_sample = 16_u16;
        let frame_count = sample_rate * seconds;
        let data_size = frame_count * u32::from(channels) * u32::from(bits_per_sample / 8);
        let mut wav = Vec::with_capacity(44 + data_size as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_size).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&bits_per_sample.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_size.to_le_bytes());
        for frame in 0..frame_count {
            let second = (frame / sample_rate) as i16;
            let sample = second.saturating_mul(2_000);
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        wav
    }

    #[test]
    fn decoder_worker_seeks_to_time_and_discards_pre_seek_pcm() {
        let mut source = StreamingSource::from_reader(Cursor::new(pcm_wave_fixture(20)))
            .expect("PCM WAV fixture must probe");
        source
            .try_seek(Duration::from_secs(8))
            .expect("decoder worker must seek while PCM queue is full");

        // The request is accepted without waiting for the worker. Ignore
        // temporary silence while it repositions the reader and resumes
        // decoding, but keep the wait deterministic.
        let mut first_sample = None;
        for _ in 0..1_000 {
            let sample = source.next().expect("seeked stream must remain active");
            if sample.abs() > 0.4 {
                first_sample = Some(sample);
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        let first_sample = first_sample.expect("decoder must publish post-seek PCM");
        assert!(
            (0.4..0.6).contains(&first_sample),
            "expected the eight-second sample, got {first_sample}"
        );
    }

    #[test]
    fn duration_hint_fills_missing_container_duration_only() {
        let (_sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let mut source = StreamingSource::from_parts(receiver, 2, 48_000);
        assert_eq!(source.total_duration(), None);
        source.set_duration_hint(Duration::from_secs(123));
        assert_eq!(source.total_duration(), Some(Duration::from_secs(123)));
        source.set_duration_hint(Duration::from_secs(456));
        assert_eq!(source.total_duration(), Some(Duration::from_secs(123)));
    }

    #[test]
    fn bounded_queue_reports_capacity_and_stream_format() {
        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let source = StreamingSource::from_parts(receiver, 2, 48_000);
        assert_eq!(source.channels(), 2);
        assert_eq!(source.sample_rate(), 48_000);
        assert_eq!(PCM_QUEUE_CAPACITY_CHUNKS, 8);
        assert_eq!(
            PCM_QUEUE_CHUNKS * PCM_CHUNK_SAMPLES * std::mem::size_of::<f32>(),
            256 * 1024
        );
        drop(sender);
    }

    #[test]
    fn temporary_decoder_starvation_emits_silence_without_ending_source() {
        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let mut source = StreamingSource::from_parts(receiver, 2, 44_100);
        assert_eq!(source.next(), Some(0.0));
        assert!(source.is_buffering());
        sender
            .send(PcmChunk {
                generation: 0,
                samples: vec![0.25, -0.25],
            })
            .unwrap();
        assert_eq!(source.next(), Some(0.25));
        assert!(!source.is_buffering());
        assert_eq!(source.next(), Some(-0.25));
        assert_eq!(source.next(), Some(0.0));
    }

    #[test]
    fn source_discards_pcm_queued_before_a_seek_generation_change() {
        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let mut source = StreamingSource::from_parts(receiver, 1, 44_100);
        sender
            .send(PcmChunk {
                generation: 0,
                samples: vec![0.1, 0.2],
            })
            .unwrap();
        sender
            .send(PcmChunk {
                generation: 1,
                samples: vec![0.7, 0.8],
            })
            .unwrap();
        source.shared_generation.store(1, Ordering::Release);

        assert_eq!(source.next(), Some(0.7));
        assert_eq!(source.next(), Some(0.8));
    }

    #[test]
    fn pending_seek_silences_old_pcm_until_new_generation_arrives() {
        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let mut source = StreamingSource::from_parts(receiver, 1, 44_100);
        sender
            .send(PcmChunk {
                generation: 0,
                samples: vec![0.1, 0.2],
            })
            .unwrap();

        source.seek_pending.store(true, Ordering::Release);
        assert_eq!(source.next(), Some(0.0));

        source.shared_generation.store(1, Ordering::Release);
        source.seek_pending.store(false, Ordering::Release);
        sender
            .send(PcmChunk {
                generation: 1,
                samples: vec![0.7],
            })
            .unwrap();

        assert_eq!(source.next(), Some(0.7));
    }

    #[test]
    fn source_ends_only_after_sender_disconnects_and_queue_drains() {
        let (sender, receiver) = mpsc::sync_channel(PCM_QUEUE_CHUNKS);
        let mut source = StreamingSource::from_parts(receiver, 1, 44_100);
        sender
            .send(PcmChunk {
                generation: 0,
                samples: vec![0.5, 0.75],
            })
            .unwrap();
        drop(sender);
        assert_eq!(source.next(), Some(0.5));
        assert_eq!(source.next(), Some(0.75));
        assert_eq!(source.next(), None);
    }
}
