use crate::dsp::operator_kind::OperatorKind;
use crate::dsp::oscillator::SineOscillator;

mod sealed {
    pub trait Sealed {}
}

/// Common raw-signal and reset contract for bounded operator generators.
///
/// The closed set is dispatched by [`Generator`] with static matches, keeping
/// per-voice state inline and avoiding per-sample heap allocation.
pub(crate) trait OperatorGenerator:
    sealed::Sealed + Copy + std::fmt::Debug + Default
{
    fn reset(&mut self, sample_rate_hz: f32);
    // Voice uses the octave-aware inherent method for Sine; keep this default
    // contract for generic generator consumers and validate it in unit tests.
    #[allow(dead_code)]
    fn next_sample(&mut self) -> f32;
}

/// Pitch is an opt-in capability; generators without pitch need not implement it.
pub(crate) trait PitchedOperatorGenerator: OperatorGenerator {
    fn set_frequency(&mut self, frequency_hz: f32);
    fn frequency_hz(&self) -> f32;
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SineGenerator {
    oscillator: SineOscillator,
}

impl SineGenerator {
    #[inline]
    pub(crate) fn next_blended_sample(&mut self, octave_up: f32) -> f32 {
        self.oscillator.next_sample(octave_up)
    }

    #[inline]
    pub(crate) fn remap_phase_for_turns(&mut self, turn_delta: i32) {
        self.oscillator.remap_phase_for_turns(turn_delta);
    }

    #[cfg(test)]
    pub(crate) fn phase(&self) -> f32 {
        self.oscillator.phase()
    }
}

impl sealed::Sealed for SineGenerator {}

impl OperatorGenerator for SineGenerator {
    fn reset(&mut self, sample_rate_hz: f32) {
        self.oscillator.reset(sample_rate_hz);
    }

    /// The trait default emits the lower output; Voice passes its blend directly.
    fn next_sample(&mut self) -> f32 {
        self.oscillator.next_sample(0.0)
    }
}

impl PitchedOperatorGenerator for SineGenerator {
    fn set_frequency(&mut self, frequency_hz: f32) {
        self.oscillator.set_frequency(frequency_hz);
    }

