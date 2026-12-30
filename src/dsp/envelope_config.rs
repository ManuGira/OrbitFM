use super::destination::DestinationId;
use super::envelope::{EnvParam, EnvParamError};
use super::operator_pitch::OPERATOR_COUNT;
use super::operator_routing::weighted_sum;

pub const ENVELOPE_COUNT: usize = 4;

/// Shared ADSR parameters and destination assignments.
///
/// Assignment amounts are stored as `[operator][destination][envelope]`; use
/// `amount(envelope, operator, destination)` to keep source/destination order explicit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeConfig {
    pub params: [EnvParam; ENVELOPE_COUNT],
    assignments: [[[f32; ENVELOPE_COUNT]; DestinationId::COUNT]; OPERATOR_COUNT],
}

impl Default for EnvelopeConfig {
    fn default() -> Self {
        let mut config = Self {
            params: [EnvParam::default(); ENVELOPE_COUNT],
            assignments: [[[0.0; ENVELOPE_COUNT]; DestinationId::COUNT]; OPERATOR_COUNT],
        };
        config.set_amount(0, 0, DestinationId::Carrier, 1.0);
        config
    }
}

impl EnvelopeConfig {
    /// Gets the amount from `envelope` to `operator` for `destination`.
    #[inline]
    pub fn amount(&self, envelope: usize, operator: usize, destination: DestinationId) -> f32 {
        self.assignments[operator][destination.index()][envelope]
    }

    /// Sets the amount from `envelope` to `operator` for `destination`.
    #[inline]
    pub fn set_amount(
        &mut self,
        envelope: usize,
        operator: usize,
        destination: DestinationId,
        amount: f32,
    ) {
        self.assignments[operator][destination.index()][envelope] = amount;
    }

    #[inline(always)]
    pub(crate) fn envelope_sum(
        &self,
        outputs: &[f32; ENVELOPE_COUNT],
        operator: usize,
        destination: DestinationId,
    ) -> f32 {
        weighted_sum(outputs, &self.assignments[operator][destination.index()])
    }

    pub fn validate(&self) -> Result<(), EnvParamError> {
        self.params.iter().try_for_each(EnvParam::validate)?;
        for destination in DestinationId::ALL {
            let metadata = destination.metadata();
            let (min_amount, max_amount) = metadata.amount_range;
            for operator in 0..OPERATOR_COUNT {
                for envelope in 0..ENVELOPE_COUNT {
                    let amount = self.amount(envelope, operator, destination);
                    if !amount.is_finite() {
                        return Err(EnvParamError::NonFinite {
                            param: metadata.validation_name,
                        });
                    }
                    if !(min_amount..=max_amount).contains(&amount) {
                        return Err(EnvParamError::OutOfRange {
                            param: metadata.validation_name,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether an envelope has a nonzero assignment to any supported destination.
    #[inline]
    pub fn uses_envelope(&self, envelope: usize) -> bool {
        for operator in 0..OPERATOR_COUNT {
            for destination in DestinationId::ALL {
                if destination.metadata().supports_envelope
                    && self.amount(envelope, operator, destination) != 0.0
                {
                    return true;
                }
            }
        }
        false
    }

    /// Whether any envelope assignment targets a pitch-coordinate destination.
    #[inline]
    pub fn has_pitch_modulation(&self) -> bool {
        [
            DestinationId::Tune,
            DestinationId::Octave,
            DestinationId::X,
            DestinationId::Y,
        ]
        .into_iter()
        .any(|destination| {
            (0..OPERATOR_COUNT).any(|operator| {
                (0..ENVELOPE_COUNT)
                    .any(|envelope| self.amount(envelope, operator, destination) != 0.0)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{ENVELOPE_COUNT, EnvelopeConfig};
    use crate::dsp::destination::DestinationId;
    use crate::dsp::envelope::EnvParamError;

    #[test]
    fn defaults_and_independent_signed_unclamped_sums() {
        let mut config = EnvelopeConfig::default();
        assert_eq!(
            config.envelope_sum(&[0.75, 0.5, 0.0, 0.0], 0, DestinationId::Carrier),
            0.75
        );
        assert_eq!(
            config.envelope_sum(&[1.0; ENVELOPE_COUNT], 1, DestinationId::Carrier),
            0.0
        );
        config.set_amount(0, 0, DestinationId::Carrier, -1.0);
        config.set_amount(1, 0, DestinationId::Carrier, -1.0);
        config.set_amount(0, 0, DestinationId::Modulator, 1.0);
        config.set_amount(1, 0, DestinationId::Modulator, 1.0);
        assert_eq!(
            config.envelope_sum(&[1.0; ENVELOPE_COUNT], 0, DestinationId::Carrier),
            -2.0
        );
        assert_eq!(
            1.0 + config.envelope_sum(&[1.0; ENVELOPE_COUNT], 0, DestinationId::Modulator),
            3.0
        );
        config.set_amount(0, 0, DestinationId::Modulator, -1.0);
        config.set_amount(1, 0, DestinationId::Modulator, -1.0);
        assert_eq!(
            -1.0 + config.envelope_sum(&[1.0; ENVELOPE_COUNT], 0, DestinationId::Modulator),
            -3.0
        );
        assert!(config.uses_envelope(0));
        assert!(config.uses_envelope(1));
        assert!((2..4).all(|index| !config.uses_envelope(index)));

        config.set_amount(2, 1, DestinationId::Carrier, 0.5);
        config.set_amount(3, 1, DestinationId::Modulator, 0.25);
        assert_eq!(
            config.envelope_sum(&[0.0, 0.0, 0.5, 1.0], 1, DestinationId::Carrier),
            0.25
        );
        assert_eq!(
            0.5 + config.envelope_sum(&[0.0, 0.0, 0.5, 1.0], 1, DestinationId::Modulator),
            0.75
        );
        assert!(config.uses_envelope(2) && config.uses_envelope(3));
    }

    #[test]
    fn assignments_and_adsr_are_validated_in_destination_order() {
        let mut config = EnvelopeConfig::default();
        config.params[1].sustain = 1.5;
        assert!(config.validate().is_err());
        config = EnvelopeConfig::default();
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            config.set_amount(0, 0, DestinationId::Carrier, invalid);
            assert!(config.validate().is_err());
        }
        config = EnvelopeConfig::default();
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            config.set_amount(0, 0, DestinationId::Modulator, invalid);
            assert!(config.validate().is_err());
        }
        config.set_amount(0, 0, DestinationId::Modulator, f32::NAN);
        assert_eq!(
            config.validate(),
            Err(EnvParamError::NonFinite {
                param: "modulator assignment"
            })
        );
        for invalid in [f32::NAN, f32::INFINITY, -128.01, 128.01] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::Tune, invalid);
            assert!(config.validate().is_err());
        }
        for boundary in [-128.0, 128.0] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::Tune, boundary);
            assert!(config.validate().is_ok());
        }
        for invalid in [f32::NAN, f32::INFINITY, -1.01, 1.01] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::Octave, invalid);
            assert!(config.validate().is_err());
        }
        for invalid in [f32::NAN, f32::INFINITY, -532.01, 532.01] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::X, invalid);
            assert!(config.validate().is_err());
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::Y, invalid);
            assert!(config.validate().is_err());
        }
        for boundary in [-532.0, 532.0] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(1, 1, DestinationId::X, boundary);
            config.set_amount(3, 2, DestinationId::Y, boundary);
            assert!(config.validate().is_ok());
        }
    }

