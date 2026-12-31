use std::f32::consts::TAU;
use std::sync::OnceLock;

const LUT_SIZE: usize = 2048;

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
    fn lower_upper_lut() -> &'static [(f32, f32); LUT_SIZE] {
        static LUT: OnceLock<[(f32, f32); LUT_SIZE]> = OnceLock::new();

        LUT.get_or_init(|| {
            let mut lut = [(0.0, 0.0); LUT_SIZE];
            for (index, value) in lut.iter_mut().enumerate() {
                let phase = index as f32 / LUT_SIZE as f32;
                let (lower, cs) = (TAU * phase).sin_cos();
                let upper = 2.0 * cs * lower;
                *value = (lower, upper);
            }
            lut
        })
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
        let t = self.phase * LUT_SIZE as f32;
        let index = t as usize;
        let frac = t - index as f32;
        let (lower0, upper0) = Self::lower_upper_lut()[index];
        let (lower1, upper1) = Self::lower_upper_lut()[(index + 1) % LUT_SIZE];

        self.phase = (self.phase + self.frequency_hz / self.sample_rate_hz).fract();
        let lower = lower0 + frac * (lower1 - lower0);
        let upper = upper0 + frac * (upper1 - upper0);
        lower + (octave_up * (upper - lower))
    }

    /// Rescales the shared phase accumulator when an X/Y point crosses a
    /// spiral turn seam and the sounding octave hands off between the lower and
    /// upper outputs. Scaling by `2^turn_delta` and wrapping into `[0, 1)`
    /// keeps the sounding sine phase continuous: outward (`+1`) maps the old
    /// upper waveform onto the new lower waveform, while inward (`-1`) maps
    /// the old lower waveform onto the new upper waveform. This is a phase
    /// rescale, never a reset, and routing history is untouched.
    pub fn remap_phase_for_turns(&mut self, turn_delta: i32) {
        if turn_delta == 0 {
            return;
        }
        let scaled = f64::from(self.phase) * 2.0_f64.powi(turn_delta);
        let remapped = scaled.fract();
        self.phase = if remapped.is_finite() {
            remapped as f32
        } else {
            0.0
        };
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
    use super::{SineOscillator, TAU};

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
            assert!((lower - (TAU * phase).sin()).abs() < 1e-5);
            assert!((upper - (TAU * phase * 2.0).sin()).abs() < 1e-5);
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

    #[test]
    fn outward_turn_remap_hands_upper_waveform_to_lower_continuously() {
        let mut continuous = SineOscillator::default();
        let mut crossed = SineOscillator::default();
        for oscillator in [&mut continuous, &mut crossed] {
            oscillator.reset(48_000.0);
            oscillator.set_frequency(440.0);
        }
        for _ in 0..137 {
            assert_eq!(
                continuous.next_sample(0.0),
                crossed.next_sample(0.0),
                "advance phase identically"
            );
        }

        let phase_before = crossed.phase;
        crossed.remap_phase_for_turns(1);
        assert_ne!(crossed.phase, 0.0);
        assert_ne!(crossed.phase, phase_before);
        assert!((crossed.phase - (phase_before * 2.0).fract()).abs() < 1e-6);

        crossed.set_frequency(880.0);
        for sample in 0..500 {
            let expected = continuous.next_sample(1.0);
            let actual = crossed.next_sample(0.0);
            assert!(
                (actual - expected).abs() < 1e-4,
                "sample {sample}: {actual} != {expected}"
            );
        }
    }

    #[test]
    fn inward_turn_remap_hands_lower_waveform_to_upper_continuously() {
        let mut continuous = SineOscillator::default();
        let mut crossed = SineOscillator::default();
        for oscillator in [&mut continuous, &mut crossed] {
            oscillator.reset(48_000.0);
            oscillator.set_frequency(880.0);
        }
        for _ in 0..137 {
            assert_eq!(
                continuous.next_sample(0.0),
                crossed.next_sample(0.0),
                "advance phase identically"
            );
        }

        let phase_before = crossed.phase;
        crossed.remap_phase_for_turns(-1);
        assert!((crossed.phase - phase_before * 0.5).abs() < 1e-6);

        crossed.set_frequency(440.0);
        for sample in 0..500 {
            let expected = continuous.next_sample(0.0);
            let actual = crossed.next_sample(1.0);
            assert!(
                (actual - expected).abs() < 1e-4,
                "sample {sample}: {actual} != {expected}"
            );
        }
    }

    #[test]
    fn zero_turn_remap_is_exact_noop_and_turns_stay_in_unit_range() {
        let mut oscillator = SineOscillator::default();
        oscillator.reset(48_000.0);
        oscillator.set_frequency(440.0);
        oscillator.next_sample(0.0);
        let phase = oscillator.phase;
        oscillator.remap_phase_for_turns(0);
        assert_eq!(oscillator.phase.to_bits(), phase.to_bits());

        oscillator.phase = 0.999_999_94;
        for turn_delta in [1, 2, 3, -1, -2, -3, 7, -7, 120, -120] {
            oscillator.remap_phase_for_turns(turn_delta);
            assert!(
                (0.0..1.0).contains(&oscillator.phase),
                "turn {turn_delta} produced {}",
                oscillator.phase
            );
        }

        oscillator.phase = 0.0;
        for _ in 0..32 {
            oscillator.remap_phase_for_turns(1);
            assert_eq!(oscillator.phase, 0.0);
            oscillator.remap_phase_for_turns(-1);
            assert_eq!(oscillator.phase, 0.0);
        }

        oscillator.phase = 0.75;
        oscillator.reset(48_000.0);
        assert_eq!(oscillator.phase, 0.0);
    }
}
