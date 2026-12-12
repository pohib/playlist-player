//! Real-time parametric equalizer for decoded PCM playback.
//!
//! Coefficients are refreshed only when the controller revision changes. The
//! audio iterator performs no allocation or coefficient calculation per sample.

use rodio::Source;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, RwLock,
};
use std::time::Duration;

const CENTER_FREQUENCIES: [f32; 5] = [60.0, 250.0, 1_000.0, 4_000.0, 12_000.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBand {
    pub frequency_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl EqBand {
    pub fn new(frequency_hz: f32, gain_db: f32, q: f32) -> Self {
        Self {
            frequency_hz: frequency_hz.clamp(20.0, 20_000.0),
            gain_db: gain_db.clamp(-24.0, 24.0),
            q: q.clamp(0.1, 10.0),
        }
    }
}

impl Default for EqBand {
    fn default() -> Self {
        Self {
            frequency_hz: 1_000.0,
            gain_db: 0.0,
            q: 0.707,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub bands: Vec<EqBand>,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bands: CENTER_FREQUENCIES
                .iter()
                .map(|frequency| EqBand::new(*frequency, 0.0, 0.707))
                .collect(),
        }
    }
}

#[derive(Clone)]
pub struct EqController {
    settings: Arc<RwLock<EqSettings>>,
    revision: Arc<AtomicU64>,
}

impl Default for EqController {
    fn default() -> Self {
        Self {
            settings: Arc::new(RwLock::new(EqSettings::default())),
            revision: Arc::new(AtomicU64::new(1)),
        }
    }
}

impl EqController {
    pub fn settings(&self) -> EqSettings {
        self.settings
            .read()
            .map(|settings| settings.clone())
            .unwrap_or_default()
    }

    pub fn update(&self, settings: EqSettings) {
        if let Ok(mut current) = self.settings.write() {
            *current = settings;
            self.revision.fetch_add(1, Ordering::Release);
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut settings) = self.settings.write() {
            if settings.enabled != enabled {
                settings.enabled = enabled;
                self.revision.fetch_add(1, Ordering::Release);
            }
        }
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

fn peaking_coefficients(sample_rate: f32, band: EqBand) -> Coefficients {
    if band.gain_db.abs() < 0.0001 {
        return Coefficients {
            b0: 1.0,
            ..Coefficients::default()
        };
    }
    let frequency = band.frequency_hz.min(sample_rate * 0.49).max(1.0);
    let omega = std::f32::consts::TAU * frequency / sample_rate.max(1.0);
    let alpha = omega.sin() / (2.0 * band.q);
    let amplitude = 10.0_f32.powf(band.gain_db / 40.0);
    let a0 = 1.0 + alpha / amplitude;
    Coefficients {
        b0: (1.0 + alpha * amplitude) / a0,
        b1: (-2.0 * omega.cos()) / a0,
        b2: (1.0 - alpha * amplitude) / a0,
        a1: (-2.0 * omega.cos()) / a0,
        a2: (1.0 - alpha / amplitude) / a0,
    }
}

/// Source adapter applying cascaded peaking filters to interleaved PCM.
pub struct EqSource<S> {
    source: S,
    controller: EqController,
    coefficients: Vec<Coefficients>,
    states: Vec<Vec<FilterState>>,
    channels: usize,
    frame_position: usize,
    applied_revision: u64,
    enabled: bool,
}

impl<S> EqSource<S>
where
    S: Source<Item = f32>,
{
    fn new(source: S, controller: EqController) -> Self {
        let channels = source.channels().max(1) as usize;
        let settings = controller.settings();
        let coefficients = settings
            .bands
            .iter()
            .map(|band| peaking_coefficients(source.sample_rate() as f32, *band))
            .collect::<Vec<_>>();
        let states = (0..channels)
            .map(|_| vec![FilterState::default(); coefficients.len()])
            .collect();
        Self {
            source,
            controller,
            coefficients,
            states,
            channels,
            frame_position: 0,
            applied_revision: 0,
            enabled: settings.enabled,
        }
    }

    fn refresh_settings(&mut self) {
        let revision = self.controller.revision.load(Ordering::Acquire);
        if revision == self.applied_revision {
            return;
        }
        let settings = self.controller.settings();
        self.coefficients = settings
            .bands
            .iter()
            .map(|band| peaking_coefficients(self.source.sample_rate() as f32, *band))
            .collect();
        for channel in &mut self.states {
            channel.resize(self.coefficients.len(), FilterState::default());
            channel.fill(FilterState::default());
        }
        self.enabled = settings.enabled;
        self.applied_revision = revision;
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
        self.frame_position += 1;
        if self.frame_position >= self.channels {
            self.frame_position = 0;
        }
        if !self.enabled {
            return Some(input);
        }
        let Some(states) = self.states.get_mut(channel) else {
            return Some(input);
        };
        let mut sample = input;
        for (state, coefficients) in states.iter_mut().zip(self.coefficients.iter().copied()) {
            sample = state.process(sample, coefficients);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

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
    fn disabled_equalizer_is_a_transparent_pass_through() {
        let controller = EqController::default();
        controller.set_enabled(false);
        let input = vec![0.1, -0.2, 0.3, -0.4];
        assert_eq!(render(&controller, input.clone(), 2, 48_000), input);
    }

    #[test]
    fn band_settings_are_clamped_to_safe_ranges() {
        let band = EqBand::new(50_000.0, 80.0, 0.01);
        assert_eq!(band.frequency_hz, 20_000.0);
        assert_eq!(band.gain_db, 24.0);
        assert_eq!(band.q, 0.1);
    }

    #[test]
    fn positive_gain_changes_energy_near_band_center() {
        let controller = EqController::default();
        let mut settings = controller.settings();
        settings.bands[2].gain_db = 9.0;
        controller.update(settings);
        let input = (0..48_000)
            .map(|index| (std::f32::consts::TAU * 1_000.0 * index as f32 / 48_000.0).sin() * 0.1)
            .collect::<Vec<_>>();
        let output = render(&controller, input.clone(), 1, 48_000);
        let input_energy = input.iter().skip(2_000).map(|v| v * v).sum::<f32>();
        let output_energy = output.iter().skip(2_000).map(|v| v * v).sum::<f32>();
        assert!(output_energy > input_energy * 2.0);
    }

    #[test]
    fn settings_updates_are_applied_without_restarting_source() {
        let controller = EqController::default();
        let source = SamplesBuffer::new(1, 48_000, vec![0.0; 128]);
        let mut output = controller.process(source);
        assert_eq!(output.next(), Some(0.0));
        let mut settings = controller.settings();
        settings.enabled = false;
        controller.update(settings);
        assert_eq!(output.next(), Some(0.0));
        assert_eq!(output.collect::<Vec<_>>().len(), 126);
    }
}
