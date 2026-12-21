use super::envelope::{EnvParam, EnvParamError};
use super::operator_pitch::OPERATOR_COUNT;
use super::operator_routing::{
    MAX_MODULATOR_AMPLITUDE, MAX_OCTAVE_AMOUNT, MAX_TUNE_AMOUNT, MAX_XY_AMOUNT,
};
use crate::operator_coordinates::CoordinateMode;

pub const ENVELOPE_COUNT: usize = 4;

/// Shared ADSR parameters and destination-specific amounts indexed by operator and envelope.
///
/// Tune and X/Y amounts are in semitones, octave amounts are in blend units. Tune/Octave
/// and X/Y modes each keep their own amounts; the destination operator's mode selects which
/// pair modulates it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeConfig {
    pub params: [EnvParam; ENVELOPE_COUNT],
    pub carrier_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub modulator_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub tune_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub octave_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub x_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
    pub y_assignments: [[f32; ENVELOPE_COUNT]; OPERATOR_COUNT],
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
            x_assignments: [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT],
            y_assignments: [[0.0; ENVELOPE_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl EnvelopeConfig {
    pub fn validate(&self) -> Result<(), EnvParamError> {
        self.params.iter().try_for_each(EnvParam::validate)?;
        for (assignments, limit, param) in [
            (&self.carrier_assignments, 1.0, "carrier assignment"),
            (
                &self.modulator_assignments,
                MAX_MODULATOR_AMPLITUDE,
                "modulator assignment",
            ),
            (&self.tune_assignments, MAX_TUNE_AMOUNT, "tune assignment"),
            (
                &self.octave_assignments,
                MAX_OCTAVE_AMOUNT,
                "octave assignment",
            ),
            (&self.x_assignments, MAX_XY_AMOUNT, "x assignment"),
            (&self.y_assignments, MAX_XY_AMOUNT, "y assignment"),
        ] {
            for amount in assignments.iter().flatten() {
                if !amount.is_finite() {
                    return Err(EnvParamError::NonFinite { param });
                }
                if !(-limit..=limit).contains(amount) {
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
            .chain(&self.x_assignments)
            .chain(&self.y_assignments)
            .any(|assigned| assigned[envelope] != 0.0)
    }

    fn weighted_sum(amounts: &[f32; ENVELOPE_COUNT], outputs: [f32; ENVELOPE_COUNT]) -> f32 {
        amounts
            .iter()
            .zip(outputs)
            .map(|(amount, output)| amount * output)
            .sum()
    }

    /// Tune semitones or X units, depending on the operator's coordinate mode.
    pub fn first_offset(
        &self,
        operator: usize,
        mode: CoordinateMode,
        outputs: [f32; ENVELOPE_COUNT],
    ) -> f32 {
        let amounts = match mode {
            CoordinateMode::TuneOctave => &self.tune_assignments[operator],
            CoordinateMode::Xy => &self.x_assignments[operator],
        };
        Self::weighted_sum(amounts, outputs)
    }

    /// Octave blend units or Y units, depending on the operator's coordinate mode.
    pub fn second_offset(
        &self,
        operator: usize,
        mode: CoordinateMode,
        outputs: [f32; ENVELOPE_COUNT],
    ) -> f32 {
        let amounts = match mode {
            CoordinateMode::TuneOctave => &self.octave_assignments[operator],
            CoordinateMode::Xy => &self.y_assignments[operator],
        };
        Self::weighted_sum(amounts, outputs)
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
    use crate::operator_coordinates::CoordinateMode;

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
        for invalid in [f32::NAN, f32::INFINITY, -128.01, 128.01] {
            let mut config = EnvelopeConfig::default();
            config.tune_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
        }
        for boundary in [-128.0, 128.0] {
            let mut config = EnvelopeConfig::default();
            config.tune_assignments[1][1] = boundary;
            assert!(config.validate().is_ok());
        }
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            let mut config = EnvelopeConfig::default();
            config.octave_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
        }
        for invalid in [f32::NAN, f32::INFINITY, -532.01, 532.01] {
            let mut config = EnvelopeConfig::default();
            config.x_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
            let mut config = EnvelopeConfig::default();
            config.y_assignments[1][1] = invalid;
            assert!(config.validate().is_err());
        }
        for boundary in [-532.0, 532.0] {
            let mut config = EnvelopeConfig::default();
            config.x_assignments[1][1] = boundary;
            config.y_assignments[2][3] = boundary;
            assert!(config.validate().is_ok());
        }
    }

    #[test]
    fn offsets_apply_amounts_in_destination_units_for_the_active_mode() {
        let mut config = EnvelopeConfig::default();
        config.tune_assignments[2] = [12.0, -6.0, 0.0, 0.0];
        config.octave_assignments[2] = [1.0, -1.0, 0.0, 0.0];
        config.x_assignments[2] = [100.0, 50.0, 0.0, 0.0];
        config.y_assignments[2] = [-200.0, 0.0, 0.0, 0.0];
        let outputs = [0.5, 0.25, 0.0, 0.0];

        let tune_octave = CoordinateMode::TuneOctave;
        assert_eq!(config.first_offset(2, tune_octave, outputs), 4.5);
        assert_eq!(config.second_offset(2, tune_octave, outputs), 0.25);
        assert_eq!(config.first_offset(2, CoordinateMode::Xy, outputs), 62.5);
        assert_eq!(config.second_offset(2, CoordinateMode::Xy, outputs), -100.0);
        assert_eq!(config.first_offset(1, tune_octave, outputs), 0.0);
        assert!(config.uses_envelope(1));
        config.octave_assignments[2][3] = 0.5;
        assert_eq!(config.second_offset(2, tune_octave, [0.0; 4]), 0.0);
        assert!(config.uses_envelope(3));
    }
}
