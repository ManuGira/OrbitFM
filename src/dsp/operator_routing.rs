use super::operator_pitch::OPERATOR_COUNT;

pub const MIN_MODULATOR_AMPLITUDE: f32 = -64.0;
pub const MAX_MODULATOR_AMPLITUDE: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorRoutingMatrix {
    pub routes: [[f32; OPERATOR_COUNT]; OPERATOR_COUNT],
}

impl Default for OperatorRoutingMatrix {
    fn default() -> Self {
        Self {
            routes: [[0.0; OPERATOR_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl OperatorRoutingMatrix {
    pub fn validate(&self) -> Result<(), OperatorRoutingError> {
        for (source, destinations) in self.routes.iter().enumerate() {
            for (destination, amount) in destinations.iter().copied().enumerate() {
                if !amount.is_finite() {
                    return Err(OperatorRoutingError::NonFinite {
                        source,
                        destination,
                    });
                }
                if !(-1.0..=1.0).contains(&amount) {
                    return Err(OperatorRoutingError::OutOfRange {
                        source,
                        destination,
                    });
                }
            }
        }
        Ok(())
    }

    pub fn pitch_modulation(
        &self,
        previous_modulator_signals: &[f32; OPERATOR_COUNT],
        destination: usize,
    ) -> f32 {
        previous_modulator_signals
            .iter()
            .enumerate()
            .map(|(source, signal)| signal * self.routes[source][destination])
            .sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorRoutingError {
    NonFinite { source: usize, destination: usize },
    OutOfRange { source: usize, destination: usize },
}

pub fn modulator_signal(base_signal: f32, modulator_amplitude: f32) -> f32 {
    base_signal * modulator_amplitude
}

#[cfg(test)]
mod tests {
    use super::{OperatorRoutingError, OperatorRoutingMatrix, modulator_signal};

    #[test]
    fn routes_scale_signed_previous_signals_and_sum_per_destination() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.routes[0][2] = 0.5;
        matrix.routes[1][2] = 0.25;
        matrix.routes[3][2] = -0.5;
        matrix.routes[0][1] = -0.5;

        assert_eq!(matrix.pitch_modulation(&[6.0, -4.0, 0.0, 2.0], 2), 1.0);
        assert_eq!(matrix.pitch_modulation(&[6.0, -4.0, 0.0, 2.0], 1), -3.0);
    }

    #[test]
    fn routing_matrix_rejects_invalid_entries_without_mutating_itself() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.routes[0][1] = 0.5;
        let valid = matrix;

        matrix.routes[2][3] = f32::NAN;
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::NonFinite {
                source: 2,
                destination: 3
            })
        );
        matrix = valid;
        matrix.routes[3][2] = -1.01;
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::OutOfRange {
                source: 3,
                destination: 2
            })
        );
    }

    #[test]
    fn modulator_signal_uses_the_signed_unclamped_base_signal() {
        assert_eq!(modulator_signal(-0.5, 12.0), -6.0);
        assert_eq!(modulator_signal(0.5, 12.0), 6.0);
        assert_eq!(modulator_signal(1.5, 12.0), 18.0);
    }
}
