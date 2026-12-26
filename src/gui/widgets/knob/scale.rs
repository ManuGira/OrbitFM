use truce::params::ParamRange;

/// Maps a discrete plain-value grid onto uniform knob positions and back.
///
/// Plain values are normalized through the host `ParamRange` once at
/// construction so user edits can snap to the grid while host automation
/// remains continuous off the grid.
#[derive(Debug, Clone, PartialEq)]
pub struct StepScale {
    normalized_steps: Vec<f64>,
}

impl StepScale {
    pub fn new(values: &[f64], range: ParamRange) -> Result<Self, &'static str> {
        if values.len() < 2 {
            return Err("knob needs at least two discrete values");
        }
        if !values.iter().all(|value| value.is_finite())
            || !values.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err("knob values must be finite and strictly increasing");
        }
        let normalized_steps: Vec<f64> =
            values.iter().map(|&value| range.normalize(value)).collect();
        let last = normalized_steps.len() - 1;
        if normalized_steps[0] != 0.0
            || normalized_steps[last] != 1.0
            || values[0] != range.denormalize(0.0)
            || values[values.len() - 1] != range.denormalize(1.0)
            || !values.iter().all(|&plain| {
                (range.denormalize(range.normalize(plain)) - plain).abs()
                    <= 1e-9 * plain.abs().max(1.0)
            })
            || !normalized_steps.windows(2).all(|pair| pair[0] < pair[1])
        {
            return Err("knob values must span the parameter range in normalized order");
        }
        Ok(Self { normalized_steps })
    }

    /// Returns the uniform step-index position in `0..=1` for a host-normalized value.
    pub fn position_of_normalized(&self, normalized: f64) -> f64 {
        let value = normalized.clamp(0.0, 1.0);
        let steps = &self.normalized_steps;
        let index = steps.partition_point(|&step| step < value);
        if index == 0 {
            return 0.0;
        }
        if index == steps.len() {
            return 1.0;
        }
        let fraction = (value - steps[index - 1]) / (steps[index] - steps[index - 1]);
        (index as f64 - 1.0 + fraction) / (steps.len() - 1) as f64
    }

    /// Snaps a position in `0..=1` on the uniform step axis to a host-normalized step.
    pub fn snap_to_normalized(&self, position: f64) -> f64 {
        let last = self.normalized_steps.len() - 1;
        let index = (position.clamp(0.0, 1.0) * last as f64).round() as usize;
        self.normalized_steps[index]
    }

    /// Steps `up` grid steps upward or `down` grid steps downward from a
    /// host-normalized value, matching repeated single-step presses including
    /// endpoint clamping. Simultaneous up and down counts cancel out.
    pub fn step_normalized(&self, normalized: f64, up: usize, down: usize) -> f64 {
        if (up > 0) == (down > 0) {
            return normalized;
        }
        let steps = &self.normalized_steps;
        let index = if up > 0 {
            steps
                .partition_point(|&step| step <= normalized)
                .saturating_add(up - 1)
                .min(steps.len() - 1)
        } else {
            steps
                .partition_point(|&step| step < normalized)
                .saturating_sub(down)
        };
        steps[index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear(min: f64, max: f64) -> ParamRange {
        ParamRange::Linear { min, max }
    }

    #[test]
    fn position_and_snap_map_off_grid_values_between_uniform_indices() {
        let scale = StepScale::new(&[-1.0, -0.8, 0.0, 1.0], linear(-1.0, 1.0)).unwrap();
        let steps = scale.normalized_steps.as_slice();
        assert_eq!(scale.position_of_normalized(steps[0]), 0.0);
        assert_eq!(scale.position_of_normalized(steps[3]), 1.0);
        // -0.4 plain is halfway between -0.8 (index 1) and 0.0 (index 2).
        assert!((scale.position_of_normalized(0.3) - 0.5).abs() < 1e-12);
        assert_eq!(scale.snap_to_normalized(0.36), steps[1]);
        assert_eq!(scale.snap_to_normalized(0.0), 0.0);
        assert_eq!(scale.snap_to_normalized(1.0), 1.0);
        assert_eq!(scale.snap_to_normalized(-5.0), 0.0);
        assert_eq!(scale.snap_to_normalized(5.0), 1.0);
    }

    #[test]
    fn non_uniform_plain_grid_maps_on_grid_values_to_uniform_positions() {
        let scale = StepScale::new(&[0.001, 0.01, 1.0, 10.0], linear(0.001, 10.0)).unwrap();
        let positions: Vec<f64> = [0.001, 0.01, 1.0, 10.0]
            .into_iter()
            .map(|plain| scale.position_of_normalized((plain - 0.001) / 9.999))
            .collect();
        for (position, expected) in positions.iter().zip([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0]) {
            assert!(
                (position - expected).abs() < 1e-12,
                "{position} != {expected}"
            );
        }
        let steps = &scale.normalized_steps;
        assert_eq!(scale.step_normalized(steps[1], 1, 0), steps[2]);
        assert_eq!(scale.step_normalized(steps[1], 0, 1), steps[0]);
        assert_eq!(scale.step_normalized(0.5, 1, 0), steps[3]);
        assert_eq!(scale.step_normalized(0.5, 0, 1), steps[2]);
    }

    #[test]
    fn step_normalized_steps_off_grid_values_and_respects_endpoints_and_cancellation() {
        let scale = StepScale::new(&[-1.0, -0.5, 0.0, 0.5, 1.0], linear(-1.0, 1.0)).unwrap();
        // Normalized 0.3 lies between grid steps 0.25 and 0.5.
        assert_eq!(scale.step_normalized(0.3, 1, 0), 0.5);
        assert_eq!(scale.step_normalized(0.3, 0, 1), 0.25);
        assert_eq!(scale.step_normalized(0.5, 1, 0), 0.75);
        assert_eq!(scale.step_normalized(1.0, 1, 0), 1.0);
        assert_eq!(scale.step_normalized(0.0, 0, 1), 0.0);
        assert_eq!(scale.step_normalized(0.5, 3, 0), 1.0);
        assert_eq!(scale.step_normalized(0.5, 0, 3), 0.0);
        assert_eq!(scale.step_normalized(0.5, 0, 0), 0.5);
        assert_eq!(scale.step_normalized(0.5, 2, 1), 0.5);
    }

    #[test]
    fn keeps_f64_step_values_without_f32_narrowing() {
        let scale = StepScale::new(
            &[-1.0, 0.5, 1.0],
            ParamRange::Skewed {
                min: -1.0,
                max: 1.0,
                factor: 2.0,
            },
        )
        .unwrap();
        let expected = 0.75_f64.powi(2);
        assert_eq!(scale.normalized_steps[1], expected);
        assert_eq!(scale.snap_to_normalized(0.5), expected);
    }

    #[test]
    fn steps_close_together_remain_distinguishable() {
        let scale = StepScale::new(&[-1.0, 0.0, 0.000002, 1.0], linear(-1.0, 1.0)).unwrap();
        let next = scale.step_normalized(scale.snap_to_normalized(0.3333333333), 1, 0);
        assert!(next > 0.5000005, "expected tiny step above 0.5, got {next}");
    }

    #[test]
    fn rejects_invalid_value_tables_without_panicking() {
        assert!(StepScale::new(&[0.0], linear(0.0, 1.0)).is_err());
        assert!(StepScale::new(&[0.0, f64::NAN], linear(0.0, 1.0)).is_err());
        assert!(StepScale::new(&[0.0, 0.5, 0.5], linear(0.0, 1.0)).is_err());
        assert!(StepScale::new(&[0.0, 0.4], linear(0.0, 1.0)).is_err());
        assert!(StepScale::new(&[0.2, 1.0], linear(0.0, 1.0)).is_err());
        assert!(StepScale::new(&[0.0, 0.5, 1.0], linear(0.0, 2.0)).is_err());
    }
}
