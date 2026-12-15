//! Real-time parametric equalizer for decoded PCM playback.
//!
//! The audio callback uses fixed-size coefficient/state arrays. Parameter edits
//! are published as one immutable-size snapshot and picked up once per audio
//! frame; no per-sample locks, allocations, or coefficient calculations occur.

use crate::{level_meter::LevelMeterCapture, spectrum::SpectrumCapture};
use rodio::Source;
use std::sync::{
    atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering},
    Arc, RwLock,
};
use std::time::Duration;

pub const MAX_EQ_BANDS: usize = 16;
const MAX_CHANNELS: usize = 8;
const CENTER_FREQUENCIES: [f32; MAX_EQ_BANDS] = [
    20.0, 35.0, 55.0, 90.0, 140.0, 220.0, 350.0, 520.0, 800.0, 1_200.0, 1_800.0, 3_000.0, 4_500.0,
    7_200.0, 11_000.0, 16_000.0,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EqFilterType {
    #[default]
    Peaking = 0,
    LowShelf = 1,
    HighShelf = 2,
    Notch = 3,
    BandPass = 4,
    AllPass = 5,
    LowPass = 6,
    HighPass = 7,
}

impl EqFilterType {
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::LowShelf,
            2 => Self::HighShelf,
            3 => Self::Notch,
            4 => Self::BandPass,
            5 => Self::AllPass,
            6 => Self::LowPass,
            7 => Self::HighPass,
            _ => Self::Peaking,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Peaking => "Bell",
            Self::LowShelf => "Low shelf",
            Self::HighShelf => "High shelf",
            Self::Notch => "Notch",
            Self::BandPass => "Band pass",
            Self::AllPass => "All pass",
            Self::LowPass => "Low pass",
            Self::HighPass => "High pass",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBand {
    pub frequency_hz: f32,
    pub gain_db: f32,
    pub q: f32,
    pub filter_type: EqFilterType,
    pub slope: u8,
    pub bypassed: bool,
    pub active: bool,
}

fn normalize_slope(slope: u8) -> u8 {
    if matches!(slope, 12 | 24 | 36 | 48) {
        slope
    } else {
        12
    }
}

fn butterworth_stage_q(slope: u8) -> &'static [f32] {
    match normalize_slope(slope) {
        24 => &[0.5412, 1.3065],
        36 => &[0.5176, std::f32::consts::FRAC_1_SQRT_2, 1.9319],
        48 => &[0.5098, 0.6013, 0.8999, 2.5629],
        _ => &[std::f32::consts::FRAC_1_SQRT_2],
    }
}

impl EqBand {
    pub fn with_active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn with_slope(mut self, slope: u8) -> Self {
        self.slope = normalize_slope(slope);
        self
    }

    pub fn new(frequency_hz: f32, gain_db: f32, q: f32) -> Self {
        Self::with_options(frequency_hz, gain_db, q, EqFilterType::Peaking, false)
    }

    pub fn with_options(
        frequency_hz: f32,
        gain_db: f32,
        q: f32,
        filter_type: EqFilterType,
        bypassed: bool,
    ) -> Self {
        Self {
            frequency_hz: finite_or(frequency_hz, 1_000.0).clamp(20.0, 20_000.0),
            gain_db: finite_or(gain_db, 0.0).clamp(-18.0, 18.0),
            q: finite_or(q, 1.0).clamp(0.1, 18.0),
            filter_type,
            slope: 12,
            bypassed,
            active: true,
        }
    }
}

impl Default for EqBand {
    fn default() -> Self {
        Self::new(1_000.0, 0.0, 1.0)
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub bands: [EqBand; MAX_EQ_BANDS],
    pub solo_band: Option<usize>,
    pub output_gain_db: f32,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bands: std::array::from_fn(|index| EqBand::new(CENTER_FREQUENCIES[index], 0.0, 1.0)),
            solo_band: None,
            output_gain_db: 0.0,
        }
    }
}

impl EqSettings {
    /// Enable the first free slot without reallocating the audio-thread state.
    pub fn add_band(&mut self) -> Option<usize> {
        let index = self.bands.iter().position(|band| !band.active)?;
        let frequency = CENTER_FREQUENCIES[index];
        self.bands[index] = EqBand::new(frequency, 0.0, 1.0);
        Some(index)
    }

    /// Disable a band while keeping at least one active filter.
    pub fn remove_band(&mut self, index: usize) -> bool {
        if index >= MAX_EQ_BANDS || !self.bands[index].active {
            return false;
        }
        if self.bands.iter().filter(|band| band.active).count() <= 1 {
            return false;
        }
        self.bands[index].active = false;
        self.bands[index].bypassed = true;
        if self.solo_band == Some(index) {
            self.solo_band = None;
        }
        true
    }

    pub fn active_band_count(&self) -> usize {
        self.bands.iter().filter(|band| band.active).count()
    }

    pub fn band_positions(&self) -> [f32; MAX_EQ_BANDS] {
        std::array::from_fn(|index| {
            (self.bands[index].frequency_hz.max(20.0) / 20.0).ln() / 1_000.0_f32.ln()
        })
    }

