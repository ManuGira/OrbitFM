use super::destination::{DESTINATION_METADATA, DestinationId};
use super::operator_pitch::OPERATOR_COUNT;
use crate::spiral::SPIRAL_MAX_RADIUS;

pub const MIN_MODULATOR_AMPLITUDE: f32 = -1.0;
pub const MAX_MODULATOR_AMPLITUDE: f32 = 1.0;
/// Largest Tune route or assignment amount magnitude, in semitones.
pub const MAX_TUNE_AMOUNT: f32 = 128.0;
/// Largest Octave route or assignment amount magnitude, in blend units.
pub const MAX_OCTAVE_AMOUNT: f32 = 1.0;
/// Largest X or Y route or assignment amount magnitude: the full spiral span.
pub const MAX_XY_AMOUNT: f32 = 2.0 * SPIRAL_MAX_RADIUS;

/// Folds source signals in index order from `0.0` using their matching amounts.
#[inline]
pub(crate) fn weighted_sum<const N: usize>(signals: &[f32; N], amounts: &[f32; N]) -> f32 {
    let mut sum = 0.0;
    for index in 0..N {
        sum += signals[index] * amounts[index];
    }
    sum
}

/// Operator-to-operator amounts in destination units, stored as
/// `[destination operator][destination id][source operator]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorRoutingMatrix {
    routes: [[[f32; OPERATOR_COUNT]; DestinationId::COUNT]; OPERATOR_COUNT],
}

impl Default for OperatorRoutingMatrix {
    fn default() -> Self {
        Self {
            routes: [[[0.0; OPERATOR_COUNT]; DestinationId::COUNT]; OPERATOR_COUNT],
        }
    }
}

impl OperatorRoutingMatrix {
    /// Gets the amount from `source` to `operator` for `destination`.
    #[inline]
    pub fn amount(&self, source: usize, operator: usize, destination: DestinationId) -> f32 {
        self.routes[operator][destination.index()][source]
    }

    /// Sets the amount from `source` to `operator` for `destination`.
    #[inline]
    pub fn set_amount(
        &mut self,
        source: usize,
        operator: usize,
        destination: DestinationId,
        amount: f32,
    ) {
        self.routes[operator][destination.index()][source] = amount;
    }

    #[inline]
    pub(crate) fn route_sum(
        &self,
        previous: &[f32; OPERATOR_COUNT],
        operator: usize,
        destination: DestinationId,
    ) -> f32 {
        weighted_sum(previous, &self.routes[operator][destination.index()])
    }

