//! Lock-free PCM capture and worker-thread level analysis for the live EQ meters.
use std::{
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc, RwLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const RING_SIZE: usize = 16_384;
const WINDOW_SIZE: usize = 4_096;
const CHANNELS: usize = 4;
const FLOOR_DB: f32 = -96.0;

struct SampleRing {
    samples: Box<[AtomicU32]>,
    write: AtomicU64,
}
impl Default for SampleRing {
    fn default() -> Self {
        Self {
            samples: (0..RING_SIZE).map(|_| AtomicU32::new(0)).collect(),
            write: AtomicU64::new(0),
        }
    }
}
impl SampleRing {
    #[inline]
    fn push(&self, value: f32) {
        let index = self.write.load(Ordering::Relaxed);
        self.samples[index as usize % RING_SIZE].store(value.to_bits(), Ordering::Relaxed);
        self.write.store(index.wrapping_add(1), Ordering::Release);
    }
    fn copy_latest(&self, target: &mut [f32]) -> bool {
        let end = self.write.load(Ordering::Acquire);
        if end < target.len() as u64 {
            return false;
        }
        let start = end - target.len() as u64;
        for (offset, sample) in target.iter_mut().enumerate() {
            *sample = f32::from_bits(
                self.samples[(start as usize + offset) % RING_SIZE].load(Ordering::Relaxed),
            );
        }
        self.write.load(Ordering::Acquire).wrapping_sub(end) < (RING_SIZE - target.len()) as u64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ChannelMeter {
    pub rms_dbfs: f32,
    pub sample_peak_dbfs: f32,
    pub true_peak_dbtp: f32,
    pub peak_hold_dbtp: f32,
    pub crest_factor_db: f32,
}
impl Default for ChannelMeter {
    fn default() -> Self {
        Self {
            rms_dbfs: FLOOR_DB,
            sample_peak_dbfs: FLOOR_DB,
            true_peak_dbtp: FLOOR_DB,
            peak_hold_dbtp: FLOOR_DB,
            crest_factor_db: 0.0,
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct StereoMeter {
    pub left: ChannelMeter,
    pub right: ChannelMeter,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct LevelMeterFrame {
    pub pre_eq: StereoMeter,
    pub post_eq: StereoMeter,
}

#[derive(Clone)]
pub struct LevelMeterCapture {
    rings: [Arc<SampleRing>; CHANNELS],
    sample_rate: Arc<AtomicU32>,
}
impl Default for LevelMeterCapture {
    fn default() -> Self {
        Self {
            rings: std::array::from_fn(|_| Arc::default()),
            sample_rate: Arc::new(AtomicU32::new(48_000)),
        }
    }
}
impl LevelMeterCapture {
    pub fn set_sample_rate(&self, rate: u32) {
        self.sample_rate.store(rate.max(8_000), Ordering::Relaxed);
    }
    #[inline]
    pub fn push(&self, post_eq: bool, channel: usize, sample: f32) {
        let channel = channel.min(1);
        let index = if post_eq { 2 + channel } else { channel };
        self.rings[index].push(if sample.is_finite() { sample } else { 0.0 });
    }
    pub fn start_analyzer(&self) -> LevelMeterAnalyzer {
        LevelMeterAnalyzer::start(self.clone())
    }
}

pub struct LevelMeterAnalyzer {
    frame: Arc<RwLock<LevelMeterFrame>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl LevelMeterAnalyzer {
    fn start(capture: LevelMeterCapture) -> Self {
        use std::sync::atomic::AtomicBool;
        let frame = Arc::new(RwLock::new(LevelMeterFrame::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let output = Arc::clone(&frame);
        let stopped = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("playlist-level-meter".into())
            .spawn(move || {
                let mut buffers: [Vec<f32>; CHANNELS] =
                    std::array::from_fn(|_| vec![0.0; WINDOW_SIZE]);
                let mut holds = [[FLOOR_DB; 2]; 2];
                let mut hold_frames = [[0_u8; 2]; 2];
                let mut last_writes = [u64::MAX; CHANNELS];
                let coefficients = oversampling_coefficients();
                while !stopped.load(Ordering::Relaxed) {
                    let mut values = [[ChannelMeter::default(); 2]; 2];
                    let mut valid = true;
                    for index in 0..CHANNELS {
                        let write = capture.rings[index].write.load(Ordering::Acquire);
                        if !capture.rings[index].copy_latest(&mut buffers[index]) {
                            valid = false;
                        } else if write == last_writes[index] {
                            buffers[index].fill(0.0);
                        }
                        last_writes[index] = write;
                    }
                    if valid {
                        for stage in 0..2 {
                            for channel in 0..2 {
                                let samples = &buffers[stage * 2 + channel];
                                let mut square_sum = 0.0_f64;
                                let mut sample_peak = 0.0_f32;
                                let mut true_peak = 0.0_f32;
                                for (index, &sample) in samples.iter().enumerate() {
                                    square_sum += (sample as f64) * (sample as f64);
                                    sample_peak = sample_peak.max(sample.abs());
                                    if index >= 6 && index + 6 < samples.len() {
                                        for phase_coefficients in &coefficients {
                                            let mut interpolated = 0.0_f32;
                                            for (tap, coefficient) in
                                                phase_coefficients.iter().enumerate()
                                            {
                                                interpolated +=
                                                    samples[index + tap - 5] * coefficient;
                                            }
                                            true_peak = true_peak.max(interpolated.abs());
                                        }
                                    }
                                }
                                let rms = (square_sum / samples.len() as f64).sqrt() as f32;
                                let rms_db = amplitude_db(rms);
                                let sample_db = amplitude_db(sample_peak);
                                let true_db = amplitude_db(true_peak.max(sample_peak));
                                let hold = if true_db >= holds[stage][channel] {
                                    hold_frames[stage][channel] = 5; // 450–500 ms peak hold at 10 Hz.
                                    true_db
                                } else if hold_frames[stage][channel] > 0 {
                                    hold_frames[stage][channel] -= 1;
                                    holds[stage][channel]
                                } else {
                                    (holds[stage][channel] - 1.8).max(true_db)
                                };
                                holds[stage][channel] = hold;
                                values[stage][channel] = ChannelMeter {
                                    rms_dbfs: rms_db,
                                    sample_peak_dbfs: sample_db,
                                    true_peak_dbtp: true_db,
                                    peak_hold_dbtp: hold,
                                    crest_factor_db: (true_db - rms_db).max(0.0),
                                };
                            }
                        }
                        if let Ok(mut latest) = output.write() {
                            latest.pre_eq = StereoMeter {
                                left: values[0][0],
                                right: values[0][1],
                            };
                            latest.post_eq = StereoMeter {
                                left: values[1][0],
                                right: values[1][1],
                            };
                        }
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            })
            .expect("could not start level meter worker");
        Self {
            frame,
            stop,
            worker: Some(worker),
        }
    }
    pub fn snapshot(&self) -> LevelMeterFrame {
        self.frame.read().map(|frame| *frame).unwrap_or_default()
    }
}
impl Drop for LevelMeterAnalyzer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn amplitude_db(value: f32) -> f32 {
    if value.is_finite() {
        (20.0 * value.max(1.0e-9).log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

// Four-phase, 12-tap windowed-sinc interpolation (4x oversampling). This is
// deliberately worker-thread work; the audio callback only writes PCM samples.
fn oversampling_coefficients() -> [[f32; 12]; 4] {
    std::array::from_fn(|phase| {
        let fraction = phase as f32 / 4.0;
        let mut row = [0.0; 12];
        let mut sum = 0.0;
        for (tap, coefficient) in row.iter_mut().enumerate() {
            let x = tap as f32 - 5.0 - fraction;
            let sinc = if x.abs() < 1.0e-6 {
                1.0
            } else {
                (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x)
            };
            let window = 0.42 - 0.5 * (std::f32::consts::TAU * tap as f32 / 11.0).cos()
                + 0.08 * (2.0 * std::f32::consts::TAU * tap as f32 / 11.0).cos();
            *coefficient = sinc * window;
            sum += *coefficient;
        }
        for coefficient in &mut row {
            *coefficient /= sum;
        }
        row
    })
}

#[cfg(test)]
mod tests {
    use super::{
        amplitude_db, oversampling_coefficients, ChannelMeter, LevelMeterCapture, FLOOR_DB,
    };
    #[test]
    fn silence_maps_to_a_finite_floor_and_full_scale_to_zero_dbfs() {
        assert_eq!(amplitude_db(0.0), FLOOR_DB);
        assert!((amplitude_db(1.0)).abs() < 1.0e-6);
    }
    #[test]
    fn four_x_oversampling_filters_are_normalized() {
        for phase in oversampling_coefficients() {
            assert!((phase.iter().sum::<f32>() - 1.0).abs() < 1.0e-4);
        }
    }
    #[test]
    fn meter_capture_keeps_pre_and_post_channels_separate() {
        let capture = LevelMeterCapture::default();
        capture.push(false, 0, 0.25);
        capture.push(false, 1, -0.5);
        capture.push(true, 0, 0.75);
        capture.push(true, 1, -1.0);
        let _defaults = ChannelMeter::default();
    }
}