    /// Build a scalable SVG path for the cascaded minimum-phase response.
    /// This runs on the UI thread only when a control changes.
    pub fn response_path(&self, scale_db: f32) -> String {
        const POINTS: usize = 192;
        const WIDTH: f32 = 1_000.0;
        const HEIGHT: f32 = 300.0;
        let scale = finite_or(scale_db, 18.0).clamp(6.0, 24.0);
        let sample_rate = 48_000.0_f32;
        let max_frequency = 20_000.0_f32.min(sample_rate * 0.49);

        // Filter coefficients depend only on the current controls, not on the
        // sampled frequency. Build them once instead of recalculating 192 times.
        let mut coefficients = [[IDENTITY; 4]; MAX_EQ_BANDS];
        let mut stage_counts = [0_usize; MAX_EQ_BANDS];
        let mut band_gains = [1.0_f32; MAX_EQ_BANDS];
        if self.enabled {
            for (index, band) in self.bands.iter().enumerate() {
                if !band.active || band.bypassed || self.solo_band.is_some_and(|solo| solo != index)
                {
                    continue;
                }
                if self.solo_band.is_none()
                    && matches!(
                        band.filter_type,
                        EqFilterType::Peaking | EqFilterType::LowShelf | EqFilterType::HighShelf
                    )
                    && band.gain_db.abs() < 0.0001
                {
                    continue;
                }
                if self.solo_band == Some(index) {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, EqFilterType::BandPass);
                    stage_counts[index] = 1;
                } else if matches!(
                    band.filter_type,
                    EqFilterType::LowPass | EqFilterType::HighPass
                ) {
                    let stages = butterworth_stage_q(band.slope);
                    stage_counts[index] = stages.len();
                    band_gains[index] = 10.0_f32.powf(band.gain_db / 20.0);
                    for (stage, q) in stages.iter().enumerate() {
                        coefficients[index][stage] = biquad_coefficients(
                            sample_rate,
                            EqBand {
                                q: *q * band.q,
                                ..*band
                            },
                            band.filter_type,
                        );
                    }
                } else {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, band.filter_type);
                    stage_counts[index] = 1;
                }
            }
        }

        let mut path = String::with_capacity(POINTS * 24 + 32);
        use std::fmt::Write as _;
        // Walk the logarithmic frequency axis incrementally. This replaces
        // 192 powf calls per redraw with one powf and 191 multiplies.
        let frequency_step = (max_frequency / 20.0).powf(1.0 / (POINTS - 1) as f32);
        let mut frequency = 20.0_f32;
        for point in 0..POINTS {
            let progress = point as f32 / (POINTS - 1) as f32;
            let omega = std::f32::consts::TAU * frequency / sample_rate;
            let (sin, cos) = omega.sin_cos();
            let cos2 = cos * cos - sin * sin;
            let sin2 = 2.0 * cos * sin;
            let mut response_db = self.output_gain_db.clamp(-18.0, 18.0);
            for index in 0..MAX_EQ_BANDS {
                for coefficient in coefficients[index].iter().take(stage_counts[index]) {
                    response_db += biquad_magnitude_db(*coefficient, cos, sin, cos2, sin2);
                }
                if stage_counts[index] > 0 {
                    response_db += 20.0 * band_gains[index].log10();
                }
            }
            let x = progress * WIDTH;
            let y = HEIGHT * 0.5 - response_db.clamp(-scale, scale) / scale * (HEIGHT * 0.43);
            let _ = write!(
                path,
                "{} {:.2} {:.2}",
                if point == 0 { "M" } else { "L" },
                x,
                y
            );
            path.push(' ');
            frequency *= frequency_step;
        }
        path.push_str(" L 1000 150 L 0 150 Z");
        path
    }

    /// Build the isolated magnitude response for one selected band.
    ///
    /// The curve uses the same coefficients as the real-time DSP, but excludes
    /// every other band and output gain so the selected filter's contribution
    /// can be inspected without changing the audible signal.
    pub fn band_response_path(&self, index: usize, scale_db: f32) -> String {
        const POINTS: usize = 192;
        const WIDTH: f32 = 1_000.0;
        const HEIGHT: f32 = 300.0;
        let scale = finite_or(scale_db, 18.0).clamp(6.0, 24.0);
        let sample_rate = 48_000.0_f32;
        let max_frequency = 20_000.0_f32.min(sample_rate * 0.49);
        let flat = "M 0 150 L 1000 150".to_owned();
        let Some(band) = self.bands.get(index).copied() else {
            return flat;
        };
        if !self.enabled
            || !band.active
            || band.bypassed
            || self.solo_band.is_some_and(|solo| solo != index)
        {
            return flat;
        }

        let mut coefficients = [IDENTITY; 4];
        let solo = self.solo_band == Some(index);
        let response_type = if solo {
            EqFilterType::BandPass
        } else {
            band.filter_type
        };
        let stages = if !solo
            && matches!(
                response_type,
                EqFilterType::LowPass | EqFilterType::HighPass
            ) {
            butterworth_stage_q(band.slope)
        } else {
            &[band.q][..]
        };
        for (stage, q) in stages.iter().enumerate() {
            coefficients[stage] = biquad_coefficients(
                sample_rate,
                EqBand {
                    q: *q * band.q,
                    ..band
                },
                response_type,
            );
        }
        let gain_db = if !solo
            && matches!(
                response_type,
                EqFilterType::LowPass | EqFilterType::HighPass
            ) {
            band.gain_db
        } else {
            0.0
        };
        let frequency_step = (max_frequency / 20.0).powf(1.0 / (POINTS - 1) as f32);
        let mut frequency = 20.0_f32;
        let mut path = String::with_capacity(POINTS * 24);
        use std::fmt::Write as _;
        for point in 0..POINTS {
            let progress = point as f32 / (POINTS - 1) as f32;
            let omega = std::f32::consts::TAU * frequency / sample_rate;
            let (sin, cos) = omega.sin_cos();
            let cos2 = cos * cos - sin * sin;
            let sin2 = 2.0 * cos * sin;
            let mut response_db = gain_db;
            for coefficient in coefficients.iter().take(stages.len()) {
                response_db += biquad_magnitude_db(*coefficient, cos, sin, cos2, sin2);
            }
            let x = progress * WIDTH;
            let y = HEIGHT * 0.5 - response_db.clamp(-scale, scale) / scale * (HEIGHT * 0.43);
            let _ = write!(
                path,
                "{} {:.2} {:.2}",
                if point == 0 { "M" } else { "L" },
                x,
                y
            );
            path.push(' ');
            frequency *= frequency_step;
        }
        path
    }

    /// Locate the strongest peak and deepest valley on the combined response.
    /// The response path is sampled on the same logarithmic grid as the graph.
    pub fn response_extrema(&self) -> ((f32, f32), (f32, f32)) {
        const SCALE: f32 = 24.0;
        const HEIGHT: f32 = 300.0;
        let values = self
            .response_path(SCALE)
            .split_whitespace()
            .filter_map(|value| value.parse::<f32>().ok())
            .collect::<Vec<_>>();
        let mut peak = (0.0_f32, 20.0_f32);
        let mut valley = (0.0_f32, 20.0_f32);
        for (index, pair) in values.as_chunks::<2>().0.iter().take(192).enumerate() {
            let x = pair[0].clamp(0.0, 1_000.0);
            let y = pair[1].clamp(0.0, HEIGHT);
            let frequency = 20.0 * 1_000.0_f32.powf(x / 1_000.0);
            let gain_db = (HEIGHT * 0.5 - y) * SCALE / (HEIGHT * 0.43);
            if index == 0 || gain_db > peak.0 {
                peak = (gain_db, frequency);
            }
            if index == 0 || gain_db < valley.0 {
                valley = (gain_db, frequency);
            }
        }
        (peak, valley)
    }

    /// Conservative preamp headroom recommendation. Positive active band gains
    /// are summed so overlapping boosts cannot clip even when their exact
    /// center frequencies coincide. This intentionally favors safety over
    /// underestimating headroom.
    pub fn recommended_headroom_db(&self) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let positive_boost = self
            .bands
            .iter()
            .enumerate()
            .filter(|(index, band)| {
                band.active && !band.bypassed && self.solo_band.is_none_or(|solo| solo == *index)
            })
            .map(|(_, band)| band.gain_db.max(0.0))
            .sum::<f32>();
        -(positive_boost + self.output_gain_db.max(0.0)).clamp(0.0, 36.0)
    }

    /// Summarize opposing EQ moves across the audible spectrum.
    /// This diagnostic runs on the UI thread, never in the real-time audio callback.
    pub fn interaction_diagnostic(&self) -> String {
        const POINTS: usize = 96;
        let sample_rate = 48_000.0_f32;
        let max_frequency = 20_000.0_f32.min(sample_rate * 0.49);
        let mut coefficients = [[IDENTITY; 4]; MAX_EQ_BANDS];
        let mut stage_counts = [0_usize; MAX_EQ_BANDS];
        let mut gains = [1.0_f32; MAX_EQ_BANDS];

        if self.enabled {
            for (index, band) in self.bands.iter().enumerate() {
                if !band.active || band.bypassed || self.solo_band.is_some_and(|solo| solo != index)
                {
                    continue;
                }
                if self.solo_band.is_none()
                    && matches!(
                        band.filter_type,
                        EqFilterType::Peaking | EqFilterType::LowShelf | EqFilterType::HighShelf
                    )
                    && band.gain_db.abs() < 0.0001
                {
                    continue;
                }
                if self.solo_band == Some(index) {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, EqFilterType::BandPass);
                    stage_counts[index] = 1;
                } else if matches!(
                    band.filter_type,
                    EqFilterType::LowPass | EqFilterType::HighPass
                ) {
                    let stages = butterworth_stage_q(band.slope);
                    stage_counts[index] = stages.len();
                    gains[index] = 10.0_f32.powf(band.gain_db / 20.0);
                    for (stage, q) in stages.iter().enumerate() {
                        coefficients[index][stage] = biquad_coefficients(
                            sample_rate,
                            EqBand {
                                q: *q * band.q,
                                ..*band
                            },
                            band.filter_type,
                        );
                    }
                } else {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, band.filter_type);
                    stage_counts[index] = 1;
                }
            }
        }

        let frequency_step = (max_frequency / 20.0_f32).powf(1.0 / (POINTS - 1) as f32);
        let mut frequency = 20.0_f32;
        let mut max_cancellation = 0.0_f32;
        let mut cancellation_frequency = frequency;
        let mut peak_boost = 0.0_f32;
        let mut peak_cut = 0.0_f32;
        let mut max_contributors = 0_usize;

        for _ in 0..POINTS {
            let omega = std::f32::consts::TAU * frequency / sample_rate;
            let (sin, cos) = omega.sin_cos();
            let cos2 = cos * cos - sin * sin;
            let sin2 = 2.0 * cos * sin;
            let mut positive = 0.0_f32;
            let mut negative = 0.0_f32;
            let mut contributors = 0_usize;
            for index in 0..MAX_EQ_BANDS {
                if stage_counts[index] == 0 {
                    continue;
                }
                let mut contribution = 0.0_f32;
                for coefficient in coefficients[index].iter().take(stage_counts[index]) {
                    contribution += biquad_magnitude_db(*coefficient, cos, sin, cos2, sin2);
                }
                contribution += 20.0 * gains[index].log10();
                if contribution > 0.05 {
                    positive += contribution;
                    contributors += 1;
                } else if contribution < -0.05 {
                    negative += contribution;
                    contributors += 1;
                }
            }
            peak_boost = peak_boost.max(positive);
            peak_cut = peak_cut.min(negative);
            let cancellation = positive.min(-negative);
            if contributors >= 2 && cancellation > max_cancellation {
                max_cancellation = cancellation;
                cancellation_frequency = frequency;
            }
            max_contributors = max_contributors.max(contributors);
            frequency *= frequency_step;
        }

        let frequency_label = if cancellation_frequency >= 1_000.0 {
            format!("{:.1} kHz", cancellation_frequency / 1_000.0)
        } else {
            format!("{:.0} Hz", cancellation_frequency)
        };
        if max_cancellation < 0.1 {
            format!("Взаимодействие полос: усиление до +{peak_boost:.1} dB · срез до {peak_cut:.1} dB · заметной компенсации нет")
        } else {
            format!("Компенсация полос до {max_cancellation:.1} dB около {frequency_label} · одновременно влияют до {max_contributors} полос")
        }
    }

    /// Build an unwrapped phase-response SVG path for the active filter chain.
    /// Like the magnitude curve, this is evaluated only after a control change.
    pub fn phase_response_path(&self) -> String {
        const POINTS: usize = 192;
        const WIDTH: f32 = 1_000.0;
        const HEIGHT: f32 = 300.0;
        const PI: f32 = std::f32::consts::PI;
        let sample_rate = 48_000.0_f32;
        let max_frequency = 20_000.0_f32.min(sample_rate * 0.49);
        let mut coefficients = [[IDENTITY; 4]; MAX_EQ_BANDS];
        let mut stage_counts = [0_usize; MAX_EQ_BANDS];
        if self.enabled {
            for (index, band) in self.bands.iter().enumerate() {
                if !band.active || band.bypassed || self.solo_band.is_some_and(|solo| solo != index)
                {
                    continue;
                }
                if self.solo_band.is_none()
                    && matches!(
                        band.filter_type,
                        EqFilterType::Peaking | EqFilterType::LowShelf | EqFilterType::HighShelf
                    )
                    && band.gain_db.abs() < 0.0001
                {
                    continue;
                }
                if self.solo_band == Some(index) {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, EqFilterType::BandPass);
                    stage_counts[index] = 1;
                } else if matches!(
                    band.filter_type,
                    EqFilterType::LowPass | EqFilterType::HighPass
                ) {
                    let stages = butterworth_stage_q(band.slope);
                    stage_counts[index] = stages.len();
                    for (stage, q) in stages.iter().enumerate() {
                        coefficients[index][stage] = biquad_coefficients(
                            sample_rate,
                            EqBand {
                                q: *q * band.q,
                                ..*band
                            },
                            band.filter_type,
                        );
                    }
                } else {
                    coefficients[index][0] =
                        biquad_coefficients(sample_rate, *band, band.filter_type);
                    stage_counts[index] = 1;
                }
            }
        }

        let mut phases = [0.0_f32; POINTS];
        let frequency_step = (max_frequency / 20.0).powf(1.0 / (POINTS - 1) as f32);
        let mut frequency = 20.0_f32;
        let mut previous_phase = 0.0_f32;
        let mut unwrapped_phase = 0.0_f32;
        let mut min_phase = f32::INFINITY;
        let mut max_phase = f32::NEG_INFINITY;
        for (point, phase_slot) in phases.iter_mut().enumerate() {
            let omega = std::f32::consts::TAU * frequency / sample_rate;
            let (sin, cos) = omega.sin_cos();
            let cos2 = cos * cos - sin * sin;
            let sin2 = 2.0 * cos * sin;
            let mut phase = 0.0_f32;
            for index in 0..MAX_EQ_BANDS {
                for coefficient in coefficients[index].iter().take(stage_counts[index]) {
                    phase += biquad_phase(*coefficient, cos, sin, cos2, sin2);
                }
            }
            if point == 0 {
                unwrapped_phase = phase;
            } else {
                let mut delta = phase - previous_phase;
                while delta > PI {
                    delta -= 2.0 * PI;
                }
                while delta < -PI {
                    delta += 2.0 * PI;
                }
                unwrapped_phase += delta;
            }
            previous_phase = phase;
            *phase_slot = unwrapped_phase;
            min_phase = min_phase.min(unwrapped_phase);
            max_phase = max_phase.max(unwrapped_phase);
            frequency *= frequency_step;
        }

        // Fit the complete unwrapped response into the graph. Clamping to ±π
        // would hide additional rotations produced by cascaded filters.
        let phase_range = (max_phase - min_phase).max(0.01);
        let mut path = String::with_capacity(POINTS * 22);
        use std::fmt::Write as _;
        for (point, phase) in phases.iter().enumerate() {
            let x = point as f32 / (POINTS - 1) as f32 * WIDTH;
            let y = 12.0 + (max_phase - phase) / phase_range * (HEIGHT - 24.0);
            let _ = write!(
                path,
                "{} {:.2} {:.2}",
                if point == 0 { "M" } else { "L" },
                x,
                y
            );
            path.push(' ');
        }
        path
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn apply_preset(&mut self, preset: usize) {
        // Smoothly interpolate the established eight-point tone curves to
        // sixteen control bands so existing presets retain their character.
        const PRESETS: [[f32; MAX_EQ_BANDS]; 8] = [
            [0.0; MAX_EQ_BANDS],
            [
                6.0, 6.0, 6.0, 5.0, 4.0, 2.0, 0.0, -0.5, -1.0, -1.0, -1.0, -1.5, -2.0, -2.0, -2.0,
                -2.0,
            ],
            [
                -2.0, -2.0, -2.0, -1.5, -1.0, -0.5, 0.0, 2.0, 4.0, 4.0, 4.0, 5.0, 6.0, 6.0, 6.0,
                6.0,
            ],
            [
                -2.0, -2.0, -2.0, -1.0, 0.0, 2.0, 4.0, 3.5, 3.0, 3.0, 3.0, 1.0, -1.0, -1.0, -1.0,
                -1.0,
            ],
            [
                5.0, 5.0, 5.0, 4.0, 3.0, 0.5, -2.0, 0.5, 3.0, 3.0, 3.0, 4.0, 5.0, 5.0, 5.0, 5.0,
            ],
            [
                -1.0, -1.0, -1.0, 1.0, 3.0, 3.5, 4.0, 3.0, 2.0, 2.0, 2.0, 0.5, -1.0, -1.0, -1.0,
                -1.0,
            ],
            [
                5.0, 5.0, 5.0, 3.5, 2.0, 0.5, -1.0, 1.0, 3.0, 3.0, 3.0, 3.5, 4.0, 4.0, 4.0, 4.0,
            ],
            [
                3.0, 3.0, 3.0, 2.5, 2.0, 0.5, -1.0, 0.5, 2.0, 2.0, 2.0, 2.5, 3.0, 3.0, 3.0, 3.0,
            ],
        ];
        let gains = PRESETS.get(preset).unwrap_or(&PRESETS[0]);
        for (band, gain) in self.bands.iter_mut().zip(gains) {
            band.gain_db = *gain;
            band.bypassed = false;
            band.active = true;
        }
        self.solo_band = None;
    }
}