    /// Whether any operator route targets a pitch-coordinate destination.
    pub fn has_pitch_modulation(&self) -> bool {
        for operator in 0..OPERATOR_COUNT {
            for destination in [
                DestinationId::Tune,
                DestinationId::Octave,
                DestinationId::X,
                DestinationId::Y,
            ] {
                for source in 0..OPERATOR_COUNT {
                    if self.amount(source, operator, destination) != 0.0 {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn validate(&self) -> Result<(), OperatorRoutingError> {
        for destination in DestinationId::ALL {
            let metadata = DESTINATION_METADATA[destination.index()];
            let (min_amount, max_amount) = metadata.amount_range;
            for source in 0..OPERATOR_COUNT {
                for operator in 0..OPERATOR_COUNT {
                    let amount = self.amount(source, operator, destination);
                    if !amount.is_finite() {
                        return Err(OperatorRoutingError::NonFinite {
                            source,
                            destination: operator,
                        });
                    }
                    if !metadata.supports_operator {
                        if amount != 0.0 {
                            return Err(OperatorRoutingError::UnsupportedDestination {
                                source,
                                operator,
                            });
                        }
                    } else if !(min_amount..=max_amount).contains(&amount) {
                        return Err(OperatorRoutingError::OutOfRange {
                            source,
                            destination: operator,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorRoutingError {
    NonFinite { source: usize, destination: usize },
    OutOfRange { source: usize, destination: usize },
    UnsupportedDestination { source: usize, operator: usize },
}

pub fn modulator_signal(raw_signal: f32, modulator_level: f32) -> f32 {
    raw_signal * modulator_level
}

#[cfg(test)]
mod tests {
    use super::{OperatorRoutingError, OperatorRoutingMatrix, modulator_signal, weighted_sum};
    use crate::dsp::destination::DestinationId;

    #[test]
    fn routes_scale_signed_previous_signals_in_destination_units() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.set_amount(0, 2, DestinationId::Tune, 0.5);
        matrix.set_amount(1, 2, DestinationId::Tune, 0.25);
        matrix.set_amount(3, 2, DestinationId::Tune, -0.5);
        matrix.set_amount(0, 2, DestinationId::Octave, -0.5);
        matrix.set_amount(0, 2, DestinationId::X, 100.0);
        matrix.set_amount(1, 2, DestinationId::X, -50.0);
        matrix.set_amount(3, 2, DestinationId::Y, 200.0);
        let signals = [6.0, -4.0, 0.0, 2.0];

        assert_eq!(matrix.route_sum(&signals, 2, DestinationId::Tune), 1.0);
        assert_eq!(matrix.route_sum(&signals, 2, DestinationId::Octave), -3.0);
        assert_eq!(matrix.route_sum(&signals, 2, DestinationId::X), 800.0);
        assert_eq!(matrix.route_sum(&signals, 2, DestinationId::Y), 400.0);
        assert_eq!(matrix.route_sum(&signals, 1, DestinationId::Tune), 0.0);
        assert_eq!(matrix.amount(3, 2, DestinationId::Tune), -0.5);
    }

    #[test]
    fn pitch_modulation_checks_all_coordinate_destinations_and_ignores_zero() {
        for destination in [
            DestinationId::Tune,
            DestinationId::Octave,
            DestinationId::X,
            DestinationId::Y,
        ] {
            let mut matrix = OperatorRoutingMatrix::default();
            matrix.set_amount(0, 0, destination, 0.25);
            assert!(matrix.has_pitch_modulation(), "{destination:?}");
            matrix.set_amount(0, 0, destination, -0.0);
            assert!(!matrix.has_pitch_modulation(), "{destination:?}");
        }
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.set_amount(0, 0, DestinationId::Carrier, 0.0);
        matrix.set_amount(0, 0, DestinationId::Modulator, -0.0);
        assert!(!matrix.has_pitch_modulation());
    }

    #[test]
    fn validates_destination_ranges_and_disallowed_level_routes() {
        let mut matrix = OperatorRoutingMatrix::default();
        for (destination, limit) in [
            (DestinationId::Tune, 128.0),
            (DestinationId::Octave, 1.0),
            (DestinationId::X, 532.0),
            (DestinationId::Y, 532.0),
        ] {
            matrix.set_amount(3, 2, destination, limit);
            assert_eq!(matrix.validate(), Ok(()), "{destination:?} upper limit");
            matrix.set_amount(3, 2, destination, -limit);
            assert_eq!(matrix.validate(), Ok(()), "{destination:?} lower limit");
            matrix.set_amount(3, 2, destination, limit + 0.01);
            assert_eq!(
                matrix.validate(),
                Err(OperatorRoutingError::OutOfRange {
                    source: 3,
                    destination: 2,
                }),
                "{destination:?} over limit"
            );
            matrix.set_amount(3, 2, destination, 0.0);
        }

        for destination in [DestinationId::Carrier, DestinationId::Modulator] {
            matrix.set_amount(2, 1, destination, -0.0);
            assert_eq!(matrix.validate(), Ok(()));
            matrix.set_amount(2, 1, destination, 0.01);
            assert_eq!(
                matrix.validate(),
                Err(OperatorRoutingError::UnsupportedDestination {
                    source: 2,
                    operator: 1
                })
            );
            matrix.set_amount(2, 1, destination, 0.0);
        }
    }

    #[test]
    fn route_validation_uses_each_metadata_range_endpoint() {
        let metadata = DestinationId::PulseWidth.metadata();
        let (min_amount, max_amount) = metadata.amount_range;
        assert_ne!(
            min_amount, -max_amount,
            "test destination range is asymmetric"
        );
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.set_amount(0, 0, DestinationId::PulseWidth, min_amount);
        assert_eq!(matrix.validate(), Ok(()));
        matrix.set_amount(0, 0, DestinationId::PulseWidth, max_amount);
        assert_eq!(matrix.validate(), Ok(()));
        for invalid in [min_amount - 0.01, max_amount + 0.01] {
            matrix.set_amount(0, 0, DestinationId::PulseWidth, invalid);
            assert_eq!(
                matrix.validate(),
                Err(OperatorRoutingError::OutOfRange {
                    source: 0,
                    destination: 0,
                })
            );
        }
    }

    #[test]
    fn validation_rejects_non_finite_routes_in_destination_order() {
        let mut matrix = OperatorRoutingMatrix::default();
        matrix.set_amount(1, 3, DestinationId::Carrier, f32::NAN);
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::NonFinite {
                source: 1,
                destination: 3
            })
        );
        matrix.set_amount(1, 3, DestinationId::Carrier, 0.0);
        matrix.set_amount(3, 2, DestinationId::Tune, f32::INFINITY);
        assert_eq!(
            matrix.validate(),
            Err(OperatorRoutingError::NonFinite {
                source: 3,
                destination: 2
            })
        );
    }

    #[test]
    fn weighted_sum_preserves_sequential_fold_order_from_zero() {
        let ones = [1.0; 3];
        assert_eq!(weighted_sum(&[1.0e20, -1.0e20, 1.0], &ones), 1.0);
        assert_eq!(weighted_sum(&[1.0, 1.0e20, -1.0e20], &ones), 0.0);
    }

    #[test]
    fn modulator_signal_uses_the_signed_unclamped_level() {
        assert_eq!(modulator_signal(-0.5, 12.0), -6.0);
        assert_eq!(modulator_signal(0.5, 12.0), 6.0);
        assert_eq!(modulator_signal(1.5, 12.0), 18.0);
    }
}
