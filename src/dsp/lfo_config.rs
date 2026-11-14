use super::lfo::{LfoParam, LfoParamError};

pub const LFO_COUNT: usize = 2;

/// Shared host settings for the two reusable LFO sources.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoConfig {
    pub params: [LfoParam; LFO_COUNT],
}

impl Default for LfoConfig {
    fn default() -> Self {
        Self {
            params: [LfoParam::default(); LFO_COUNT],
        }
    }
}

impl LfoConfig {
    pub fn validate(&self) -> Result<(), LfoParamError> {
        self.params.iter().try_for_each(LfoParam::validate)
    }
}

#[cfg(test)]
mod tests {
    use super::LfoConfig;

    #[test]
    fn default_config_has_two_neutral_sources() {
        let config = LfoConfig::default();
        assert!(config.validate().is_ok());
        assert_eq!(config.params.len(), 2);
        assert!(config.params.iter().all(|param| param.depth == 0.0));
    }

    #[test]
    fn invalid_source_parameters_reject_the_config() {
        let mut config = LfoConfig::default();
        config.params[1].rate_hz = 0.0;
        assert!(config.validate().is_err());
    }
}
