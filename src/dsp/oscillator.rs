use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;

const LUT_SIZE: usize = 128;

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
    fn sin_cos_lut() -> &'static [(f32, f32); LUT_SIZE] {
        static LUT: OnceLock<[(f32, f32); LUT_SIZE]> = OnceLock::new();

        LUT.get_or_init(|| {
            let mut lut = [(0.0, 0.0); LUT_SIZE];
            for (index, value) in lut.iter_mut().enumerate() {
                let phase = index as f32 / LUT_SIZE as f32;
                *value = (FRAC_PI_2 * phase).sin_cos();
            }
            lut
        })
    }

    fn sin_cos_fast(phase: f32) -> (f32, f32) {
        let phase = phase.rem_euclid(std::f32::consts::TAU);
        let t = phase * 4.0 * LUT_SIZE as f32 / std::f32::consts::TAU;
        let sample = t as usize;
        let index = sample % LUT_SIZE;
        let frac = t - sample as f32;
        let (sin0, cos0) = Self::sin_cos_lut()[index];
        let (sin1, cos1) = if index + 1 == LUT_SIZE {
            (1.0, 0.0)
        } else {
            Self::sin_cos_lut()[index + 1]
        };

        let quad = (t as usize / LUT_SIZE) % 4;
        let (sin0, cos0) = match quad {
            1 => (cos0, -sin0),
            2 => (-sin0, -cos0),
            3 => (-cos0, sin0),
            _ => (sin0, cos0),
        };
        let (sin1, cos1) = match quad {
            1 => (cos1, -sin1),
            2 => (-sin1, -cos1),
            3 => (-cos1, sin1),
            _ => (sin1, cos1),
        };
        (sin0 + frac * (sin1 - sin0), cos0 + frac * (cos1 - cos0))
    }
   
    pub fn reset(&mut self, sample_rate_hz: f32) {
        self.phase = 0.0;
        self.sample_rate_hz = sample_rate_hz.max(1.0);
        self.frequency_hz = self.frequency_hz.min(self.sample_rate_hz * 0.245);
    }

    pub fn set_frequency(&mut self, frequency_hz: f32) {
        self.frequency_hz = frequency_hz.clamp(0.0, self.sample_rate_hz * 0.245);
    }

    pub fn next_sample(&mut self, octave_up: f32) -> f32 {
        let (lower, cosf) = Self::sin_cos_fast(TAU * self.phase);
        let upper = 2.0 * cosf * lower;

        self.phase = (self.phase + self.frequency_hz / self.sample_rate_hz).fract();
        lower + (octave_up * (upper - lower))
    }

    pub fn frequency_hz(&self) -> f32 {
        self.frequency_hz
    }

    #[cfg(test)]
    pub(crate) fn phase(&self) -> f32 {
        self.phase
    }
}

#[cfg(test)]
mod tests {
    use super::SineOscillator;
    use std::f32::consts::TAU;

    #[test]
    fn sin_cos_fast_matches_standard() {
        let steps = 1_000;
        for i in 0..steps {
            let phase = (i as f32 / steps as f32) * TAU;
            let (sin_fast, cos_fast) = SineOscillator::sin_cos_fast(phase);
            let (sin_std, cos_std) = (phase.sin(), phase.cos());
            assert!((sin_fast - sin_std).abs() < 1e-5);
            assert!((cos_fast - cos_std).abs() < 1e-5);
        }
    }

