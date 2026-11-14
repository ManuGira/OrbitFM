use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub struct SineOscillator {
    phase: f32,
    frequency_hz: f32,
    sample_rate_hz: f32,
}

impl Default for SineOscillator {
    fn default() -> Self {
        Self {
            phase: 0.0,
            frequency_hz: 0.0,
            sample_rate_hz: 44_100.0,
        }
    }
}

impl SineOscillator {
    pub fn reset(&mut self, sample_rate_hz: f32) {
        self.phase = 0.0;
        self.sample_rate_hz = sample_rate_hz.max(1.0);
    }

    pub fn set_frequency(&mut self, frequency_hz: f32) {
        self.frequency_hz = frequency_hz.clamp(0.0, self.sample_rate_hz * 0.49);
    }

    pub fn next_sample(&mut self) -> f32 {
        // TAU is 2π radians; phase is stored as a fraction of one full cycle.
        let sample = (TAU * self.phase).sin();
        self.phase = (self.phase + self.frequency_hz / self.sample_rate_hz).fract();
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::{SineOscillator, TAU};

    #[test]
    fn generates_the_requested_frequency() {
        let sample_rate = 48_000.0;
        let mut oscillator = SineOscillator::default();
        oscillator.reset(sample_rate);
        oscillator.set_frequency(440.0);

        let mut previous = oscillator.next_sample();
        let mut positive_zero_crossings = 0;
        for _ in 1..sample_rate as usize {
            let current = oscillator.next_sample();
            if previous <= 0.0 && current > 0.0 {
                positive_zero_crossings += 1;
            }
            previous = current;
        }

        assert_eq!(positive_zero_crossings, 440);
    }

    #[test]
    fn reset_restarts_phase_without_changing_frequency() {
        let mut oscillator = SineOscillator::default();
        oscillator.reset(48_000.0);
        oscillator.set_frequency(440.0);
        let _ = oscillator.next_sample();

        oscillator.reset(48_000.0);

        assert_eq!(oscillator.next_sample(), 0.0);
        let expected = (TAU * 440.0 / 48_000.0).sin();
        assert!((oscillator.next_sample() - expected).abs() < 1e-6);
    }

    #[test]
    fn frequency_is_limited_below_nyquist() {
        let mut oscillator = SineOscillator::default();
        oscillator.reset(8_000.0);
        oscillator.set_frequency(20_000.0);

        assert_eq!(oscillator.frequency_hz, 8_000.0 * 0.49);
        for _ in 0..1_000 {
            assert!(oscillator.next_sample().is_finite());
        }

        oscillator.set_frequency(-1.0);
        assert_eq!(oscillator.frequency_hz, 0.0);
    }
}