struct AtomicEqBand {
    frequency_hz: AtomicU32,
    gain_db: AtomicU32,
    q: AtomicU32,
    filter_type: AtomicU8,
    slope: AtomicU8,
    bypassed: AtomicBool,
    active: AtomicBool,
}

impl AtomicEqBand {
    fn new(band: EqBand) -> Self {
        Self {
            frequency_hz: AtomicU32::new(band.frequency_hz.to_bits()),
            gain_db: AtomicU32::new(band.gain_db.to_bits()),
            q: AtomicU32::new(band.q.to_bits()),
            filter_type: AtomicU8::new(band.filter_type as u8),
            slope: AtomicU8::new(band.slope),
            bypassed: AtomicBool::new(band.bypassed),
            active: AtomicBool::new(band.active),
        }
    }

    fn store(&self, band: EqBand) {
        self.frequency_hz
            .store(band.frequency_hz.to_bits(), Ordering::Relaxed);
        self.gain_db
            .store(band.gain_db.to_bits(), Ordering::Relaxed);
        self.q.store(band.q.to_bits(), Ordering::Relaxed);
        self.filter_type
            .store(band.filter_type as u8, Ordering::Relaxed);
        self.slope.store(band.slope, Ordering::Relaxed);
        self.bypassed.store(band.bypassed, Ordering::Relaxed);
        self.active.store(band.active, Ordering::Relaxed);
    }

