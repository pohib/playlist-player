//! Real-time audio capture with FFT analysis isolated from the output callback.
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, RwLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
pub const SPECTRUM_BARS: usize = 96;
const RING_SIZE: usize = 65_536;
const DEFAULT_FFT_SIZE: usize = 8_192;
const TRANSIENT_FFT_SIZE: usize = 2_048;
const MIN_FREQUENCY: f32 = 20.0;
const MAX_FREQUENCY: f32 = 20_000.0;
const VALID_FFT_SIZES: [usize; 5] = [2_048, 4_096, 8_192, 16_384, 32_768];

fn valid_fft_size(requested: u32) -> usize {
    VALID_FFT_SIZES
        .iter()
        .copied()
        .min_by_key(|candidate| candidate.abs_diff(requested as usize))
        .unwrap_or(DEFAULT_FFT_SIZE)
}
fn finite_clamp(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

struct SampleRing {
    samples: Box<[AtomicU32]>,
    write_index: AtomicU64,
}
impl Default for SampleRing {
    fn default() -> Self {
        Self {
            samples: (0..RING_SIZE)
                .map(|_| AtomicU32::new(0.0_f32.to_bits()))
                .collect(),
            write_index: AtomicU64::new(0),
        }
    }
}
impl SampleRing {
    #[inline]
    fn push(&self, sample: f32) {
        let index = self.write_index.load(Ordering::Relaxed);
        self.samples[index as usize % RING_SIZE].store(sample.to_bits(), Ordering::Relaxed);
        self.write_index
            .store(index.wrapping_add(1), Ordering::Release);
    }
    fn copy_latest(&self, target: &mut [f32]) -> bool {
        let end = self.write_index.load(Ordering::Acquire);
        self.copy_window_at(target, end)
    }

    fn copy_latest_if_updated(&self, target: &mut [f32], last_end: &mut u64) -> bool {
        let end = self.write_index.load(Ordering::Acquire);
        if end == *last_end || !self.copy_window_at(target, end) {
            return false;
        }
        *last_end = end;
        true
    }

    fn copy_window_at(&self, target: &mut [f32], end: u64) -> bool {
        if end < target.len() as u64 {
            return false;
        }
        let start = end - target.len() as u64;
        for (offset, sample) in target.iter_mut().enumerate() {
            *sample = f32::from_bits(
                self.samples[(start as usize + offset) % RING_SIZE].load(Ordering::Relaxed),
            );
        }
        self.write_index.load(Ordering::Acquire).wrapping_sub(end)
            < (RING_SIZE - target.len()) as u64
    }
}

#[derive(Clone, Copy)]
pub struct SpectrumFrame {
    pub sequence: u64,
    pub pre_eq: [f32; SPECTRUM_BARS],
    pub post_eq: [f32; SPECTRUM_BARS],
    pub pre_peaks: [f32; SPECTRUM_BARS],
    pub post_peaks: [f32; SPECTRUM_BARS],
    pub pre_eq_dbfs: [f32; SPECTRUM_BARS],
    pub post_eq_dbfs: [f32; SPECTRUM_BARS],
    pub pre_peak_dbfs: [f32; SPECTRUM_BARS],
    pub post_peak_dbfs: [f32; SPECTRUM_BARS],
    pub sample_rate: u32,
    pub fft_size: u32,
}
impl Default for SpectrumFrame {
    fn default() -> Self {
        Self {
            sequence: 0,
            pre_eq: [0.0; SPECTRUM_BARS],
            post_eq: [0.0; SPECTRUM_BARS],
            pre_peaks: [0.0; SPECTRUM_BARS],
            post_peaks: [0.0; SPECTRUM_BARS],
            pre_eq_dbfs: [-192.0; SPECTRUM_BARS],
            post_eq_dbfs: [-192.0; SPECTRUM_BARS],
            pre_peak_dbfs: [-192.0; SPECTRUM_BARS],
            post_peak_dbfs: [-192.0; SPECTRUM_BARS],
            sample_rate: 48_000,
            fft_size: DEFAULT_FFT_SIZE as u32,
        }
    }
}

#[derive(Clone)]
pub struct SpectrumCapture {
    pre_eq: Arc<SampleRing>,
    post_eq: Arc<SampleRing>,
    sample_rate: Arc<AtomicU32>,
    resolution: Arc<AtomicU32>,
    smoothing: Arc<AtomicU32>,
    peak_fall: Arc<AtomicU32>,
    sensitivity_db: Arc<AtomicU32>,
}
impl Default for SpectrumCapture {
    fn default() -> Self {
        Self {
            pre_eq: Arc::default(),
            post_eq: Arc::default(),
            sample_rate: Arc::new(AtomicU32::new(48_000)),
            resolution: Arc::new(AtomicU32::new(DEFAULT_FFT_SIZE as u32)),
            smoothing: Arc::new(AtomicU32::new(0.72_f32.to_bits())),
            peak_fall: Arc::new(AtomicU32::new(0.0035_f32.to_bits())),
            sensitivity_db: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
        }
    }
}
impl SpectrumCapture {
    pub fn set_sample_rate(&self, rate: u32) {
        self.sample_rate.store(rate.max(8_000), Ordering::Relaxed);
    }
    pub fn configure(&self, resolution: u32, smoothing: f32, peak_fall: f32, sensitivity_db: f32) {
        self.resolution
            .store(valid_fft_size(resolution) as u32, Ordering::Relaxed);
        self.smoothing.store(
            finite_clamp(smoothing, 0.72, 0.1, 0.95).to_bits(),
            Ordering::Relaxed,
        );
        self.peak_fall.store(
            finite_clamp(peak_fall, 0.0035, 0.001, 0.02).to_bits(),
            Ordering::Relaxed,
        );
        self.sensitivity_db.store(
            finite_clamp(sensitivity_db, 0.0, -24.0, 24.0).to_bits(),
            Ordering::Relaxed,
        );
    }
    #[inline]
    pub fn push_pre(&self, sample: f32) {
        self.pre_eq.push(sample.clamp(-1.0, 1.0));
    }
    #[inline]
    pub fn push_post(&self, sample: f32) {
        self.post_eq.push(sample.clamp(-1.0, 1.0));
    }
    pub fn start_analyzer(&self) -> SpectrumAnalyzer {
        SpectrumAnalyzer::start(self.clone())
    }
}

pub struct SpectrumAnalyzer {
    frame: Arc<RwLock<SpectrumFrame>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl SpectrumAnalyzer {
    fn start(capture: SpectrumCapture) -> Self {
        let frame = Arc::new(RwLock::new(SpectrumFrame::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let output = Arc::clone(&frame);
        let stopped = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("playlist-spectrum-fft".into())
            .spawn(move || {
                let mut resolution = DEFAULT_FFT_SIZE;
                let mut pre_samples = vec![0.0; resolution];
                let mut post_samples = vec![0.0; resolution];
                let mut pre_re = vec![0.0; resolution];
                let mut pre_im = vec![0.0; resolution];
                let mut post_re = vec![0.0; resolution];
                let mut post_im = vec![0.0; resolution];
                let mut last_processed_end = 0_u64;
                let mut transient_pre = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut transient_post = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut transient_pre_re = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut transient_pre_im = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut transient_post_re = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut transient_post_im = vec![0.0; TRANSIENT_FFT_SIZE];
                let mut pre_smooth = [0.0; SPECTRUM_BARS];
                let mut post_smooth = [0.0; SPECTRUM_BARS];
                let mut pre_peaks = [0.0; SPECTRUM_BARS];
                let mut post_peaks = [0.0; SPECTRUM_BARS];

                while !stopped.load(Ordering::Relaxed) {
                    let requested = valid_fft_size(capture.resolution.load(Ordering::Relaxed));
                    if requested != resolution {
                        resolution = requested;
                        pre_samples.resize(resolution, 0.0);
                        post_samples.resize(resolution, 0.0);
                        pre_re.resize(resolution, 0.0);
                        pre_im.resize(resolution, 0.0);
                        post_re.resize(resolution, 0.0);
                        post_im.resize(resolution, 0.0);
                        pre_smooth.fill(0.0);
                        post_smooth.fill(0.0);
                        pre_peaks.fill(0.0);
                        post_peaks.fill(0.0);
                    }

                    let pre_end = capture.pre_eq.write_index.load(Ordering::Acquire);
                    let post_end = capture.post_eq.write_index.load(Ordering::Acquire);
                    if pre_end == post_end
                        && pre_end != last_processed_end
                        && capture
                            .pre_eq
                            .copy_latest_if_updated(&mut pre_samples, &mut last_processed_end)
                        && capture.post_eq.copy_latest(&mut post_samples)
                    {
                        let rate = capture.sample_rate.load(Ordering::Relaxed).max(8_000);
                        let smoothing = f32::from_bits(capture.smoothing.load(Ordering::Relaxed))
                            .clamp(0.1, 0.95);
                        let peak_fall = f32::from_bits(capture.peak_fall.load(Ordering::Relaxed))
                            .clamp(0.001, 0.02);
                        let sensitivity =
                            f32::from_bits(capture.sensitivity_db.load(Ordering::Relaxed))
                                .clamp(-24.0, 24.0);
                        prepare_fft(&pre_samples, &mut pre_re, &mut pre_im);
                        prepare_fft(&post_samples, &mut post_re, &mut post_im);
                        fft(&mut pre_re, &mut pre_im);
                        fft(&mut post_re, &mut post_im);
                        let mut pre = aggregate_bands(&pre_re, &pre_im, rate, sensitivity);
                        let mut post = aggregate_bands(&post_re, &post_im, rate, sensitivity);

                        if resolution >= 16_384
                            && capture.pre_eq.copy_latest(&mut transient_pre)
                            && capture.post_eq.copy_latest(&mut transient_post)
                        {
                            prepare_fft(
                                &transient_pre,
                                &mut transient_pre_re,
                                &mut transient_pre_im,
                            );
                            prepare_fft(
                                &transient_post,
                                &mut transient_post_re,
                                &mut transient_post_im,
                            );
                            fft(&mut transient_pre_re, &mut transient_pre_im);
                            fft(&mut transient_post_re, &mut transient_post_im);
                            let fast_pre = aggregate_bands(
                                &transient_pre_re,
                                &transient_pre_im,
                                rate,
                                sensitivity,
                            );
                            let fast_post = aggregate_bands(
                                &transient_post_re,
                                &transient_post_im,
                                rate,
                                sensitivity,
                            );
                            for index in 0..SPECTRUM_BARS {
                                pre[index] = pre[index].max(fast_pre[index] * 0.82);
                                post[index] = post[index].max(fast_post[index] * 0.82);
                            }
                        }

                        let frame_scale = 1.0_f32;
                        let retention = smoothing.powf(frame_scale);
                        let attack = 1.0 - retention;
                        let fall = peak_fall * frame_scale;
                        for index in 0..SPECTRUM_BARS {
                            pre_smooth[index] += (pre[index] - pre_smooth[index]) * attack;
                            post_smooth[index] += (post[index] - post_smooth[index]) * attack;
                            pre_peaks[index] = (pre_peaks[index] - fall).max(pre_smooth[index]);
                            post_peaks[index] = (post_peaks[index] - fall).max(post_smooth[index]);
                        }
                        if let Ok(mut latest) = output.write() {
                            latest.pre_eq = pre_smooth;
                            latest.post_eq = post_smooth;
                            latest.pre_peaks = pre_peaks;
                            latest.post_peaks = post_peaks;
                            let span = 192.0 + sensitivity;
                            latest.pre_eq_dbfs =
                                std::array::from_fn(|index| pre_smooth[index] * span - span);
                            latest.post_eq_dbfs =
                                std::array::from_fn(|index| post_smooth[index] * span - span);
                            latest.pre_peak_dbfs =
                                std::array::from_fn(|index| pre_peaks[index] * span - span);
                            latest.post_peak_dbfs =
                                std::array::from_fn(|index| post_peaks[index] * span - span);
                            latest.sample_rate = rate;
                            latest.fft_size = resolution as u32;
                            latest.sequence = latest.sequence.wrapping_add(1);
                        }
                    }
                    thread::sleep(Duration::from_millis(16));
                }
            })
            .expect("could not start spectrum worker");
        Self {
            frame,
            stop,
            worker: Some(worker),
        }
    }
    pub fn snapshot(&self) -> SpectrumFrame {
        self.frame.read().map(|frame| *frame).unwrap_or_default()
    }
}
impl Drop for SpectrumAnalyzer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn prepare_fft(samples: &[f32], real: &mut [f32], imag: &mut [f32]) {
    let denominator = (samples.len() - 1).max(1) as f32;
    for index in 0..samples.len() {
        let hann = 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / denominator).cos();
        real[index] = samples[index] * hann;
        imag[index] = 0.0;
    }
}
fn fft(real: &mut [f32], imag: &mut [f32]) {
    let length = real.len();
    let mut reversed = 0usize;
    for index in 1..length {
        let mut bit = length >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if index < reversed {
            real.swap(index, reversed);
            imag.swap(index, reversed);
        }
    }
    let mut size = 2;
    while size <= length {
        let half = size / 2;
        let angle = -std::f32::consts::TAU / size as f32;
        let (step_sin, step_cos) = angle.sin_cos();
        for start in (0..length).step_by(size) {
            let (mut wr, mut wi) = (1.0_f32, 0.0_f32);
            for offset in 0..half {
                let even = start + offset;
                let odd = even + half;
                let odd_re = real[odd] * wr - imag[odd] * wi;
                let odd_im = real[odd] * wi + imag[odd] * wr;
                let even_re = real[even];
                let even_im = imag[even];
                real[even] = even_re + odd_re;
                imag[even] = even_im + odd_im;
                real[odd] = even_re - odd_re;
                imag[odd] = even_im - odd_im;
                let next_wr = wr * step_cos - wi * step_sin;
                wi = wr * step_sin + wi * step_cos;
                wr = next_wr;
            }
        }
        size <<= 1;
    }
}
fn aggregate_bands(
    real: &[f32],
    imag: &[f32],
    sample_rate: u32,
    sensitivity_db: f32,
) -> [f32; SPECTRUM_BARS] {
    let mut output = [0.0_f32; SPECTRUM_BARS];
    let fft_size = real.len();
    let rate = sample_rate.max(8_000) as f32;
    let max_frequency = MAX_FREQUENCY.min(rate * 0.49);
    let span = 192.0 + sensitivity_db.clamp(-24.0, 24.0);
    for (bar, level) in output.iter_mut().enumerate() {
        let low =
            MIN_FREQUENCY * (max_frequency / MIN_FREQUENCY).powf(bar as f32 / SPECTRUM_BARS as f32);
        let high = MIN_FREQUENCY
            * (max_frequency / MIN_FREQUENCY).powf((bar + 1) as f32 / SPECTRUM_BARS as f32);
        let start = ((low * fft_size as f32 / rate).floor() as usize).max(1);
        let end = ((high * fft_size as f32 / rate).ceil() as usize)
            .min(fft_size / 2)
            .max(start);
        let mut magnitude = 0.0_f32;
        for bin in start..=end {
            magnitude = magnitude.max(real[bin].hypot(imag[bin]) * (4.0 / fft_size as f32));
        }
        let dbfs = 20.0 * magnitude.max(1.0e-9).log10();
        *level = ((dbfs + span) / span).clamp(0.0, 1.0);
    }
    output
}

/// Measure the production FFT kernel without creating an audio device.
/// Used by the opt-in performance report; samples are deterministic and synthetic.
pub fn benchmark_fft(iterations: usize, requested_size: u32) -> Duration {
    let size = valid_fft_size(requested_size);
    let mut samples = vec![0.0_f32; size];
    for (index, sample) in samples.iter_mut().enumerate() {
        *sample = (std::f32::consts::TAU * index as f32 * 17.0 / size as f32).sin()
            * (0.25 + 0.75 * index as f32 / size as f32);
    }
    let mut real = vec![0.0_f32; size];
    let mut imaginary = vec![0.0_f32; size];
    let started = std::time::Instant::now();
    for _ in 0..iterations.max(1) {
        prepare_fft(&samples, &mut real, &mut imaginary);
        fft(&mut real, &mut imaginary);
        std::hint::black_box(real[size / 8]);
    }
    started.elapsed()
}

#[cfg(test)]
mod tests {
    use super::{
        aggregate_bands, fft, prepare_fft, valid_fft_size, DEFAULT_FFT_SIZE, SPECTRUM_BARS,
    };
    #[test]
    fn radix_two_fft_places_a_tone_in_the_expected_bin() {
        let mut samples = vec![0.0_f32; DEFAULT_FFT_SIZE];
        let target = 128usize;
        for (index, sample) in samples.iter_mut().enumerate() {
            *sample = (std::f32::consts::TAU * target as f32 * index as f32
                / DEFAULT_FFT_SIZE as f32)
                .sin();
        }
        let mut real = vec![0.0; DEFAULT_FFT_SIZE];
        let mut imag = vec![0.0; DEFAULT_FFT_SIZE];
        prepare_fft(&samples, &mut real, &mut imag);
        fft(&mut real, &mut imag);
        let peak = (1..DEFAULT_FFT_SIZE / 2)
            .max_by(|&left, &right| {
                real[left]
                    .hypot(imag[left])
                    .total_cmp(&real[right].hypot(imag[right]))
            })
            .unwrap();
        assert_eq!(peak, target);
    }
    #[test]
    fn aggregation_is_finite_and_normalized_for_supported_sizes() {
        for size in [2_048, 4_096, 8_192, 16_384, 32_768] {
            let mut real = vec![0.0; size];
            let imag = vec![0.0; size];
            real[128.min(size / 2 - 1)] = size as f32 * 0.25;
            let levels = aggregate_bands(&real, &imag, 48_000, 0.0);
            assert_eq!(levels.len(), SPECTRUM_BARS);
            assert!(levels
                .iter()
                .all(|value| value.is_finite() && (0.0..=1.0).contains(value)));
            assert!(levels.iter().any(|value| *value > 0.0));
        }
    }
    #[test]
    fn sample_ring_copies_recent_window_and_rejects_insufficient_samples() {
        use super::{SampleRing, RING_SIZE};
        let ring = SampleRing::default();
        let mut target = [0.0_f32; 4];
        let mut last_end = 0;
        assert!(!ring.copy_latest(&mut target));
        assert!(!ring.copy_latest_if_updated(&mut target, &mut last_end));
        for sample in 1..=4 {
            ring.push(sample as f32);
        }
        assert!(ring.copy_latest_if_updated(&mut target, &mut last_end));
        assert_eq!(target, [1.0, 2.0, 3.0, 4.0]);
        assert!(!ring.copy_latest_if_updated(&mut target, &mut last_end));
        for sample in 5..=(RING_SIZE + 4) {
            ring.push(sample as f32);
        }
        assert!(ring.copy_latest(&mut target));
        assert_eq!(
            target,
            [
                (RING_SIZE + 1) as f32,
                (RING_SIZE + 2) as f32,
                (RING_SIZE + 3) as f32,
                (RING_SIZE + 4) as f32,
            ]
        );
    }

    #[test]
    fn resolution_snaps_to_supported_fft_sizes() {
        assert_eq!(valid_fft_size(2_900), 2_048);
        assert_eq!(valid_fft_size(5_100), 4_096);
        assert_eq!(valid_fft_size(8_192), 8_192);
        assert_eq!(valid_fft_size(20_000), 16_384);
        assert_eq!(valid_fft_size(32_768), 32_768);
    }
}
