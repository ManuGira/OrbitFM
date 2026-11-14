/// Rate and depth for one sine-wave amplitude LFO.
///
/// The returned value is a unipolar gain in `1-depth..=1`; depth zero is
/// neutral unity. A voice owns the playback state, so one output can be reused
/// by multiple destinations without advancing the source more than once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoParam {
    /// Oscillation rate in hertz, 0.01..=20.
    pub rate_hz: f32,
    /// Modulation depth, 0..=1.
    pub depth: f32,
}

impl Default for LfoParam {
    fn default() -> Self {
        Self {
            rate_hz: 1.0,
            depth: 0.0,
        }
    }
}

impl LfoParam {
    pub fn validate(&self) -> Result<(), LfoParamError> {
        for (name, value) in [("rate_hz", self.rate_hz), ("depth", self.depth)] {
            if !value.is_finite() {
                return Err(LfoParamError::NonFinite { param: name });
            }
        }
        if !(0.01..=20.0).contains(&self.rate_hz) {
            return Err(LfoParamError::OutOfRange { param: "rate_hz" });
        }
        if !(0.0..=1.0).contains(&self.depth) {
            return Err(LfoParamError::OutOfRange { param: "depth" });
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LfoParamError {
    NonFinite { param: &'static str },
    OutOfRange { param: &'static str },
}

/// Playback state for one LFO in one voice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LfoState {
    phase: f32,
}

impl LfoState {
    /// Return the current gain, then advance the phase by one sample.
    pub fn next_sample(&mut self, param: &LfoParam, sample_rate_hz: f32) -> f32 {
        let output = 1.0 - param.depth * (1.0 - self.phase.cos()) * 0.5;
        let sample_rate_hz = sample_rate_hz.max(1.0);
        let phase_step = std::f32::consts::TAU * param.rate_hz / sample_rate_hz;
        self.phase = (self.phase + phase_step).rem_euclid(std::f32::consts::TAU);
        output
    }

    /// Reset phase for note-on, voice stealing, or engine reset.
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::{LfoParam, LfoParamError, LfoState};

    #[test]
    fn defaults_to_neutral_unity_gain() {
        let mut state = LfoState::default();
        let param = LfoParam::default();

        assert_eq!(param.rate_hz, 1.0);
        assert_eq!(param.depth, 0.0);
        for _ in 0..16 {
            assert_eq!(state.next_sample(&param, 48_000.0), 1.0);
        }
    }

    #[test]
    fn sine_gain_tracks_rate_and_depth() {
        let param = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        let mut state = LfoState::default();

        let output = (0..5)
            .map(|_| state.next_sample(&param, 4.0))
            .collect::<Vec<_>>();

        assert!((output[0] - 1.0).abs() < 1e-6);
        assert!((output[1] - 0.5).abs() < 1e-6);
        assert!(output[2].abs() < 1e-6);
        assert!((output[3] - 0.5).abs() < 1e-6);
        assert!((output[4] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn phase_is_preserved_when_sample_rate_changes() {
        let param = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        let mut state = LfoState::default();

        assert_eq!(state.next_sample(&param, 4.0), 1.0);
        assert!((state.next_sample(&param, 8.0) - 0.5).abs() < 1e-6);
        assert!((state.next_sample(&param, 8.0) - (0.5 - 2.0_f32.sqrt() * 0.25)).abs() < 1e-6);
    }

    #[test]
    fn rate_changes_preserve_the_current_phase() {
        let mut param = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        let mut state = LfoState::default();

        assert_eq!(state.next_sample(&param, 8.0), 1.0);
        param.rate_hz = 2.0;
        assert!((state.next_sample(&param, 8.0) - (1.0 + 2.0_f32.sqrt() * 0.5) * 0.5).abs() < 1e-6);
    }

    #[test]
    fn reset_restarts_the_waveform_phase() {
        let param = LfoParam {
            rate_hz: 5.0,
            depth: 0.75,
        };
        let mut state = LfoState::default();
        state.next_sample(&param, 48_000.0);
        state.reset();

        assert_eq!(state.next_sample(&param, 48_000.0), 1.0);
    }

    #[test]
    fn validates_rate_and_depth_boundaries() {
        for rate_hz in [0.01, 20.0] {
            assert!(
                LfoParam {
                    rate_hz,
                    depth: 0.0
                }
                .validate()
                .is_ok()
            );
        }
        for depth in [0.0, 1.0] {
            assert!(
                LfoParam {
                    rate_hz: 1.0,
                    depth
                }
                .validate()
                .is_ok()
            );
        }

        for (rate_hz, depth, param) in [
            (-0.1, 0.0, "rate_hz"),
            (20.1, 0.0, "rate_hz"),
            (1.0, -0.1, "depth"),
            (1.0, 1.1, "depth"),
            (f32::NAN, 0.0, "rate_hz"),
            (1.0, f32::INFINITY, "depth"),
        ] {
            let error = LfoParam { rate_hz, depth }.validate();
            if rate_hz.is_finite() && depth.is_finite() {
                assert_eq!(error, Err(LfoParamError::OutOfRange { param }));
            } else {
                assert_eq!(error, Err(LfoParamError::NonFinite { param }));
            }
        }
    }

    #[test]
    fn output_is_finite_and_stays_within_depth_bounds() {
        let param = LfoParam {
            rate_hz: 20.0,
            depth: 0.6,
        };
        let mut state = LfoState::default();

        for _ in 0..100_000 {
            let output = state.next_sample(&param, 44_100.0);
            assert!(output.is_finite());
            assert!((0.4 - 1e-6..=1.0 + 1e-6).contains(&output));
        }
    }
}
