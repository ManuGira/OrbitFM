use super::envelope::{EnvParam, EnvParamError};
use super::operator_pitch::OPERATOR_COUNT;

pub const ENVELOPE_COUNT: usize = 2;

/// Envelope used by operators with no assigned source. It preserves the
/// 5 ms fade-in and fade-out of the original single-operator playback.
pub const FALLBACK_ENVELOPE: EnvParam = EnvParam {
    attack_s: 0.005,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.005,
};

/// Shared envelope settings and the operator assignment matrix.
///
/// `assignments[operator][envelope]` is true when the envelope feeds the
/// operator. A boolean matrix makes duplicate assignments impossible.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnvelopeConfig {
    pub params: [EnvParam; ENVELOPE_COUNT],
    pub assignments: [[bool; ENVELOPE_COUNT]; OPERATOR_COUNT],
}

impl EnvelopeConfig {
    pub fn validate(&self) -> Result<(), EnvParamError> {
        self.params.iter().try_for_each(EnvParam::validate)
    }

    pub fn has_assignment(&self, operator: usize) -> bool {
        self.assignments[operator].iter().any(|&assigned| assigned)
    }

    pub fn uses_fallback(&self) -> bool {
        (0..OPERATOR_COUNT).any(|operator| !self.has_assignment(operator))
    }

    pub fn uses_envelope(&self, envelope: usize) -> bool {
        self.assignments.iter().any(|assigned| assigned[envelope])
    }

    /// Amplitude applied to the operator's raw signal: the unclamped sum of
    /// its assigned envelope outputs, or the fallback output if none is assigned.
    pub fn operator_amplitude(
        &self,
        operator: usize,
        envelope_outputs: [f32; ENVELOPE_COUNT],
        fallback_output: f32,
    ) -> f32 {
        if !self.has_assignment(operator) {
            return fallback_output;
        }
        self.assignments[operator]
            .iter()
            .zip(envelope_outputs)
            .filter(|(assigned, _)| **assigned)
            .map(|(_, output)| output)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvelopeConfig, FALLBACK_ENVELOPE};

    #[test]
    fn unassigned_operators_use_the_fallback_output() {
        let config = EnvelopeConfig::default();
        assert_eq!(config.operator_amplitude(0, [0.25, 0.5], 0.75), 0.75);
        assert!(config.uses_fallback());
        assert!(!config.uses_envelope(0) && !config.uses_envelope(1));
    }

    #[test]
    fn assigned_operators_sum_their_envelopes_without_clamping() {
        let mut config = EnvelopeConfig::default();
        config.assignments[0] = [true, false];
        config.assignments[1] = [false, true];
        config.assignments[2] = [true, true];
        let outputs = [0.75, 0.5];

        assert_eq!(config.operator_amplitude(0, outputs, 1.0), 0.75);
        assert_eq!(config.operator_amplitude(1, outputs, 1.0), 0.5);
        assert_eq!(config.operator_amplitude(2, outputs, 1.0), 1.25);
        assert_eq!(config.operator_amplitude(3, outputs, 0.125), 0.125);
        assert!(config.uses_fallback());
    }

    #[test]
    fn fallback_is_unused_when_every_operator_is_assigned() {
        let mut config = EnvelopeConfig::default();
        config.assignments = [[true, false]; 4];
        assert!(!config.uses_fallback());
        assert!(config.uses_envelope(0));
        assert!(!config.uses_envelope(1));
    }

    #[test]
    fn invalid_envelope_parameters_are_rejected() {
        let mut config = EnvelopeConfig::default();
        assert!(config.validate().is_ok());
        config.params[1].sustain = 1.5;
        assert!(config.validate().is_err());
    }

    #[test]
    fn fallback_envelope_is_valid() {
        assert!(FALLBACK_ENVELOPE.validate().is_ok());
    }
}
