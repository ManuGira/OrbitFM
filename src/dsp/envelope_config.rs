use super::envelope::{EnvParam, EnvParamError};
use super::operator_pitch::OPERATOR_COUNT;
use super::operator_routing::{MAX_MODULATOR_AMPLITUDE, MIN_MODULATOR_AMPLITUDE};

pub const ENVELOPE_COUNT: usize = 4;

/// Shared ADSR parameters and destination-specific amounts indexed by operator and envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeConfig {
    pub params: [EnvParam; ENVELOPE_COUNT],
    pub carrier_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub modulator_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub tune_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub octave_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
}

impl Default for EnvelopeConfig {
    fn default() -> Self {
        let mut carrier_assignments = [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT];
        carrier_assignments[0][0] = 1.0;
        Self {
            params: [EnvParam::default(); ENVELOPE_COUNT],
            carrier_assignments,
            modulator_assignments: [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT],
            tune_assignments: [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT],
            octave_assignments: [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl EnvelopeConfig {
    pub fn validate(&self) -> Result<(), EnvParamError> {
        self.params.iter().try_for_each(EnvParam::validate)?;
        for (assignments, min, max, param) in [
            (&self.carrier_assignments, -1.0, 1.0, "carrier assignment"),
            (
                &self.modulator_assignments,
                MIN_MODULATOR_AMPLITUDE,
                MAX_MODULATOR_AMPLITUDE,
                "modulator assignment",
            ),
            (&self.tune_assignments, -1.0, 1.0, "tune assignment"),
            (&self.octave_assignments, -1.0, 1.0, "octave assignment"),
        ] {
            for amount in assignments.iter().flatten() {
                if !amount.is_finite() {
                    return Err(EnvParamError::NonFinite { param });
                }
                if !(min..=max).contains(amount) {
                    return Err(EnvParamError::OutOfRange { param });
                }
            }
        }
        Ok(())
    }

    pub fn uses_envelope(&self, envelope: usize) -> bool {
        self.carrier_assignments
            .iter()
            .chain(&self.modulator_assignments)
            .chain(&self.tune_assignments)
            .chain(&self.octave_assignments)
            .any(|assigned| assigned[envelope] != 0.0)
    }

    fn weighted_sum(amounts: &[f32; ENVELOPE_COUNT], outputs: [f32; ENVELOPE_COUNT]) -> f32 {
        amounts
            .iter()
            .zip(outputs)
            .map(|(amount, output)| amount * output)
            .sum()
    }

    pub fn tune_offset(&self, operator: usize, outputs: [f32; ENVELOPE_COUNT]) -> f32 {
        Self::weighted_sum(&self.tune_assignments[operator], outputs)
    }

    pub fn octave_offset(&self, operator: usize, outputs: [f32; ENVELOPE_COUNT]) -> f32 {
        Self::weighted_sum(&self.octave_assignments[operator], outputs)
    }

    pub fn levels(
        &self,
        operator: usize,
        outputs: [f32; ENVELOPE_COUNT],
        modulator_base: f32,
    ) -> (f32, f32) {
        (
            Self::weighted_sum(&self.carrier_assignments[operator], outputs),
            modulator_base + Self::weighted_sum(&self.modulator_assignments[operator], outputs),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::EnvelopeConfig;
    use crate::dsp::envelope::EnvParamError;

    #[test]
    fn defaults_and_independent_signed_unclamped_sums() {
        let mut config = EnvelopeConfig::default();
        assert_eq!(config.levels(0, [0.75, 0.5, 0.0, 0.0], 0.0), (0.75, 0.0));
        assert_eq!(config.levels(1, [1.0; 4], 0.0), (0.0, 0.0));
        config.carrier_assignments[0] = [-1.0, -1.0, 0.0, 0.0];
        config.modulator_assignments[0] = [1.0, 1.0, 0.0, 0.0];
        assert_eq!(config.levels(0, [1.0; 4], 1.0), (-2.0, 3.0));
        config.modulator_assignments[0] = [-1.0, -1.0, 0.0, 0.0];
        assert_eq!(config.levels(0, [1.0; 4], -1.0), (-2.0, -3.0));
        assert!(config.uses_envelope(0));
        assert!(config.uses_envelope(1));
        assert!((2..4).all(|index| !config.uses_envelope(index)));

        config.carrier_assignments[1][2] = 0.5;
        config.modulator_assignments[1][3] = 0.25;
        assert_eq!(config.levels(1, [0.0, 0.0, 0.5, 1.0], 0.5), (0.25, 0.75));
        assert!(config.uses_envelope(2) && config.uses_envelope(3));
    }

    #[test]
    fn assignments_and_adsr_are_validated() {
        let mut config = EnvelopeConfig::default();
        config.params[1].sustain = 1.5;
        assert!(config.validate().is_err());
        config = EnvelopeConfig::default();
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            config.carrier_assignments[0][0] = invalid;
            assert!(config.validate().is_err());
        }
        config = EnvelopeConfig::default();
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            config.modulator_assignments[0][0] = invalid;
            assert!(config.validate().is_err());
        }
        config.modulator_assignments[0][0] = f32::NAN;
        assert_eq!(
            config.validate(),
            Err(EnvParamError::NonFinite {
                param: "modulator assignment"
            })
        );
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            let mut config = EnvelopeConfig::default();
            config.tune_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
        }
        for boundary in [-1.0, 1.0] {
            let mut config = EnvelopeConfig::default();
            config.tune_assignments[1][1] = boundary;
            assert!(config.validate().is_ok());
        }
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            let mut config = EnvelopeConfig::default();
            config.octave_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
        }
    }

    #[test]
    fn tune_sums_are_signed_and_octave_sums_are_clamped() {
        let mut config = EnvelopeConfig::default();
        config.tune_assignments[2] = [1.0, -0.5, 0.0, 0.0];
        config.octave_assignments[2] = [1.0, -1.0, 0.0, 0.0];
        assert_eq!(config.tune_offset(2, [0.5, 0.25, 0.0, 0.0]), 0.375);
        assert_eq!(config.octave_offset(2, [0.5, 0.25, 0.0, 0.0]), 0.25);
        assert_eq!(config.octave_offset(2, [1.0, 0.0, 0.0, 0.0]), 1.0);
        assert_eq!(config.octave_offset(2, [0.0, 1.0, 0.0, 0.0]), -1.0);
        assert!(config.uses_envelope(1));
        config.octave_assignments[2][3] = 0.5;
        assert_eq!(config.octave_offset(2, [0.0; 4]), 0.0);
        assert!(config.uses_envelope(3));
    }
}
