use super::operator_pitch::OPERATOR_COUNT;
use crate::operator_coordinates::CoordinateMode;
use crate::spiral::SPIRAL_MAX_RADIUS;

pub const MIN_MODULATOR_AMPLITUDE: f32 = -1.0;
pub const MAX_MODULATOR_AMPLITUDE: f32 = 1.0;
/// Largest Tune route or assignment amount magnitude, in semitones.
pub const MAX_TUNE_AMOUNT: f32 = 128.0;
/// Largest Octave route or assignment amount magnitude, in blend units.
pub const MAX_OCTAVE_AMOUNT: f32 = 1.0;
/// Largest X or Y route or assignment amount magnitude: the full spiral span.
pub const MAX_XY_AMOUNT: f32 = 2.0 * SPIRAL_MAX_RADIUS;

/// Operator-to-operator routing amounts in destination units, indexed `[source][destination]`.
///
/// Tune and X/Y amounts scale a previous-sample modulator signal into semitones, and octave
/// amounts into blend units. Each coordinate mode keeps its own amounts, and the destination
/// operator's mode selects which pair modulates it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorRoutingMatrix {
    pub tune: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
    pub octave: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
    pub x: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
    pub y: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
}

impl Default for OperatorRoutingMatrix {
    fn default() -> Self {
        Self {
            tune: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
            octave: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
            x: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
            y: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl OperatorRoutingMatrix {
    pub fn validate(&self) -> Result<(), OperatorRoutingError> {
        for (routes, limit) in [
            (&self.tune, MAX_TUNE_AMOUNT),
            (&self.octave, MAX_OCTAVE_AMOUNT),
            (&self.x, MAX_XY_AMOUNT),
            (&self.y, MAX_XY_AMOUNT),
        ] {
            for (source, destinations) in routes.iter().enumerate() {
                for (destination, amount) in destinations.iter().copied().enumerate() {
                    if !amount.is_finite() {
                        return Err(OperatorRoutingError::NonFinite {
                            source,
                            destination,
                        });
                    }
                    if !(-limit..=limit).contains(&amount) {
                        return Err(OperatorRoutingError::OutOfRange {
                            source,
                            destination,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Returns the first (Tune semitones or X units) and second (Octave blend or Y units)
    /// modulation of `destination` for its coordinate `mode`.
    pub fn modulation(
        &self,
        previous_modulator_signals: &[f32; OPERATOR_COUNT],
        destination: usize,
        mode: CoordinateMode,
    ) -> (f32, f32) {
        let (first, second) = match mode {
            CoordinateMode::TuneOctave => (&self.tune, &self.octave),
            CoordinateMode::Xy => (&self.x, &self.y),
        };
        let mut first_sum = 0.0;
        let mut second_sum = 0.0;
        for (source, signal) in previous_modulator_signals.iter().enumerate() {
            first_sum += signal * first[source][destination];
            second_sum += signal * second[source][destination];
        }
        (first_sum, second_sum)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorRoutingError {
    NonFinite { source: usize, destination: usize },
    OutOfRange { source: usize, destination: usize },
}

pub fn modulator_signal(raw_signal: f32, modulator_level: f32) -> f32 {
    raw_signal * modulator_level
}

#[cfg(test)]
mod tests {
    use super::{OperatorRoutingError, OperatorRoutingMatrix, modulator_signal};
    use crate::operator_coordinates::CoordinateMode;

    #[test]
    fn routes_scale_signed_previous_signals_in_destination_units_per_mode() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.tune[0][2] = 0.5;
        matrix.tune[1][2] = 0.25;
        matrix.tune[3][2] = -0.5;
        matrix.octave[0][2] = -0.5;
        matrix.x[0][2] = 100.0;
        matrix.x[1][2] = -50.0;
        matrix.y[3][2] = 200.0;
        let signals = [6.0, -4.0, 0.0, 2.0];

        let tune_octave = CoordinateMode::TuneOctave;
        assert_eq!(matrix.modulation(&signals, 2, tune_octave), (1.0, -3.0));
        assert_eq!(
            matrix.modulation(&signals, 2, CoordinateMode::Xy),
            (800.0, 400.0)
        );
        assert_eq!(matrix.modulation(&signals, 1, tune_octave), (0.0, 0.0));
    }

    #[test]
    fn routing_matrix_rejects_invalid_entries_without_mutating_itself() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.tune[0][1] = 0.5;
        let valid = matrix;

        matrix.tune[2][3] = f32::NAN;
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::NonFinite {
                source: 2,
                destination: 3
            })
        );
        matrix = valid;
        matrix.octave[3][2] = -1.01;
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::OutOfRange {
                source: 3,
                destination: 2
            })
        );
        matrix = valid;
        matrix.tune[3][2] = 128.01;
        assert!(matrix.validate().is_err());
        matrix.tune[3][2] = -128.0;
        matrix.tune[0][0] = 128.0;
        assert!(matrix.validate().is_ok());
        matrix.x[1][1] = 532.01;
        assert!(matrix.validate().is_err());
        matrix.x[1][1] = -532.0;
        matrix.y[2][2] = 532.0;
        assert!(matrix.validate().is_ok());
        matrix.y[2][2] = -532.01;
        assert!(matrix.validate().is_err());
    }

    #[test]
    fn modulator_signal_uses_the_signed_unclamped_level() {
        assert_eq!(modulator_signal(-0.5, 12.0), -6.0);
        assert_eq!(modulator_signal(0.5, 12.0), 6.0);
        assert_eq!(modulator_signal(1.5, 12.0), 18.0);
    }
}
