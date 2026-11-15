use super::lfo::{LfoParam, LfoParamError};
use super::operator_pitch::OPERATOR_COUNT;

pub const LFO_COUNT: usize = 2;

/// Shared host settings and weighted operator assignments for the two reusable LFO sources.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoConfig {
    pub params: [LfoParam; LFO_COUNT],
    pub assignments: [[f32; LFO_COUNT]; OPERATOR_COUNT],
}

impl Default for LfoConfig {
    fn default() -> Self {
        Self {
            params: [LfoParam::default(); LFO_COUNT],
            assignments: [[0.0; LFO_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl LfoConfig {
    pub fn validate(&self) -> Result<(), LfoParamError> {
        self.params.iter().try_for_each(LfoParam::validate)?;
        for weight in self.assignments.iter().flatten() {
            if !weight.is_finite() {
                return Err(LfoParamError::NonFinite {
                    param: "assignment",
                });
            }
            if !(-1.0..=1.0).contains(weight) {
                return Err(LfoParamError::OutOfRange {
                    param: "assignment",
                });
            }
        }
        Ok(())
    }

    /// Set one source-to-operator assignment weight in -1..=1.
    pub fn set_assignment(
        &mut self,
        operator: usize,
        lfo: usize,
        weight: f32,
    ) -> Result<(), LfoAssignmentError> {
        if !weight.is_finite() {
            return Err(LfoAssignmentError::NonFinite);
        }
        if !(-1.0..=1.0).contains(&weight) {
            return Err(LfoAssignmentError::OutOfRange);
        }
        let Some(assignments) = self.assignments.get_mut(operator) else {
            return Err(LfoAssignmentError::InvalidOperator { operator });
        };
        let Some(assignment) = assignments.get_mut(lfo) else {
            return Err(LfoAssignmentError::InvalidSource { source: lfo });
        };
        *assignment = weight;
        Ok(())
    }

    /// Sum weighted LFO outputs as additive amplitude sources.
    /// An operator without an assigned LFO receives a neutral amplitude of zero.
    pub fn operator_amplitude(&self, operator: usize, lfo_outputs: [f32; LFO_COUNT]) -> f32 {
        self.assignments
            .get(operator)
            .map(|assignments| {
                assignments
                    .iter()
                    .zip(lfo_outputs)
                    .map(|(weight, output)| weight * output)
                    .sum()
            })
            .unwrap_or(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoAssignmentError {
    InvalidOperator { operator: usize },
    InvalidSource { source: usize },
    NonFinite,
    OutOfRange,
}

#[cfg(test)]
mod tests {
    use super::{LfoAssignmentError, LfoConfig};
    use crate::dsp::lfo::LfoParamError;

    #[test]
    fn default_config_has_two_neutral_sources() {
        let config = LfoConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.params.len(), 2);
        assert!(config.params.iter().all(|param| param.depth == 0.0));
        assert!(
            config
                .assignments
                .iter()
                .flatten()
                .all(|weight| *weight == 0.0)
        );
    }

    #[test]
    fn lfo_assignments_are_bounded_idempotent_and_reject_invalid_indices() {
        let mut config = LfoConfig::default();
        config.set_assignment(0, 0, 0.5).unwrap();
        config.set_assignment(0, 0, 0.5).unwrap();
        config.set_assignment(1, 0, -0.75).unwrap();
        assert_eq!(config.assignments[0][0], 0.5);
        assert_eq!(config.assignments[1][0], -0.75);

        assert_eq!(
            config.set_assignment(4, 0, 1.0),
            Err(LfoAssignmentError::InvalidOperator { operator: 4 })
        );
        assert_eq!(
            config.set_assignment(0, 2, 1.0),
            Err(LfoAssignmentError::InvalidSource { source: 2 })
        );
        assert_eq!(
            config.set_assignment(0, 1, f32::NAN),
            Err(LfoAssignmentError::NonFinite)
        );
        assert_eq!(
            config.set_assignment(0, 1, 1.1),
            Err(LfoAssignmentError::OutOfRange)
        );
        assert_eq!(config.assignments[0][0], 0.5);
        assert_eq!(config.assignments[1][0], -0.75);
    }

    #[test]
    fn assigned_lfo_outputs_add_and_unassigned_operators_are_neutral() {
        let mut config = LfoConfig::default();
        config.set_assignment(0, 0, 0.5).unwrap();
        config.set_assignment(0, 1, -1.0).unwrap();
        config.set_assignment(1, 0, 0.5).unwrap();

        assert_eq!(config.operator_amplitude(0, [0.5, 0.25]), 0.0);
        assert_eq!(config.operator_amplitude(1, [0.5, 0.25]), 0.25);
        assert_eq!(config.operator_amplitude(2, [0.5, 0.25]), 0.0);
    }

    #[test]
    fn invalid_source_parameters_reject_the_config() {
        let mut config = LfoConfig::default();
        config.params[1].rate_hz = 0.0;
        assert!(config.validate().is_err());
    }

    #[test]
    fn invalid_assignment_weights_reject_the_config() {
        let mut config = LfoConfig::default();
        config.assignments[0][0] = f32::NAN;
        assert_eq!(
            config.validate(),
            Err(LfoParamError::NonFinite {
                param: "assignment"
            })
        );
        config.assignments[0][0] = -1.1;
        assert_eq!(
            config.validate(),
            Err(LfoParamError::OutOfRange {
                param: "assignment"
            })
        );
    }
}
