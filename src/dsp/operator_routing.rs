use super::operator_pitch::OPERATOR_COUNT;

pub const MIN_MODULATOR_AMPLITUDE: f32 = -1.0;
pub const MAX_MODULATOR_AMPLITUDE: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorRoutingMatrix {
    pub tune: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
    pub octave: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
}

impl Default for OperatorRoutingMatrix {
    fn default() -> Self {
        Self {
            tune: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
            octave: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl OperatorRoutingMatrix {
    pub fn validate(&self) -> Result<(), OperatorRoutingError> {
        for (routes, range) in [(&self.tune, -64.0..=64.0), (&self.octave, -1.0..=1.0)] {
            for (source, destinations) in routes.iter().enumerate() {
                for (destination, amount) in destinations.iter().copied().enumerate() {
                    if !amount.is_finite() {
                        return Err(OperatorRoutingError::NonFinite {
                            source,
                            destination,
                        });
                    }
                    if !range.contains(&amount) {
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

    pub fn modulation(
        &self,
        previous_modulator_signals: &[f32; OPERATOR_COUNT],
        destination: usize,
    ) -> (f32, f32) {
        let mut tune = 0.0;
        let mut octave = 0.0;
        for (source, signal) in previous_modulator_signals.iter().enumerate() {
            tune += signal * self.tune[source][destination];
            octave += signal * self.octave[source][destination];
        }
        (tune, octave)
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

    #[test]
    fn routes_scale_signed_previous_signals_and_sum_per_destination() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.tune[0][2] = 0.5;
        matrix.tune[1][2] = 0.25;
        matrix.tune[3][2] = -0.5;
        matrix.octave[0][2] = -0.5;

        assert_eq!(matrix.modulation(&[6.0, -4.0, 0.0, 2.0], 2), (1.0, -3.0));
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
        matrix.tune[3][2] = 64.01;
        assert!(matrix.validate().is_err());
    }

    #[test]
    fn modulator_signal_uses_the_signed_unclamped_level() {
        assert_eq!(modulator_signal(-0.5, 12.0), -6.0);
        assert_eq!(modulator_signal(0.5, 12.0), 6.0);
        assert_eq!(modulator_signal(1.5, 12.0), 18.0);
    }
}