    fn load(&self) -> EqBand {
        EqBand::with_options(
            f32::from_bits(self.frequency_hz.load(Ordering::Relaxed)),
            f32::from_bits(self.gain_db.load(Ordering::Relaxed)),
            f32::from_bits(self.q.load(Ordering::Relaxed)),
            EqFilterType::from_index(self.filter_type.load(Ordering::Relaxed) as usize),
            self.bypassed.load(Ordering::Relaxed),
        )
        .with_slope(self.slope.load(Ordering::Relaxed))
        .with_active(self.active.load(Ordering::Relaxed))
    }
}

struct EqShared {
    revision: AtomicU64,
    enabled: AtomicBool,
    bands: [AtomicEqBand; MAX_EQ_BANDS],
    solo_band: AtomicI32,
    output_gain_db: AtomicU32,
}

impl EqShared {
    fn new(settings: EqSettings) -> Self {
        Self {
            revision: AtomicU64::new(2),
            enabled: AtomicBool::new(settings.enabled),
            bands: std::array::from_fn(|index| AtomicEqBand::new(settings.bands[index])),
            solo_band: AtomicI32::new(settings.solo_band.map_or(-1, |index| index as i32)),
            output_gain_db: AtomicU32::new(settings.output_gain_db.to_bits()),
        }
    }

    fn load_settings(&self) -> EqSettings {
        EqSettings {
            enabled: self.enabled.load(Ordering::Relaxed),
            bands: std::array::from_fn(|index| self.bands[index].load()),
            solo_band: match self.solo_band.load(Ordering::Relaxed) {
                index if index >= 0 && (index as usize) < MAX_EQ_BANDS => Some(index as usize),
                _ => None,
            },
            output_gain_db: f32::from_bits(self.output_gain_db.load(Ordering::Relaxed)),
        }
    }