    #[test]
    fn generates_the_requested_frequency() {
        let sample_rate = 48_000.0;
        let mut oscillator = SineOscillator::default();
        oscillator.reset(sample_rate);
        oscillator.set_frequency(440.0);

        let mut previous = oscillator.next_sample(0.0);
        let mut positive_zero_crossings = 0;
        for _ in 1..sample_rate as usize {
            let current = oscillator.next_sample(0.0);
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
        let _ = oscillator.next_sample(0.0);

        oscillator.reset(48_000.0);

        assert_eq!(oscillator.next_sample(0.0), 0.0);
        let expected = (TAU * 440.0 / 48_000.0).sin();
        assert!((oscillator.next_sample(0.0) - expected).abs() < 1e-6);
    }

    #[test]
    fn frequency_is_limited_below_nyquist() {
        let mut lower_oscillator = SineOscillator::default();
        let mut upper_oscillator = SineOscillator::default();
        for oscillator in [&mut lower_oscillator, &mut upper_oscillator] {
            oscillator.reset(8_000.0);
            oscillator.set_frequency(20_000.0);
        }

        assert_eq!(lower_oscillator.frequency_hz, 8_000.0 * 0.245);
        assert_eq!(upper_oscillator.frequency_hz, 8_000.0 * 0.245);
        for _ in 0..1_000 {
            assert!(lower_oscillator.next_sample(0.0).is_finite());
            assert!(upper_oscillator.next_sample(1.0).is_finite());
        }

        for oscillator in [&mut lower_oscillator, &mut upper_oscillator] {
            oscillator.reset(8_000.0);
            oscillator.set_frequency(f32::MAX);
            assert_eq!(oscillator.frequency_hz, 8_000.0 * 0.245);
        }
        let mut previous_lower = 0.0;
        let mut previous_upper = 0.0;
        let mut lower_crossings = 0;
        let mut upper_crossings = 0;
        for _ in 0..8_000 {
            let lower = lower_oscillator.next_sample(0.0);
            let upper = upper_oscillator.next_sample(1.0);
            if previous_lower <= 0.0 && lower > 0.0 {
                lower_crossings += 1;
            }
            if previous_upper <= 0.0 && upper > 0.0 {
                upper_crossings += 1;
            }
            previous_lower = lower;
            previous_upper = upper;
        }
        assert_eq!(lower_crossings, 1_960);
        assert_eq!(upper_crossings, 3_920);

        lower_oscillator.set_frequency(-f32::MAX);
        assert_eq!(lower_oscillator.frequency_hz, 0.0);
    }

    #[test]
    fn both_outputs_use_the_same_phase_for_many_cycles() {
        let sample_rate = 48_000.0;
        let frequency = 440.0;
        let mut lower_oscillator = SineOscillator::default();
        let mut upper_oscillator = SineOscillator::default();
        for oscillator in [&mut lower_oscillator, &mut upper_oscillator] {
            oscillator.reset(sample_rate);
            oscillator.set_frequency(frequency);
        }

        let mut previous_lower = 0.0;
        let mut previous_upper = 0.0;
        let mut lower_crossings = 0;
        let mut upper_crossings = 0;
        for _ in 0..48_000 {
            let phase = lower_oscillator.phase;
            assert_eq!(upper_oscillator.phase, phase);
            let lower = lower_oscillator.next_sample(0.0);
            let upper = upper_oscillator.next_sample(1.0);
            assert!((0.0..1.0).contains(&phase));
            assert!((lower - (TAU * phase).sin()).abs() < 1e-6);
            assert!((upper - (TAU * phase * 2.0).sin()).abs() < 1e-6);
            if previous_lower <= 0.0 && lower > 0.0 {
                lower_crossings += 1;
            }
            if previous_upper <= 0.0 && upper > 0.0 {
                upper_crossings += 1;
            }
            previous_lower = lower;
            previous_upper = upper;
        }
        assert_eq!(lower_crossings, 440);
        assert_eq!(upper_crossings, 880);
    }

    #[test]
    fn changing_frequency_preserves_shared_phase() {
        let sample_rate = 48_000.0;
        let mut oscillator = SineOscillator::default();
        oscillator.reset(sample_rate);
        oscillator.set_frequency(440.0);
        oscillator.next_sample(0.0);
        let phase_before_change = oscillator.phase;

        oscillator.set_frequency(660.0);

        assert_eq!(oscillator.phase, phase_before_change);
        let upper = oscillator.next_sample(1.0);
        assert!((upper - (TAU * phase_before_change * 2.0).sin()).abs() < 1e-3);
    }

    #[test]
    fn octave_up_blends_the_single_returned_sample() {
        let mut lower_oscillator = SineOscillator::default();
        let mut upper_oscillator = SineOscillator::default();
        let mut blended_oscillator = SineOscillator::default();
        for oscillator in [
            &mut lower_oscillator,
            &mut upper_oscillator,
            &mut blended_oscillator,
        ] {
            oscillator.reset(48_000.0);
            oscillator.set_frequency(440.0);
        }

        for _ in 0..48 {
            let lower = lower_oscillator.next_sample(0.0);
            let upper = upper_oscillator.next_sample(1.0);
            let blended = blended_oscillator.next_sample(0.25);
            assert!((blended - (0.75 * lower + 0.25 * upper)).abs() < 1e-6);
            assert_eq!(lower_oscillator.phase, upper_oscillator.phase);
            assert_eq!(lower_oscillator.phase, blended_oscillator.phase);
        }
    }

    #[test]
    fn sample_rate_reset_restarts_phase_and_reapplies_the_frequency_limit() {
        let mut oscillator = SineOscillator::default();
        oscillator.reset(48_000.0);
        oscillator.set_frequency(10_000.0);
        oscillator.next_sample(0.5);

        oscillator.reset(8_000.0);

        assert_eq!(oscillator.phase, 0.0);
        assert_eq!(oscillator.frequency_hz, 8_000.0 * 0.245);
        assert_eq!(oscillator.next_sample(0.5), 0.0);
    }
}