    #[test]
    fn envelope_validation_uses_each_metadata_range_endpoint() {
        let metadata = DestinationId::PulseWidth.metadata();
        let (min_amount, max_amount) = metadata.amount_range;
        assert_ne!(
            min_amount, -max_amount,
            "test destination range is asymmetric"
        );
        let mut config = EnvelopeConfig::default();
        config.set_amount(0, 0, DestinationId::PulseWidth, min_amount);
        assert_eq!(config.validate(), Ok(()));
        config.set_amount(0, 0, DestinationId::PulseWidth, max_amount);
        assert_eq!(config.validate(), Ok(()));
        for invalid in [min_amount - 0.01, max_amount + 0.01] {
            config.set_amount(0, 0, DestinationId::PulseWidth, invalid);
            assert!(matches!(
                config.validate(),
                Err(EnvParamError::OutOfRange {
                    param: "pulse width assignment"
                })
            ));
        }
    }

    #[test]
    fn envelope_sums_keep_independent_coordinate_destinations() {
        let mut config = EnvelopeConfig::default();
        for (envelope, destination, amount) in [
            (0, DestinationId::Tune, 12.0),
            (1, DestinationId::Tune, -6.0),
            (0, DestinationId::Octave, 1.0),
            (1, DestinationId::Octave, -1.0),
            (0, DestinationId::X, 100.0),
            (1, DestinationId::X, 50.0),
            (0, DestinationId::Y, -200.0),
        ] {
            config.set_amount(envelope, 2, destination, amount);
        }
        let outputs = [0.5, 0.25, 0.0, 0.0];
        assert_eq!(config.envelope_sum(&outputs, 2, DestinationId::Tune), 4.5);
        assert_eq!(
            config.envelope_sum(&outputs, 2, DestinationId::Octave),
            0.25
        );
        assert_eq!(config.envelope_sum(&outputs, 2, DestinationId::X), 62.5);
        assert_eq!(config.envelope_sum(&outputs, 2, DestinationId::Y), -100.0);
        assert_eq!(config.envelope_sum(&outputs, 1, DestinationId::Tune), 0.0);
        assert!(config.uses_envelope(1));
        config.set_amount(3, 2, DestinationId::Octave, 0.5);
        assert_eq!(
            config.envelope_sum(&[0.0; ENVELOPE_COUNT], 2, DestinationId::Octave),
            0.0
        );
        assert!(config.uses_envelope(3));
    }

    #[test]
    fn pitch_modulation_includes_inactive_mode_assignments() {
        for destination in [
            DestinationId::Tune,
            DestinationId::Octave,
            DestinationId::X,
            DestinationId::Y,
        ] {
            let mut config = EnvelopeConfig::default();
            config.set_amount(2, 1, destination, 0.25);
            assert!(config.has_pitch_modulation(), "{destination:?}");
            config.set_amount(2, 1, destination, -0.0);
            assert!(!config.has_pitch_modulation(), "{destination:?}");
        }
        let mut config = EnvelopeConfig::default();
        config.set_amount(1, 0, DestinationId::Carrier, 0.5);
        config.set_amount(1, 0, DestinationId::Modulator, -0.5);
        assert!(!config.has_pitch_modulation());
    }
}