    fn store_settings(&self, settings: EqSettings) {
        self.enabled.store(settings.enabled, Ordering::Relaxed);
        for (target, band) in self.bands.iter().zip(settings.bands) {
            target.store(band);
        }
        self.solo_band.store(
            settings.solo_band.map_or(-1, |index| index as i32),
            Ordering::Relaxed,
        );
        self.output_gain_db
            .store(settings.output_gain_db.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct EqController {
    shared: Arc<EqShared>,
    ab_snapshots: Arc<RwLock<[Option<EqSettings>; 2]>>,
    spectrum: SpectrumCapture,
    level_meter: LevelMeterCapture,
}

impl Default for EqController {
    fn default() -> Self {
        Self {
            shared: Arc::new(EqShared::new(EqSettings::default())),
            ab_snapshots: Arc::new(RwLock::new([None, None])),
            spectrum: SpectrumCapture::default(),
            level_meter: LevelMeterCapture::default(),
        }
    }
}

impl EqController {
    /// A seqlock-style snapshot: the audio thread never waits for a UI lock.
    pub fn settings(&self) -> EqSettings {
        loop {
            let before = self.shared.revision.load(Ordering::Acquire);
            if before & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let settings = self.shared.load_settings();
            let after = self.shared.revision.load(Ordering::Acquire);
            if before == after {
                return settings;
            }
        }
    }

    pub fn update(&self, settings: EqSettings) {
        if self.settings() == settings {
            return;
        }
        // The UI is the sole writer. Odd revisions indicate a write in progress;
        // the final release increment publishes the entire fixed-size snapshot.
        self.shared.revision.fetch_add(1, Ordering::AcqRel);
        self.shared.store_settings(settings);
        self.shared.revision.fetch_add(1, Ordering::Release);
    }

    pub fn set_enabled(&self, enabled: bool) {
        let mut settings = self.settings();
        settings.enabled = enabled;
        self.update(settings);
    }

    pub fn apply_preset(&self, preset: usize) {
        let mut settings = self.settings();
        settings.apply_preset(preset);
        self.update(settings);
    }

    pub fn reset(&self) {
        self.update(EqSettings::default());
    }

    pub fn capture_ab(&self, slot: usize) -> bool {
        if slot > 1 {
            return false;
        }
        let Ok(mut snapshots) = self.ab_snapshots.write() else {
            return false;
        };
        snapshots[slot] = Some(self.settings());
        true
    }

    pub fn select_ab(&self, slot: usize) -> bool {
        if slot > 1 {
            return false;
        }
        let snapshot = self
            .ab_snapshots
            .read()
            .ok()
            .and_then(|snapshots| snapshots[slot]);
        if let Some(settings) = snapshot {
            self.update(settings);
            true
        } else {
            false
        }
    }

    pub fn has_ab(&self, slot: usize) -> bool {
        slot <= 1
            && self
                .ab_snapshots
                .read()
                .is_ok_and(|snapshots| snapshots[slot].is_some())
    }

    fn audio_snapshot(&self) -> Option<(u64, EqSettings)> {
        let before = self.shared.revision.load(Ordering::Acquire);
        if before & 1 == 1 {
            return None;
        }
        let settings = self.shared.load_settings();
        let after = self.shared.revision.load(Ordering::Acquire);
        (before == after).then_some((after, settings))
    }

    pub fn spectrum_capture(&self) -> SpectrumCapture {
        self.spectrum.clone()
    }

    pub fn level_meter_capture(&self) -> LevelMeterCapture {
        self.level_meter.clone()
    }

    pub fn process<S>(&self, source: S) -> EqSource<S>
    where
        S: Source<Item = f32>,
    {
        EqSource::new(source, self.clone())
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Coefficients {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct FilterState {
    z1: f32,
    z2: f32,
}

impl FilterState {
    #[inline]
    fn process(&mut self, input: f32, c: Coefficients) -> f32 {
        let output = c.b0 * input + self.z1;
        self.z1 = c.b1 * input - c.a1 * output + self.z2;
        self.z2 = c.b2 * input - c.a2 * output;
        output
    }
}

fn biquad_coefficients(sample_rate: f32, band: EqBand, filter_type: EqFilterType) -> Coefficients {
    let frequency = band.frequency_hz.min(sample_rate * 0.49).max(1.0);
    let omega = std::f32::consts::TAU * frequency / sample_rate.max(1.0);
    let (sin, cos) = omega.sin_cos();
    let alpha = sin / (2.0 * band.q);
    let amplitude = 10.0_f32.powf(band.gain_db / 40.0);
    let (b0, b1, b2, a0, a1, a2) = match filter_type {
        EqFilterType::Peaking => (
            1.0 + alpha * amplitude,
            -2.0 * cos,
            1.0 - alpha * amplitude,
            1.0 + alpha / amplitude,
            -2.0 * cos,
            1.0 - alpha / amplitude,
        ),
        EqFilterType::LowPass => (
            (1.0 - cos) * 0.5,
            1.0 - cos,
            (1.0 - cos) * 0.5,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        EqFilterType::HighPass => (
            (1.0 + cos) * 0.5,
            -(1.0 + cos),
            (1.0 + cos) * 0.5,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        EqFilterType::Notch => (1.0, -2.0 * cos, 1.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        EqFilterType::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        EqFilterType::AllPass => (
            1.0 - alpha,
            -2.0 * cos,
            1.0 + alpha,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        ),
        EqFilterType::LowShelf | EqFilterType::HighShelf => {
            let shelf_beta = std::f32::consts::SQRT_2 * amplitude.sqrt() * sin;
            if filter_type == EqFilterType::LowShelf {
                (
                    amplitude * ((amplitude + 1.0) - (amplitude - 1.0) * cos + shelf_beta),
                    2.0 * amplitude * ((amplitude - 1.0) - (amplitude + 1.0) * cos),
                    amplitude * ((amplitude + 1.0) - (amplitude - 1.0) * cos - shelf_beta),
                    (amplitude + 1.0) + (amplitude - 1.0) * cos + shelf_beta,
                    -2.0 * ((amplitude - 1.0) + (amplitude + 1.0) * cos),
                    (amplitude + 1.0) + (amplitude - 1.0) * cos - shelf_beta,
                )
            } else {
                (
                    amplitude * ((amplitude + 1.0) + (amplitude - 1.0) * cos + shelf_beta),
                    -2.0 * amplitude * ((amplitude - 1.0) + (amplitude + 1.0) * cos),
                    amplitude * ((amplitude + 1.0) + (amplitude - 1.0) * cos - shelf_beta),
                    (amplitude + 1.0) - (amplitude - 1.0) * cos + shelf_beta,
                    2.0 * ((amplitude - 1.0) - (amplitude + 1.0) * cos),
                    (amplitude + 1.0) - (amplitude - 1.0) * cos - shelf_beta,
                )
            }
        }
    };
    Coefficients {
        b0: b0 / a0,
        b1: b1 / a0,
        b2: b2 / a0,
        a1: a1 / a0,
        a2: a2 / a0,
    }
}

fn biquad_phase(coefficients: Coefficients, cos: f32, sin: f32, cos2: f32, sin2: f32) -> f32 {
    let nr = coefficients.b0 + coefficients.b1 * cos + coefficients.b2 * cos2;
    let ni = -coefficients.b1 * sin - coefficients.b2 * sin2;
    let dr = 1.0 + coefficients.a1 * cos + coefficients.a2 * cos2;
    let di = -coefficients.a1 * sin - coefficients.a2 * sin2;
    ni.atan2(nr) - di.atan2(dr)
}

fn biquad_magnitude_db(
    coefficients: Coefficients,
    cos: f32,
    sin: f32,
    cos2: f32,
    sin2: f32,
) -> f32 {
    let nr = coefficients.b0 + coefficients.b1 * cos + coefficients.b2 * cos2;
    let ni = -coefficients.b1 * sin - coefficients.b2 * sin2;
    let dr = 1.0 + coefficients.a1 * cos + coefficients.a2 * cos2;
    let di = -coefficients.a1 * sin - coefficients.a2 * sin2;
    20.0 * (nr.hypot(ni) / dr.hypot(di).max(1.0e-12))
        .max(1.0e-12)
        .log10()
}

const IDENTITY: Coefficients = Coefficients {
    b0: 1.0,
    b1: 0.0,
    b2: 0.0,
    a1: 0.0,
    a2: 0.0,
};

/// Source adapter applying a sixteen-band parametric EQ to interleaved PCM.
pub struct EqSource<S> {
    source: S,
    controller: EqController,
    coefficients: [[Coefficients; 4]; MAX_EQ_BANDS],
    stage_counts: [usize; MAX_EQ_BANDS],
    band_gains: [f32; MAX_EQ_BANDS],
    active_indices: [usize; MAX_EQ_BANDS],
    active_count: usize,
    states: [[[FilterState; 4]; MAX_EQ_BANDS]; MAX_CHANNELS],
    channels: usize,
    frame_position: usize,
    applied_revision: u64,
    enabled: bool,
    output_gain: f32,
    solo_band: Option<usize>,
    spectrum: SpectrumCapture,
    spectrum_pre_sum: f32,
    spectrum_post_sum: f32,
    level_meter: LevelMeterCapture,
}

impl<S> EqSource<S>
where
    S: Source<Item = f32>,
{
    fn new(source: S, controller: EqController) -> Self {
        let settings = controller.settings();
        let channels = (source.channels() as usize).clamp(1, MAX_CHANNELS);
        let sample_rate = source.sample_rate();
        let applied_revision = controller.shared.revision.load(Ordering::Acquire);
        let spectrum = controller.spectrum.clone();
        spectrum.set_sample_rate(sample_rate);
        let level_meter = controller.level_meter.clone();
        level_meter.set_sample_rate(sample_rate);
        let mut source_adapter = Self {
            source,
            controller,
            coefficients: [[IDENTITY; 4]; MAX_EQ_BANDS],
            stage_counts: [0; MAX_EQ_BANDS],
            band_gains: [1.0; MAX_EQ_BANDS],
            active_indices: [0; MAX_EQ_BANDS],
            active_count: 0,
            states: [[[FilterState::default(); 4]; MAX_EQ_BANDS]; MAX_CHANNELS],
            channels,
            frame_position: 0,
            applied_revision,
            enabled: settings.enabled,
            output_gain: 10.0_f32.powf(settings.output_gain_db / 20.0),
            solo_band: settings.solo_band,
            spectrum,
            spectrum_pre_sum: 0.0,
            spectrum_post_sum: 0.0,
            level_meter,
        };
        source_adapter.apply_settings(settings);
        source_adapter
    }

    fn apply_settings(&mut self, settings: EqSettings) {
        let sample_rate = self.source.sample_rate() as f32;
        self.enabled = settings.enabled;
        self.output_gain = 10.0_f32.powf(settings.output_gain_db.clamp(-18.0, 18.0) / 20.0);
        self.solo_band = settings.solo_band.filter(|index| *index < MAX_EQ_BANDS);
        let previous_active = self.active_indices;
        let previous_count = self.active_count;
        let previous_stage_counts = self.stage_counts;
        self.active_count = 0;
        for index in 0..MAX_EQ_BANDS {
            let band = settings.bands[index];
            let active = settings.enabled
                && band.active
                && !band.bypassed
                && self.solo_band.is_none_or(|solo| solo == index)
                && (self.solo_band == Some(index)
                    || !matches!(
                        band.filter_type,
                        EqFilterType::Peaking | EqFilterType::LowShelf | EqFilterType::HighShelf
                    )
                    || band.gain_db.abs() >= 0.0001);
            let was_active = previous_active[..previous_count].contains(&index);
            let slope_filter = matches!(
                band.filter_type,
                EqFilterType::LowPass | EqFilterType::HighPass
            );
            let is_solo = self.solo_band == Some(index);
            let stages = if !active {
                0
            } else if is_solo || !slope_filter {
                1
            } else {
                butterworth_stage_q(band.slope).len()
            };
            if active && (!was_active || previous_stage_counts[index] != stages) {
                for channel in &mut self.states {
                    channel[index] = [FilterState::default(); 4];
                }
            }
            self.stage_counts[index] = stages;
            self.band_gains[index] = if active && slope_filter && !is_solo {
                10.0_f32.powf(band.gain_db.clamp(-18.0, 18.0) / 20.0)
            } else {
                1.0
            };
            if active {
                self.active_indices[self.active_count] = index;
                self.active_count += 1;
            }
            self.coefficients[index] = [IDENTITY; 4];
            if active {
                if is_solo {
                    self.coefficients[index][0] =
                        biquad_coefficients(sample_rate, band, EqFilterType::BandPass);
                } else if slope_filter {
                    for (stage, q) in butterworth_stage_q(band.slope).iter().enumerate() {
                        self.coefficients[index][stage] = biquad_coefficients(
                            sample_rate,
                            EqBand {
                                q: *q * band.q,
                                ..band
                            },
                            band.filter_type,
                        );
                    }
                } else {
                    self.coefficients[index][0] =
                        biquad_coefficients(sample_rate, band, band.filter_type);
                }
            }
        }
    }

    fn refresh_settings(&mut self) {
        // Fast path: one atomic revision read per audio frame. The eight-band
        // snapshot is copied only after a real UI parameter change.
        let revision = self.controller.shared.revision.load(Ordering::Acquire);
        if revision == self.applied_revision || revision & 1 == 1 {
            return;
        }
        if let Some((revision, settings)) = self.controller.audio_snapshot() {
            self.apply_settings(settings);
            self.applied_revision = revision;
        }
    }
}

impl<S> Iterator for EqSource<S>
where
    S: Source<Item = f32>,
{
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let input = self.source.next()?;
        if self.frame_position == 0 {
            self.refresh_settings();
        }
        let channel = self.frame_position;
        if channel == 0 {
            self.spectrum_pre_sum = 0.0;
            self.spectrum_post_sum = 0.0;
        }
        self.frame_position = (self.frame_position + 1) % self.channels;
        let mut sample = input;
        self.level_meter.push(false, channel.min(1), input);
        if self.channels == 1 {
            self.level_meter.push(false, 1, input);
        }
        self.spectrum_pre_sum += input;
        if self.enabled {
            for active_position in 0..self.active_count {
                let index = self.active_indices[active_position];
                for stage in 0..self.stage_counts[index] {
                    sample = self.states[channel][index][stage]
                        .process(sample, self.coefficients[index][stage]);
                }
                sample *= self.band_gains[index];
            }
        }
        if (self.output_gain - 1.0).abs() > 0.0001 {
            sample *= self.output_gain;
        }
        self.level_meter.push(true, channel.min(1), sample);
        if self.channels == 1 {
            self.level_meter.push(true, 1, sample);
        }
        self.spectrum_post_sum += sample;
        if self.frame_position == 0 {
            let channel_scale = 1.0 / self.channels as f32;
            self.spectrum
                .push_pre(self.spectrum_pre_sum * channel_scale);
            self.spectrum
                .push_post(self.spectrum_post_sum * channel_scale);
        }
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.source.size_hint()
    }
}

impl<S> Source for EqSource<S>
where
    S: Source<Item = f32>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.source.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.source.try_seek(position)?;
        // A seek starts a new audio segment. Drop filter history and partial
        // meter frames so the old position cannot bleed into the new one.
        self.states = [[[FilterState::default(); 4]; MAX_EQ_BANDS]; MAX_CHANNELS];
        self.frame_position = 0;
        self.spectrum_pre_sum = 0.0;
        self.spectrum_post_sum = 0.0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::{buffer::SamplesBuffer, source::SeekError};

    struct SeekableSamples {
        samples: Vec<f32>,
        position: usize,
    }

    impl Iterator for SeekableSamples {
        type Item = f32;

        fn next(&mut self) -> Option<Self::Item> {
            let sample = self.samples.get(self.position).copied()?;
            self.position += 1;
            Some(sample)
        }

        fn size_hint(&self) -> (usize, Option<usize>) {
            let remaining = self.samples.len().saturating_sub(self.position);
            (remaining, Some(remaining))
        }
    }

    impl Source for SeekableSamples {
        fn current_frame_len(&self) -> Option<usize> {
            Some(self.samples.len().saturating_sub(self.position))
        }

        fn channels(&self) -> u16 {
            1
        }

        fn sample_rate(&self) -> u32 {
            1
        }

        fn total_duration(&self) -> Option<Duration> {
            Some(Duration::from_secs(self.samples.len() as u64))
        }

        fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
            self.position = (position.as_secs() as usize).min(self.samples.len());
            Ok(())
        }
    }

    #[test]
    fn low_cut_and_high_cut_points_use_real_filter_types_and_configurable_slope() {
        let low_cut = EqBand::with_options(
            30.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            EqFilterType::HighPass,
            false,
        )
        .with_slope(24);
        let high_cut = EqBand::with_options(
            18_000.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            EqFilterType::LowPass,
            false,
        )
        .with_slope(48);

        assert_eq!(low_cut.filter_type, EqFilterType::HighPass);
        assert_eq!(low_cut.frequency_hz, 30.0);
        assert_eq!(low_cut.slope, 24);
        assert_eq!(high_cut.filter_type, EqFilterType::LowPass);
        assert_eq!(high_cut.frequency_hz, 18_000.0);
        assert_eq!(high_cut.slope, 48);
    }

    #[test]
    fn cut_filter_q_changes_resonance_response_without_changing_slope() {
        let mut settings = EqSettings::default();
        settings.bands[0] =
            EqBand::with_options(1_000.0, 0.0, 1.0, EqFilterType::LowPass, false).with_slope(24);
        let neutral_q = settings.band_response_path(0, 18.0);
        settings.bands[0].q = 2.0;
        let boosted_q = settings.band_response_path(0, 18.0);
        assert_ne!(
            neutral_q, boosted_q,
            "cut-filter Q must change the response knee while retaining its selected slope"
        );
        assert_eq!(settings.bands[0].slope, 24);
    }

    #[test]
    fn equalizer_preserves_source_seek_support_and_resets_filter_history() {
        let controller = EqController::default();
        let source = SeekableSamples {
            samples: vec![0.1, 0.2, 0.3, 0.4],
            position: 0,
        };
        let mut source = controller.process(source);

        assert_eq!(source.next(), Some(0.1));
        source.try_seek(Duration::from_secs(2)).unwrap();
        assert_eq!(source.next(), Some(0.3));
    }

    fn render(controller: &EqController, samples: Vec<f32>, channels: u16, rate: u32) -> Vec<f32> {
        controller
            .process(SamplesBuffer::new(channels, rate, samples))
            .collect()
    }

    #[test]
    fn default_equalizer_is_a_transparent_pass_through() {
        let controller = EqController::default();
        let input = vec![0.1, -0.2, 0.3, -0.4, 0.5, -0.6];
        assert_eq!(render(&controller, input.clone(), 2, 48_000), input);
    }

    #[test]
    fn flat_default_skips_all_filter_stages_in_audio_hot_path() {
        let controller = EqController::default();
        let source = controller.process(SamplesBuffer::new(2, 48_000, vec![0.1; 16]));
        assert_eq!(source.active_count, 0);
    }

    #[test]
    fn active_filter_indices_stay_compact_after_live_bypass_updates() {
        let controller = EqController::default();
        let mut settings = controller.settings();
        settings.bands[1].gain_db = 6.0;
        settings.bands[5].gain_db = -4.0;
        controller.update(settings);

        let source = SamplesBuffer::new(1, 48_000, vec![0.1; 16]);
        let mut output = controller.process(source);
        assert_eq!(output.active_count, 2);
        assert_eq!(&output.active_indices[..output.active_count], &[1, 5]);
        assert!(output.next().is_some());

        let mut settings = controller.settings();
        settings.bands[1].bypassed = true;
        controller.update(settings);
        let _ = output.next();

        assert_eq!(output.active_count, 1);
        assert_eq!(&output.active_indices[..output.active_count], &[5]);
    }

    #[test]
    fn response_path_contains_a_finite_closed_logarithmic_curve() {
        let mut settings = EqSettings::default();
        settings.bands[0].gain_db = 6.0;
        let path = settings.response_path(18.0);
        assert!(path.starts_with("M "));
        assert!(path.ends_with(" L 1000 150 L 0 150 Z"));
        assert!(path.len() > 1_000);
    }

    #[test]
    fn butterworth_slopes_are_applied_by_the_realtime_dsp() {
        let render_rms = |slope| {
            let controller = EqController::default();
            let mut settings = controller.settings();
            settings.bands[0] =
                EqBand::with_options(1_000.0, 0.0, 1.0, EqFilterType::LowPass, false)
                    .with_slope(slope);
            controller.update(settings);
            let input = (0..48_000)
                .map(|index| (std::f32::consts::TAU * 8_000.0 * index as f32 / 48_000.0).sin())
                .collect::<Vec<_>>();
            let output = render(&controller, input, 1, 48_000);
            let tail = &output[24_000..];
            (tail.iter().map(|sample| sample * sample).sum::<f32>() / tail.len() as f32).sqrt()
        };

        let twelve_db = render_rms(12);
        let forty_eight_db = render_rms(48);
        assert!(twelve_db > 0.001);
        assert!(twelve_db.is_finite() && forty_eight_db.is_finite());
        assert!(
            forty_eight_db < twelve_db * 0.05,
            "48 dB/oct must attenuate the stop-band tone at least 26 dB more: 12 dB/oct RMS={twelve_db}, 48 dB/oct RMS={forty_eight_db}"
        );
    }

    #[test]
    fn butterworth_slope_changes_low_pass_attenuation_and_rejects_invalid_values() {
        let band = EqBand::with_options(1_000.0, 0.0, 1.0, EqFilterType::LowPass, false);
        let attenuation = |slope| {
            let omega = std::f32::consts::TAU * 8_000.0 / 48_000.0;
            let (sin, cos) = omega.sin_cos();
            let cos2 = cos * cos - sin * sin;
            let sin2 = 2.0 * cos * sin;
            butterworth_stage_q(slope)
                .iter()
                .map(|q| {
                    biquad_magnitude_db(
                        biquad_coefficients(48_000.0, EqBand { q: *q, ..band }, band.filter_type),
                        cos,
                        sin,
                        cos2,
                        sin2,
                    )
                })
                .sum::<f32>()
        };
        assert!(attenuation(48) < attenuation(12) - 30.0);
        assert_eq!(EqBand::new(1_000.0, 0.0, 1.0).with_slope(18).slope, 12);
    }

    #[test]
    fn selected_band_response_isolated_and_respects_bypass_and_master_state() {
        let mut settings = EqSettings::default();
        settings.bands[4] = EqBand::with_options(1_200.0, 9.0, 1.1, EqFilterType::Peaking, false);
        let flat = settings.band_response_path(4, 18.0);
        assert!(flat.starts_with("M "));
        assert!(flat.len() > 1_000);
        assert!(flat
            .split_whitespace()
            .filter_map(|v| v.parse::<f32>().ok())
            .all(f32::is_finite));

        settings.bands[4].bypassed = true;
        assert_eq!(settings.band_response_path(4, 18.0), "M 0 150 L 1000 150");
        settings.bands[4].bypassed = false;
        settings.enabled = false;
        assert_eq!(settings.band_response_path(4, 18.0), "M 0 150 L 1000 150");
        settings.enabled = true;
        settings.bands[4].active = false;
        assert_eq!(settings.band_response_path(4, 18.0), "M 0 150 L 1000 150");
        assert_eq!(
            settings.band_response_path(MAX_EQ_BANDS, 18.0),
            "M 0 150 L 1000 150"
        );
    }

    #[test]
    fn selected_low_pass_band_response_is_not_hidden_by_zero_gain() {
        let mut settings = EqSettings::default();
        settings.bands[2] = EqBand::with_options(1_000.0, 0.0, 0.707, EqFilterType::LowPass, false);
        let response = settings.band_response_path(2, 18.0);
        assert_ne!(response, "M 0 150 L 1000 150");
        assert!(response.contains("L "));
    }

    #[test]
    fn response_extrema_are_finite_and_track_combined_boost_and_cut() {
        let mut settings = EqSettings::default();
        settings.bands[5].active = true;
        settings.bands[5].gain_db = 8.0;
        settings.bands[5].frequency_hz = 500.0;
        settings.bands[10].active = true;
        settings.bands[10].gain_db = -6.0;
        settings.bands[10].frequency_hz = 4_000.0;
        let ((peak_db, peak_hz), (valley_db, valley_hz)) = settings.response_extrema();
        assert!(peak_db.is_finite() && peak_hz.is_finite());
        assert!(valley_db.is_finite() && valley_hz.is_finite());
        assert!(peak_db > 1.0);
        assert!(valley_db < -1.0);
        assert!((20.0..=20_000.0).contains(&peak_hz));
        assert!((20.0..=20_000.0).contains(&valley_hz));
    }

    #[test]
    fn headroom_recommendation_accounts_for_overlapping_boosts_and_bypass() {
        let mut settings = EqSettings::default();
        settings.bands[3].gain_db = 6.0;
        settings.bands[4].gain_db = 4.0;
        assert_eq!(settings.recommended_headroom_db(), -10.0);
        settings.solo_band = Some(3);
        assert_eq!(settings.recommended_headroom_db(), -6.0);
        settings.solo_band = None;
        settings.bands[4].bypassed = true;
        assert_eq!(settings.recommended_headroom_db(), -6.0);
        settings.enabled = false;
        assert_eq!(settings.recommended_headroom_db(), 0.0);
    }

    #[test]
    fn interaction_diagnostic_detects_boost_cut_cancellation_and_ignores_bypass() {
        let mut settings = EqSettings::default();
        settings.bands[6] = EqBand::new(800.0, 9.0, 1.0);
        settings.bands[7] = EqBand::new(800.0, -9.0, 1.0);
        let diagnostic = settings.interaction_diagnostic();
        assert!(diagnostic.contains("Компенсация полос"), "{diagnostic}");
        assert!(diagnostic.contains("dB"), "{diagnostic}");

        settings.bands[7].bypassed = true;
        let without_cut = settings.interaction_diagnostic();
        assert!(
            without_cut.contains("нет")
                || without_cut.contains("нет заметной")
                || without_cut.contains("компенсации нет"),
            "{without_cut}"
        );
        assert!(without_cut.is_ascii() || without_cut.contains("Взаимодействие"));
    }

    #[test]
    fn selected_band_response_obeys_solo_selection() {
        let mut settings = EqSettings::default();
        settings.bands[3] = EqBand::new(520.0, 8.0, 1.0);
        settings.bands[8] = EqBand::new(1_200.0, -6.0, 1.0);
        settings.solo_band = Some(3);
        assert_ne!(settings.band_response_path(3, 18.0), "M 0 150 L 1000 150");
        assert_eq!(settings.band_response_path(8, 18.0), "M 0 150 L 1000 150");
        settings.enabled = false;
        assert!(settings.interaction_diagnostic().contains("нет"));
    }

    #[test]
    fn phase_response_path_is_unwrapped_and_tracks_active_filters() {
        let mut settings = EqSettings::default();
        let flat = settings.phase_response_path();
        assert!(flat.starts_with("M "));
        assert!(flat.len() > 1_000);
        settings.bands[9] = EqBand::with_options(1_200.0, 6.0, 1.2, EqFilterType::Peaking, false);
        let shaped = settings.phase_response_path();
        assert_ne!(flat, shaped);
        let coordinates = shaped
            .split_whitespace()
            .filter_map(|value| value.parse::<f32>().ok())
            .collect::<Vec<_>>();
        assert_eq!(coordinates.len(), 2 * 192);
        assert!(coordinates.iter().all(|value| value.is_finite()));
        let y_values = coordinates
            .iter()
            .skip(1)
            .step_by(2)
            .copied()
            .collect::<Vec<_>>();
        assert!(y_values.iter().all(|value| (12.0..=288.0).contains(value)));
        assert!(y_values.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - y_values.iter().copied().fold(f32::INFINITY, f32::min) > 10.0,
            "phase response must use the complete unwrapped range rather than clipping at ±180 degrees");
        settings.bands[9].bypassed = true;
        assert_eq!(settings.phase_response_path(), flat);
    }

    #[test]
    fn disabled_equalizer_is_a_transparent_pass_through() {
        let controller = EqController::default();
        controller.set_enabled(false);
        let input = vec![0.1, -0.2, 0.3, -0.4];
        assert_eq!(render(&controller, input.clone(), 2, 48_000), input);
    }

    #[test]
    fn band_settings_are_clamped_and_non_finite_values_are_rejected() {
        let band = EqBand::new(50_000.0, 80.0, 0.01);
        assert_eq!(band.frequency_hz, 20_000.0);
        assert_eq!(band.gain_db, 18.0);
        assert_eq!(band.q, 0.1);
        let invalid = EqBand::new(f32::NAN, f32::INFINITY, f32::NAN);
        assert_eq!(invalid, EqBand::new(1_000.0, 0.0, 1.0));
    }

    #[test]
    fn peaking_gain_changes_energy_near_band_center() {
        let controller = EqController::default();
        let mut settings = controller.settings();
        settings.bands[9].gain_db = 9.0;
        controller.update(settings);
        let input = (0..48_000)
            .map(|index| (std::f32::consts::TAU * 1_200.0 * index as f32 / 48_000.0).sin() * 0.1)
            .collect::<Vec<_>>();
        let output = render(&controller, input.clone(), 1, 48_000);
        let input_energy = input.iter().skip(2_000).map(|v| v * v).sum::<f32>();
        let output_energy = output.iter().skip(2_000).map(|v| v * v).sum::<f32>();
        assert!(output_energy > input_energy * 2.0);
    }

    #[test]
    fn all_sixteen_bands_are_independent_and_live_updates_do_not_restart_source() {
        let controller = EqController::default();
        let source = SamplesBuffer::new(1, 48_000, vec![0.0; 128]);
        let mut output = controller.process(source);
        assert_eq!(output.next(), Some(0.0));
        let mut settings = controller.settings();
        settings.bands[15].frequency_hz = 16_000.0;
        settings.bands[15].gain_db = 6.0;
        controller.update(settings);
        assert_eq!(output.next(), Some(0.0));
        assert_eq!(output.active_count, 1);
        assert_eq!(output.active_indices[0], 15);
        assert_eq!(output.collect::<Vec<_>>().len(), 126);
    }

    #[test]
    fn filter_types_and_bypass_are_applied() {
        let controller = EqController::default();
        let mut settings = controller.settings();
        settings.bands[0] = EqBand::with_options(100.0, 9.0, 0.707, EqFilterType::LowShelf, false);
        controller.update(settings);
        let input = vec![0.1; 512];
        let boosted = render(&controller, input.clone(), 1, 48_000);
        assert!(boosted.iter().skip(64).sum::<f32>() > input.iter().skip(64).sum::<f32>());
        settings.bands[0].bypassed = true;
        controller.update(settings);
        assert_eq!(render(&controller, input.clone(), 1, 48_000), input);
    }

    #[test]
    fn sixteen_band_layout_spans_audible_frequency_range_and_presets_fill_all_bands() {
        let mut settings = EqSettings::default();
        assert_eq!(settings.bands.len(), 16);
        assert_eq!(settings.bands[0].frequency_hz, 20.0);
        assert_eq!(settings.bands[15].frequency_hz, 16_000.0);
        settings.apply_preset(1);
        assert_eq!(settings.bands.len(), 16);
        assert_eq!(settings.bands[0].gain_db, 6.0);
        assert_eq!(settings.bands[15].gain_db, -2.0);
    }

    #[test]
    fn dynamic_band_slots_can_be_added_removed_and_reused() {
        let mut settings = EqSettings::default();
        assert_eq!(settings.active_band_count(), MAX_EQ_BANDS);
        assert!(settings.remove_band(5));
        assert_eq!(settings.active_band_count(), MAX_EQ_BANDS - 1);
        assert!(!settings.bands[5].active);
        let added = settings.add_band().unwrap();
        assert_eq!(added, 5);
        assert!(settings.bands[added].active);
        assert_eq!(settings.bands[added].frequency_hz, CENTER_FREQUENCIES[5]);
        assert_eq!(settings.bands[added].gain_db, 0.0);
    }

    #[test]
    fn inactive_band_is_excluded_from_phase_response() {
        let mut settings = EqSettings::default();
        settings.bands[7].gain_db = 10.0;
        let active = settings.phase_response_path();
        settings.bands[7].active = false;
        assert_ne!(settings.phase_response_path(), active);
        settings.bands[7].active = true;
        assert_eq!(settings.phase_response_path(), active);
    }

    #[test]
    fn dynamic_bands_cannot_remove_the_last_active_filter() {
        let mut settings = EqSettings::default();
        for index in 1..MAX_EQ_BANDS {
            assert!(settings.remove_band(index));
        }
        assert_eq!(settings.active_band_count(), 1);
        assert!(!settings.remove_band(0));
        assert_eq!(settings.active_band_count(), 1);
        assert!(settings.add_band().is_some());
        assert_eq!(settings.active_band_count(), 2);
    }

    #[test]
    fn inactive_band_does_not_contribute_to_dsp_response() {
        let mut settings = EqSettings::default();
        settings.bands[4].gain_db = 12.0;
        let active_response = settings.response_path(18.0);
        settings.bands[4].active = false;
        assert_ne!(settings.response_path(18.0), active_response);
        settings.bands[4].active = true;
        assert_eq!(settings.response_path(18.0), active_response);
    }

    #[test]
    fn presets_and_ab_snapshots_restore_complete_state() {
        let controller = EqController::default();
        controller.apply_preset(1);
        let bass = controller.settings();
        assert_eq!(bass.bands[0].gain_db, 6.0);
        assert!(controller.capture_ab(0));
        controller.reset();
        assert_eq!(controller.settings().bands[0].gain_db, 0.0);
        assert!(controller.select_ab(0));
        assert_eq!(controller.settings(), bass);
        assert!(!controller.select_ab(1));
    }

    #[test]
    fn output_gain_is_applied_without_changing_eq_filter_state() {
        let controller = EqController::default();
        let mut settings = controller.settings();
        settings.output_gain_db = -6.0;
        controller.update(settings);
        let output = render(&controller, vec![0.5; 8], 1, 48_000);
        assert!(output[0] < 0.26 && output[0] > 0.24);
    }
}
