/// ADSR envelope source for operator modulation.
///
/// Four shared envelope parameter sets can be assigned to operators.
/// Each voice maintains independent playback state for every envelope source.
/// An envelope outputs in 0..1 and can feed multiple operators without
/// advancing its state per destination.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvParam {
    /// Attack duration in seconds, 0..10.
    pub attack_s: f32,
    /// Decay duration in seconds, 0..10.
    pub decay_s: f32,
    /// Sustain level, 0..1.
    pub sustain: f32,
    /// Release duration in seconds, 0..10.
    pub release_s: f32,
}

impl Default for EnvParam {
    fn default() -> Self {
        Self {
            attack_s: 0.005,
            decay_s: 0.1,
            sustain: 0.7,
            release_s: 0.1,
        }
    }
}

impl EnvParam {
    pub fn validate(&self) -> Result<(), EnvParamError> {
        for (name, value) in [
            ("attack_s", self.attack_s),
            ("decay_s", self.decay_s),
            ("sustain", self.sustain),
            ("release_s", self.release_s),
        ] {
            if !value.is_finite() {
                return Err(EnvParamError::NonFinite { param: name });
            }
        }

        if !(0.0..=10.0).contains(&self.attack_s) {
            return Err(EnvParamError::OutOfRange { param: "attack_s" });
        }
        if !(0.0..=10.0).contains(&self.decay_s) {
            return Err(EnvParamError::OutOfRange { param: "decay_s" });
        }
        if !(0.0..=1.0).contains(&self.sustain) {
            return Err(EnvParamError::OutOfRange { param: "sustain" });
        }
        if !(0.0..=10.0).contains(&self.release_s) {
            return Err(EnvParamError::OutOfRange { param: "release_s" });
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvParamError {
    NonFinite { param: &'static str },
    OutOfRange { param: &'static str },
}

/// Playback state for one envelope in one voice.
/// Advances once per sample; can be read by multiple operators.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnvelopeState {
    level: f32,
    time_s: f32,
    releasing: bool,
    release_start_level: f32,
}

impl EnvelopeState {
    pub fn output(&self) -> f32 {
        self.level
    }

    pub fn is_released(&self) -> bool {
        self.releasing && self.level == 0.0
    }

    /// Start the envelope at note-on (level = 0, entering attack).
    pub fn note_on(&mut self) {
        self.reset();
    }

    /// Begin release from current level.
    pub fn note_off(&mut self) {
        self.releasing = true;
        self.time_s = 0.0;
        self.release_start_level = self.level;
    }

    /// Clear state (voice steal or reset).
    pub fn reset(&mut self) {
        self.level = 0.0;
        self.time_s = 0.0;
        self.releasing = false;
        self.release_start_level = 0.0;
    }

    /// Advance one sample. Time-based stages complete immediately if duration is zero.
    pub fn advance(&mut self, param: &EnvParam, sample_rate_hz: f32) {
        let sample_period_s = 1.0 / sample_rate_hz.max(1.0);
        self.time_s += sample_period_s;

        if !self.releasing {
            if self.time_s <= param.attack_s {
                if param.attack_s > 0.0 {
                    self.level = self.time_s / param.attack_s;
                } else {
                    self.level = 1.0;
                }
            } else if self.time_s <= param.attack_s + param.decay_s {
                let decay_progress = if param.decay_s > 0.0 {
                    (self.time_s - param.attack_s) / param.decay_s
                } else {
                    1.0
                };
                self.level = 1.0 - decay_progress * (1.0 - param.sustain);
            } else {
                self.level = param.sustain;
            }
        } else {
            if self.time_s <= param.release_s {
                let release_progress = if param.release_s > 0.0 {
                    self.time_s / param.release_s
                } else {
                    1.0
                };
                self.level = self.release_start_level * (1.0 - release_progress);
            } else {
                self.level = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvParam, EnvParamError, EnvelopeState};

    fn default_env() -> EnvParam {
        EnvParam::default()
    }

    fn short_fade_env() -> EnvParam {
        EnvParam {
            attack_s: 0.005,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.005,
        }
    }

    #[test]
    fn default_parameters_are_valid() {
        assert!(EnvParam::default().validate().is_ok());
    }

    #[test]
    fn validates_finite_parameters() {
        let mut param = EnvParam::default();
        param.attack_s = f32::NAN;
        assert_eq!(
            param.validate(),
            Err(EnvParamError::NonFinite { param: "attack_s" })
        );
    }

    #[test]
    fn validates_parameter_ranges() {
        for (field_name, invalid_value) in [
            ("attack_s", -0.1),
            ("attack_s", 10.1),
            ("decay_s", -0.1),
            ("decay_s", 10.1),
            ("sustain", -0.1),
            ("sustain", 1.1),
            ("release_s", -0.1),
            ("release_s", 10.1),
        ] {
            let mut param = EnvParam::default();
            match field_name {
                "attack_s" => param.attack_s = invalid_value,
                "decay_s" => param.decay_s = invalid_value,
                "sustain" => param.sustain = invalid_value,
                "release_s" => param.release_s = invalid_value,
                _ => unreachable!(),
            }
            assert_eq!(
                param.validate(),
                Err(EnvParamError::OutOfRange { param: field_name })
            );
        }
    }

    #[test]
    fn starts_at_zero_on_note_on() {
        let mut state = EnvelopeState::default();
        state.note_on();
        assert_eq!(state.output(), 0.0);
        assert!(!state.is_released());
    }

    #[test]
    fn attack_stage_ramps_from_zero_to_one() {
        let env = EnvParam {
            attack_s: 0.01,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.0,
        };
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 100.0;
        for sample in 0..10 {
            state.advance(&env, sample_rate);
            let expected = ((sample + 1) as f32) / 100.0 / 0.01;
            assert!(
                (state.output() - expected.min(1.0)).abs() < 1e-5,
                "sample {}: got {}, expected {}",
                sample,
                state.output(),
                expected.min(1.0)
            );
        }

        state.advance(&env, sample_rate);
        assert!((state.output() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn zero_duration_attack_completes_immediately() {
        let env = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.0,
        };
        let mut state = EnvelopeState::default();
        state.note_on();
        state.advance(&env, 44_100.0);
        assert_eq!(state.output(), 1.0);
    }

    #[test]
    fn decay_stage_ramps_from_one_to_sustain() {
        let env = EnvParam {
            attack_s: 0.0,
            decay_s: 0.01,
            sustain: 0.5,
            release_s: 0.0,
        };
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 100.0;
        for _ in 0..1 {
            state.advance(&env, sample_rate);
        }

        let mut last_level = 1.0;
        for _ in 0..10 {
            state.advance(&env, sample_rate);
            assert!(state.output() <= last_level);
            assert!(state.output() >= 0.5);
            last_level = state.output();
        }

        state.advance(&env, sample_rate);
        assert!((state.output() - 0.5).abs() < 1e-5);
    }

    #[test]
    fn sustain_level_holds_after_decay() {
        let env = default_env();
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 44_100.0;
        for _ in 0..500_000 {
            state.advance(&env, sample_rate);
        }

        let sustained = state.output();
        assert!((sustained - env.sustain).abs() < 1e-5);

        state.advance(&env, sample_rate);
        assert!((state.output() - sustained).abs() < 1e-6);
    }

    #[test]
    fn note_off_begins_release_from_current_level() {
        let env = default_env();
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 44_100.0;
        for _ in 0..500_000 {
            state.advance(&env, sample_rate);
        }

        let sustain_level = state.output();
        state.note_off();

        state.advance(&env, sample_rate);
        assert!(state.output() < sustain_level);
        assert!(state.output() > 0.0);
    }

    #[test]
    fn release_during_attack_starts_from_the_current_level() {
        let env = EnvParam {
            attack_s: 1.0,
            decay_s: 0.0,
            sustain: 0.5,
            release_s: 1.0,
        };
        let mut state = EnvelopeState::default();
        state.note_on();
        for _ in 0..50 {
            state.advance(&env, 100.0);
        }
        let level_at_note_off = state.output();
        assert!((level_at_note_off - 0.5).abs() < 1e-4);
        state.note_off();
        assert_eq!(state.output(), level_at_note_off);

        state.advance(&env, 100.0);
        assert!(state.output() < level_at_note_off);
        assert!((state.output() - level_at_note_off * 0.99).abs() < 1e-4);
        for _ in 0..99 {
            state.advance(&env, 100.0);
        }
        assert!(state.output() < 1e-5);
    }

    #[test]
    fn release_stage_completes_when_duration_expires() {
        let env = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 0.8,
            release_s: 0.01,
        };
        let mut state = EnvelopeState::default();
        state.note_on();
        state.advance(&env, 44_100.0);
        state.note_off();

        let sample_rate = 100.0;
        for sample in 0..10 {
            state.advance(&env, sample_rate);
            let release_progress = ((sample + 1) as f32) / 100.0 / 0.01;
            let expected = 0.8 * (1.0 - release_progress);
            assert!(
                (state.output() - expected.max(0.0)).abs() < 1e-4,
                "sample {}: got {}, expected {}",
                sample,
                state.output(),
                expected.max(0.0)
            );
        }

        state.advance(&env, sample_rate);
        assert!(state.output().abs() < 1e-5);
    }

    #[test]
    fn zero_duration_release_completes_immediately() {
        let env = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.0,
        };
        let mut state = EnvelopeState::default();
        state.note_on();
        state.advance(&env, 44_100.0);
        state.note_off();
        state.advance(&env, 44_100.0);
        assert_eq!(state.output(), 0.0);
    }

    #[test]
    fn is_released_only_when_releasing_and_level_is_zero() {
        let env = short_fade_env();
        let mut state = EnvelopeState::default();
        state.note_on();

        assert!(!state.is_released());

        let sample_rate = 44_100.0;
        for _ in 0..500 {
            state.advance(&env, sample_rate);
        }

        state.note_off();
        assert!(!state.is_released());

        for _ in 0..500 {
            state.advance(&env, sample_rate);
        }

        assert!(state.is_released());
    }

    #[test]
    fn reset_clears_state() {
        let env = default_env();
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 44_100.0;
        for _ in 0..50_000 {
            state.advance(&env, sample_rate);
        }

        let level_before_reset = state.output();
        assert!(level_before_reset > 0.0);

        state.reset();
        assert_eq!(state.output(), 0.0);
        assert!(!state.is_released());
    }

    #[test]
    fn sample_rate_changes_preserve_time_based_behavior() {
        let env = EnvParam {
            attack_s: 0.01,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.0,
        };

        let mut state_44k = EnvelopeState::default();
        state_44k.note_on();
        for _ in 0..441 {
            state_44k.advance(&env, 44_100.0);
        }

        let mut state_48k = EnvelopeState::default();
        state_48k.note_on();
        for _ in 0..480 {
            state_48k.advance(&env, 48_000.0);
        }

        assert!((state_44k.output() - state_48k.output()).abs() < 0.01);
    }

    #[test]
    fn output_remains_in_bounds() {
        let env = default_env();
        let mut state = EnvelopeState::default();
        state.note_on();

        let sample_rate = 44_100.0;
        for _ in 0..1_000_000 {
            state.advance(&env, sample_rate);
            assert!(state.output().is_finite());
            assert!(state.output() >= 0.0);
            assert!(state.output() <= 1.0);
        }

        state.note_off();
        for _ in 0..100_000 {
            state.advance(&env, sample_rate);
            assert!(state.output().is_finite());
            assert!(state.output() >= 0.0);
            assert!(state.output() <= 1.0);
        }
    }
}
