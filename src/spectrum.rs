//! Lock-free audio capture and off-thread FFT spectrum analysis.
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, RwLock,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
pub const SPECTRUM_BARS: usize = 96;
const RING_SIZE: usize = 32_768;
const FFT_SIZE: usize = 8_192;
const MIN_FREQUENCY: f32 = 20.0;
const MAX_FREQUENCY: f32 = 20_000.0;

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
    fn copy_latest(&self, target: &mut [f32; FFT_SIZE]) -> bool {
        let end = self.write_index.load(Ordering::Acquire);
        if end < FFT_SIZE as u64 {
            return false;
        }
        let start = end - FFT_SIZE as u64;
        for (offset, sample) in target.iter_mut().enumerate() {
            *sample = f32::from_bits(
                self.samples[(start as usize + offset) % RING_SIZE].load(Ordering::Relaxed),
            );
        }
        self.write_index.load(Ordering::Acquire).wrapping_sub(end) < RING_SIZE as u64
    }
}
#[derive(Clone, Copy)]
pub struct SpectrumFrame {
    pub pre_eq: [f32; SPECTRUM_BARS],
    pub post_eq: [f32; SPECTRUM_BARS],
    pub pre_peaks: [f32; SPECTRUM_BARS],
    pub post_peaks: [f32; SPECTRUM_BARS],
    pub sample_rate: u32,
}
impl Default for SpectrumFrame {
    fn default() -> Self {
        Self {
            pre_eq: [0.0; SPECTRUM_BARS],
            post_eq: [0.0; SPECTRUM_BARS],
            pre_peaks: [0.0; SPECTRUM_BARS],
            post_peaks: [0.0; SPECTRUM_BARS],
            sample_rate: 48_000,
        }
    }
}
#[derive(Clone)]
pub struct SpectrumCapture {
    pre_eq: Arc<SampleRing>,
    post_eq: Arc<SampleRing>,
    sample_rate: Arc<AtomicU32>,
}
impl Default for SpectrumCapture {
    fn default() -> Self {
        Self {
            pre_eq: Arc::default(),
            post_eq: Arc::default(),
            sample_rate: Arc::new(AtomicU32::new(48_000)),
        }
    }
}
impl SpectrumCapture {
    pub fn set_sample_rate(&self, rate: u32) {
        self.sample_rate.store(rate.max(8_000), Ordering::Relaxed);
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
                let mut pre_samples = [0.0_f32; FFT_SIZE];
                let mut post_samples = [0.0_f32; FFT_SIZE];
                let mut pre_re = vec![0.0_f32; FFT_SIZE];
                let mut pre_im = vec![0.0_f32; FFT_SIZE];
                let mut post_re = vec![0.0_f32; FFT_SIZE];
                let mut post_im = vec![0.0_f32; FFT_SIZE];
                let mut pre_smooth = [0.0_f32; SPECTRUM_BARS];
                let mut post_smooth = [0.0_f32; SPECTRUM_BARS];
                let mut pre_peaks = [0.0_f32; SPECTRUM_BARS];
                let mut post_peaks = [0.0_f32; SPECTRUM_BARS];
                while !stopped.load(Ordering::Relaxed) {
                    if capture.pre_eq.copy_latest(&mut pre_samples)
                        && capture.post_eq.copy_latest(&mut post_samples)
                    {
                        let rate = capture.sample_rate.load(Ordering::Relaxed);
                        prepare_fft(&pre_samples, &mut pre_re, &mut pre_im);
                        prepare_fft(&post_samples, &mut post_re, &mut post_im);
                        fft(&mut pre_re, &mut pre_im);
                        fft(&mut post_re, &mut post_im);
                        let pre = aggregate_bands(&pre_re, &pre_im, rate);
                        let post = aggregate_bands(&post_re, &post_im, rate);
                        for i in 0..SPECTRUM_BARS {
                            pre_smooth[i] = pre_smooth[i] * 0.72 + pre[i] * 0.28;
                            post_smooth[i] = post_smooth[i] * 0.72 + post[i] * 0.28;
                            pre_peaks[i] = (pre_peaks[i] - 0.0035).max(pre_smooth[i]);
                            post_peaks[i] = (post_peaks[i] - 0.0035).max(post_smooth[i]);
                        }
                        if let Ok(mut latest) = output.write() {
                            latest.pre_eq = pre_smooth;
                            latest.post_eq = post_smooth;
                            latest.pre_peaks = pre_peaks;
                            latest.post_peaks = post_peaks;
                            latest.sample_rate = rate;
                        }
                    }
                    thread::sleep(Duration::from_millis(33));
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
fn prepare_fft(samples: &[f32; FFT_SIZE], real: &mut [f32], imag: &mut [f32]) {
    let denominator = (FFT_SIZE - 1) as f32;
    for i in 0..FFT_SIZE {
        let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / denominator).cos();
        real[i] = samples[i] * hann;
        imag[i] = 0.0;
    }
}
fn fft(real: &mut [f32], imag: &mut [f32]) {
    let length = real.len();
    let mut reversed = 0usize;
    for i in 1..length {
        let mut bit = length >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if i < reversed {
            real.swap(i, reversed);
            imag.swap(i, reversed);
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
                let or = real[odd] * wr - imag[odd] * wi;
                let oi = real[odd] * wi + imag[odd] * wr;
                let er = real[even];
                let ei = imag[even];
                real[even] = er + or;
                imag[even] = ei + oi;
                real[odd] = er - or;
                imag[odd] = ei - oi;
                let next_wr = wr * step_cos - wi * step_sin;
                wi = wr * step_sin + wi * step_cos;
                wr = next_wr;
            }
        }
        size <<= 1;
    }
}
fn aggregate_bands(real: &[f32], imag: &[f32], sample_rate: u32) -> [f32; SPECTRUM_BARS] {
    let mut output = [0.0_f32; SPECTRUM_BARS];
    let rate = sample_rate.max(8_000) as f32;
    let max_frequency = MAX_FREQUENCY.min(rate * 0.5);
    for (bar, level) in output.iter_mut().enumerate() {
        let low =
            MIN_FREQUENCY * (max_frequency / MIN_FREQUENCY).powf(bar as f32 / SPECTRUM_BARS as f32);
        let high = MIN_FREQUENCY
            * (max_frequency / MIN_FREQUENCY).powf((bar + 1) as f32 / SPECTRUM_BARS as f32);
        let start = ((low * FFT_SIZE as f32 / rate).floor() as usize).max(1);
        let end = ((high * FFT_SIZE as f32 / rate).ceil() as usize).min(FFT_SIZE / 2);
        let mut magnitude = 0.0_f32;
        for bin in start..end.max(start + 1).min(FFT_SIZE / 2) {
            magnitude = magnitude.max(real[bin].hypot(imag[bin]) * (4.0 / FFT_SIZE as f32));
        }
        let dbfs = 20.0 * magnitude.max(1.0e-6).log10();
        *level = ((dbfs + 96.0) / 96.0).clamp(0.0, 1.0);
    }
    output
}
#[cfg(test)]
mod tests {
    use super::{aggregate_bands, fft, prepare_fft, FFT_SIZE, SPECTRUM_BARS};
    #[test]
    fn radix_two_fft_places_a_tone_in_the_expected_bin() {
        let mut samples = [0.0_f32; FFT_SIZE];
        let target = 128usize;
        for (i, sample) in samples.iter_mut().enumerate() {
            *sample = (std::f32::consts::TAU * target as f32 * i as f32 / FFT_SIZE as f32).sin();
        }
        let mut real = vec![0.0; FFT_SIZE];
        let mut imag = vec![0.0; FFT_SIZE];
        prepare_fft(&samples, &mut real, &mut imag);
        fft(&mut real, &mut imag);
        let peak = (1..FFT_SIZE / 2)
            .max_by(|&a, &b| real[a].hypot(imag[a]).total_cmp(&real[b].hypot(imag[b])))
            .unwrap();
        assert_eq!(peak, target);
    }
    #[test]
    fn aggregation_is_finite_and_normalized() {
        let mut real = vec![0.0; FFT_SIZE];
        let imag = vec![0.0; FFT_SIZE];
        real[128] = FFT_SIZE as f32 * 0.25;
        let levels = aggregate_bands(&real, &imag, 48_000);
        assert_eq!(levels.len(), SPECTRUM_BARS);
        assert!(levels
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        assert!(levels.iter().any(|v| *v > 0.0));
    }
}
