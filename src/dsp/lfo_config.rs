use super::lfo::{LfoParam, LfoParamError};
use super::operator_pitch::OPERATOR_COUNT;

pub const LFO_COUNT: usize = 2;

/// Shared host settings and bounded operator assignments for the two reusable LFO sources.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoConfig {
    pub params: [LfoParam; LFO_COUNT],
    pub assignments: [[bool; LFO_COUNT]; OPERATOR_COUNT],
}

impl Default for LfoConfig {
    fn default() -> Self {
        Self {
            params: [LfoParam::default(); LFO_COUNT],
            assignments: [[false; LFO_COUNT]; OPERATOR_COUNT],
        }
    }
}

impl LfoConfig {
    pub fn validate(&self) -> Result<(), LfoParamError> {
        self.params.iter().try_for_each(LfoParam::validate)
    }

    /// Set one source-to-operator assignment. Repeating an assignment is idempotent.
    pub fn set_assignment(
        &mut self,
        operator: usize,
        lfo: usize,
        assigned: bool,
    ) -> Result<(), LfoAssignmentError> {
        let Some(assignments) = self.assignments.get_mut(operator) else {
            return Err(LfoAssignmentError::InvalidOperator { operator });
        };
        let Some(assignment) = assignments.get_mut(lfo) else {
            return Err(LfoAssignmentError::InvalidSource { source: lfo });
        };
        *assignment = assigned;
        Ok(())
    }

    /// Sum assigned LFO outputs as additive amplitude sources.
    /// An operator without an assigned LFO receives a neutral amplitude of zero.
    pub fn operator_amplitude(&self, operator: usize, lfo_outputs: [f32; LFO_COUNT]) -> f32 {
        self.assignments
            .get(operator)
            .map(|assignments| {
                assignments
                    .iter()
                    .zip(lfo_outputs)
                    .filter(|(assigned, _)| **assigned)
                    .map(|(_, output)| output)
                    .sum()
            })
            .unwrap_or(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoAssignmentError {
    InvalidOperator { operator: usize },
    InvalidSource { source: usize },
}

#[cfg(test)]
mod tests {
    use super::{LfoAssignmentError, LfoConfig};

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
                .all(|assigned| !assigned)
        );
    }

    #[test]
    fn lfo_assignments_are_bounded_idempotent_and_reject_invalid_indices() {
        let mut config = LfoConfig::default();
        config.set_assignment(0, 0, true).unwrap();
        config.set_assignment(0, 0, true).unwrap();
        config.set_assignment(1, 0, true).unwrap();
        assert!(config.assignments[0][0]);
        assert!(config.assignments[1][0]);

        assert_eq!(
            config.set_assignment(4, 0, true),
            Err(LfoAssignmentError::InvalidOperator { operator: 4 })
        );
        assert_eq!(
            config.set_assignment(0, 2, true),
            Err(LfoAssignmentError::InvalidSource { source: 2 })
        );
        assert!(config.assignments[0][0]);
        assert!(config.assignments[1][0]);
    }

    #[test]
    fn assigned_lfo_outputs_add_and_unassigned_operators_are_neutral() {
        let mut config = LfoConfig::default();
        config.set_assignment(0, 0, true).unwrap();
        config.set_assignment(0, 1, true).unwrap();
        config.set_assignment(1, 0, true).unwrap();

        assert_eq!(config.operator_amplitude(0, [0.5, 0.25]), 0.75);
        assert_eq!(config.operator_amplitude(1, [0.5, 0.25]), 0.5);
        assert_eq!(config.operator_amplitude(2, [0.5, 0.25]), 0.0);
    }

    #[test]
    fn invalid_source_parameters_reject_the_config() {
        let mut config = LfoConfig::default();
        config.params[1].rate_hz = 0.0;
        assert!(config.validate().is_err());
    }
}