    fn frequency_hz(&self) -> f32 {
        self.oscillator.frequency_hz()
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct PulseGenerator {
    phase: f32,
    frequency_hz: f32,
    sample_rate_hz: f32,
    duty: f32,
}

#[cfg(test)]
impl Default for PulseGenerator {
    fn default() -> Self {
        Self {
            phase: 0.0,
            frequency_hz: 0.0,
            sample_rate_hz: 44_100.0,
            duty: 0.5,
        }
    }
}

#[cfg(test)]
impl PulseGenerator {
    pub(crate) fn set_duty(&mut self, duty: f32) {
        self.duty = duty;
    }
}

#[cfg(test)]
impl sealed::Sealed for PulseGenerator {}

#[cfg(test)]
impl OperatorGenerator for PulseGenerator {
    fn reset(&mut self, sample_rate_hz: f32) {
        self.phase = 0.0;
        self.sample_rate_hz = sample_rate_hz.max(1.0);
        self.frequency_hz = self.frequency_hz.min(self.sample_rate_hz * 0.245);
        self.duty = 0.5;
    }

    fn next_sample(&mut self) -> f32 {
        let raw = if self.phase < self.duty { 1.0 } else { -1.0 };
        self.phase = (self.phase + self.frequency_hz / self.sample_rate_hz).fract();
        raw
    }
}

#[cfg(test)]
impl PitchedOperatorGenerator for PulseGenerator {
    fn set_frequency(&mut self, frequency_hz: f32) {
        self.frequency_hz = frequency_hz.clamp(0.0, self.sample_rate_hz * 0.245);
    }

    fn frequency_hz(&self) -> f32 {
        self.frequency_hz
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Generator {
    Sine(SineGenerator),
    #[cfg(test)]
    Pulse(PulseGenerator),
}

impl Default for Generator {
    fn default() -> Self {
        Self::Sine(SineGenerator::default())
    }
}

impl sealed::Sealed for Generator {}

impl OperatorGenerator for Generator {
    fn reset(&mut self, sample_rate_hz: f32) {
        match self {
            Self::Sine(sine) => sine.reset(sample_rate_hz),
            #[cfg(test)]
            Self::Pulse(pulse) => pulse.reset(sample_rate_hz),
        }
    }

    fn next_sample(&mut self) -> f32 {
        match self {
            Self::Sine(sine) => sine.next_sample(),
            #[cfg(test)]
            Self::Pulse(pulse) => pulse.next_sample(),
        }
    }
}

impl Generator {
    #[inline]
    pub(crate) fn next_blended_sample(&mut self, octave_up: f32) -> f32 {
        match self {
            Self::Sine(sine) => sine.next_blended_sample(octave_up),
            #[cfg(test)]
            Self::Pulse(pulse) => pulse.next_sample(),
        }
    }

    #[inline]
    pub(crate) fn remap_phase_for_turns(&mut self, turn_delta: i32) {
        match self {
            Self::Sine(sine) => sine.remap_phase_for_turns(turn_delta),
            #[cfg(test)]
            Self::Pulse(_) => {}
        }
    }

    #[inline]
    pub(crate) fn kind(&self) -> OperatorKind {
        match self {
            Self::Sine(_) => OperatorKind::Sine,
            #[cfg(test)]
            Self::Pulse(_) => OperatorKind::Pulse,
        }
    }

    #[cfg(test)]
    pub(crate) fn phase(&self) -> f32 {
        match self {
            Self::Sine(sine) => sine.phase(),
            Self::Pulse(pulse) => pulse.phase,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Generator, OperatorGenerator, PitchedOperatorGenerator, PulseGenerator, SineGenerator,
    };
    use crate::dsp::oscillator::SineOscillator;

    #[test]
    fn sine_generator_matches_oscillator_sample_for_sample() {
        let mut generator = SineGenerator::default();
        let mut oscillator = SineOscillator::default();
        generator.reset(48_000.0);
        oscillator.reset(48_000.0);
        for sample in 0..10_000 {
            if sample == 0 || sample == 1_371 || sample == 6_121 {
                let frequency = match sample {
                    0 => 440.0,
                    1_371 => 997.25,
                    _ => 120.0,
                };
                generator.set_frequency(frequency);
                oscillator.set_frequency(frequency);
            }
            let octave_up = match sample {
                0..=2_499 => 0.0,
                2_500..=6_999 => 0.375,
                _ => 1.0,
            };
            assert_eq!(
                generator.next_blended_sample(octave_up),
                oscillator.next_sample(octave_up),
                "sample {sample}"
            );
            let trait_sample = OperatorGenerator::next_sample(&mut generator);
            assert_eq!(
                trait_sample,
                oscillator.next_sample(0.0),
                "trait sample {sample}"
            );
            assert!(trait_sample.is_finite());
        }
    }

    #[test]
    fn generator_dispatch_matches_sine_generator_for_samples_and_phase_remaps() {
        let mut dispatched = Generator::Sine(SineGenerator::default());
        let mut direct = SineGenerator::default();
        dispatched.reset(48_000.0);
        direct.reset(48_000.0);
        for sample in 0..512 {
            if sample == 0 || sample == 127 || sample == 300 {
                let frequency = [440.0, 733.0, 211.0]
                    [usize::from(sample == 127) + 2 * usize::from(sample == 300)];
                match &mut dispatched {
                    Generator::Sine(generator) => generator.set_frequency(frequency),
                    #[cfg(test)]
                    Generator::Pulse(_) => unreachable!(),
                }
                direct.set_frequency(frequency);
            }
            if sample == 201 {
                dispatched.remap_phase_for_turns(1);
                direct.remap_phase_for_turns(1);
            }
            if sample == 390 {
                dispatched.remap_phase_for_turns(-1);
                direct.remap_phase_for_turns(-1);
            }
            let blend = (sample % 101) as f32 / 100.0;
            assert_eq!(
                dispatched.next_blended_sample(blend),
                direct.next_blended_sample(blend)
            );
        }
    }

    fn check_pitched_contract<G: PitchedOperatorGenerator>() {
        let mut generator = G::default();
        generator.reset(48_000.0);
        generator.set_frequency(1_000_000.0);
        assert_eq!(generator.frequency_hz(), 48_000.0 * 0.245);
        generator.set_frequency(0.0);
        assert_eq!(generator.frequency_hz(), 0.0);

        generator.set_frequency(440.0);
        let first = generator.next_sample();
        assert!(first.is_finite() && (-1.0..=1.0).contains(&first));
        for _ in 1..2_048 {
            let sample = generator.next_sample();
            assert!(sample.is_finite() && (-1.0..=1.0).contains(&sample));
        }

        generator.reset(48_000.0);
        generator.set_frequency(440.0);
        let reset_sample = generator.next_sample();
        assert_eq!(reset_sample, first);
    }

    #[test]
    fn pitched_contract_holds_for_pitched_kinds() {
        check_pitched_contract::<SineGenerator>();
        check_pitched_contract::<PulseGenerator>();
    }

    #[test]
    fn pulse_duty_controls_high_fraction() {
        let mut pulse = PulseGenerator::default();
        pulse.reset(48_000.0);
        pulse.set_frequency(440.0);
        pulse.set_duty(0.0);
        assert!((0..512).all(|_| pulse.next_sample() == -1.0));

        pulse.reset(48_000.0);
        pulse.set_frequency(440.0);
        pulse.set_duty(1.0);
        assert!((0..512).all(|_| pulse.next_sample() == 1.0));

        pulse.reset(48_000.0);
        pulse.set_frequency(440.0);
        pulse.set_duty(0.5);
        let high = (0..2_048).filter(|_| pulse.next_sample() > 0.0).count();
        let fraction = high as f32 / 2_048.0;
        assert!((fraction - 0.5).abs() <= 0.05, "high fraction {fraction}");
    }
}
