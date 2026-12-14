//! Interpretation of normalized operator-control slots.

use crate::spiral::{SPIRAL_CENTER_PITCH, SPIRAL_MAX_RADIUS, SpiralPoint, point_to_pitch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoordinateMode {
    TuneOctave,
    Xy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedCoordinates {
    pub pitch: f32,
    pub octave_up: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoordinateError {
    InvalidSlot { slot: usize },
    NonFiniteModulation { slot: usize },
    NonFiniteReference,
    NonFiniteResult,
}

impl CoordinateMode {
    /// Converts the two normalized slot positions and their summed normalized
    /// modulation to physical coordinates. Modulation is not clipped to the
    /// base knob range; one unit changes a coordinate by its full span.
    pub fn slot_values(
        self,
        positions: [f32; 2],
        modulation: [f32; 2],
    ) -> Result<[f32; 2], CoordinateError> {
        let mut values = [0.0; 2];
        for index in 0..2 {
            if !positions[index].is_finite() || !(0.0..=1.0).contains(&positions[index]) {
                return Err(CoordinateError::InvalidSlot { slot: index });
            }
            if !modulation[index].is_finite() {
                return Err(CoordinateError::NonFiniteModulation { slot: index });
            }
            let position = f64::from(positions[index]) + f64::from(modulation[index]);
            let (minimum, span) = match (self, index) {
                (Self::TuneOctave, 0) => (-64.0, 128.0),
                (Self::TuneOctave, _) => (0.0, 1.0),
                (Self::Xy, _) => (
                    -f64::from(SPIRAL_MAX_RADIUS),
                    2.0 * f64::from(SPIRAL_MAX_RADIUS),
                ),
            };
            values[index] = (minimum + position * span) as f32;
            if !values[index].is_finite() {
                return Err(CoordinateError::NonFiniteResult);
            }
        }
        Ok(values)
    }

    /// Resolves modulated slots relative to an already-resolved reference.
    /// X/Y are interpreted on the virtual spiral centered at
    /// `SPIRAL_CENTER_PITCH`; no display-range or disk clamp is applied.
    pub fn resolve(
        self,
        positions: [f32; 2],
        modulation: [f32; 2],
        reference_pitch: f32,
    ) -> Result<ResolvedCoordinates, CoordinateError> {
        if !reference_pitch.is_finite() {
            return Err(CoordinateError::NonFiniteReference);
        }
        let [first, second] = self.slot_values(positions, modulation)?;
        let (offset, octave_up) = match self {
            Self::TuneOctave => (first, second.clamp(0.0, 1.0)),
            Self::Xy => {
                let (virtual_pitch, octave_up) = point_to_pitch(SpiralPoint {
                    x: first,
                    y: second,
                })
                .ok_or(CoordinateError::NonFiniteResult)?;
                (virtual_pitch - SPIRAL_CENTER_PITCH, octave_up)
            }
        };
        let pitch = reference_pitch + offset;
        if !pitch.is_finite() {
            return Err(CoordinateError::NonFiniteResult);
        }
        Ok(ResolvedCoordinates { pitch, octave_up })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spiral::{DISPLAY_PITCH_MAX, pitch_to_point};

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }

    #[test]
    fn normalized_slots_are_interpreted_in_active_mode_and_use_full_spans() {
        let slots = [0.75, 0.25];
        assert_eq!(
            CoordinateMode::TuneOctave.slot_values(slots, [0.0; 2]),
            Ok([32.0, 0.25])
        );
        assert_eq!(
            CoordinateMode::Xy.slot_values(slots, [0.0; 2]),
            Ok([SPIRAL_MAX_RADIUS / 2.0, -SPIRAL_MAX_RADIUS / 2.0])
        );
        assert_eq!(
            CoordinateMode::TuneOctave.slot_values(slots, [1.0, -1.0]),
            Ok([160.0, -0.75])
        );
        assert_eq!(
            CoordinateMode::Xy.slot_values(slots, [1.0, -1.0]),
            Ok([SPIRAL_MAX_RADIUS * 2.5, -SPIRAL_MAX_RADIUS * 2.5])
        );

        let normalized_x = (100.0 + 123.0) / 246.0;
        let tune = CoordinateMode::TuneOctave
            .slot_values([normalized_x, 0.0], [0.0; 2])
            .unwrap()[0];
        near(tune, 64.0 * 100.0 / 123.0);
    }

    #[test]
    fn resolves_relative_to_each_reference_without_clamping_pitch() {
        let center = CoordinateMode::Xy
            .resolve([0.5, 0.5], [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        assert_eq!(
            center,
            ResolvedCoordinates {
                pitch: SPIRAL_CENTER_PITCH,
                octave_up: 0.0
            }
        );

        let point = pitch_to_point(69.0, 0.5).unwrap();
        let slots = [
            (point.x / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
            (point.y / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
        ];
        let absolute = CoordinateMode::Xy
            .resolve(slots, [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        let relative = CoordinateMode::Xy.resolve(slots, [0.0; 2], 60.0).unwrap();
        near(absolute.pitch, 69.0);
        near(absolute.octave_up, 0.5);
        near(relative.pitch, 60.0 + 69.0 - SPIRAL_CENTER_PITCH);
        near(relative.octave_up, absolute.octave_up);

        let corner = CoordinateMode::Xy
            .resolve([1.0, 1.0], [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        assert!(corner.pitch > DISPLAY_PITCH_MAX);
        assert!((0.0..=1.0).contains(&corner.octave_up));

        let outside_square = CoordinateMode::Xy
            .resolve([0.5, 0.5], [1.0, 0.0], SPIRAL_CENTER_PITCH)
            .unwrap();
        let (expected, _) = point_to_pitch(SpiralPoint {
            x: 2.0 * SPIRAL_MAX_RADIUS,
            y: 0.0,
        })
        .unwrap();
        near(outside_square.pitch, expected);
    }

    #[test]
    fn octave_clamps_after_modulation_and_tuning_can_go_below_center() {
        let below = CoordinateMode::TuneOctave
            .resolve([0.0, 0.5], [0.0, 1.0], SPIRAL_CENTER_PITCH)
            .unwrap();
        assert_eq!(below.pitch, -128.0);
        assert_eq!(below.octave_up, 1.0);
        assert_eq!(
            CoordinateMode::TuneOctave
                .resolve([0.5, 0.5], [0.0, -1.0], 60.0)
                .unwrap()
                .octave_up,
            0.0
        );
    }

    #[test]
    fn xy_resolves_a_seam_to_the_next_pitch_and_zero_blend() {
        let point = pitch_to_point(69.0, 1.0).unwrap();
        let slots = [
            (point.x / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
            (point.y / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
        ];
        let resolved = CoordinateMode::Xy
            .resolve(slots, [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        near(resolved.pitch, 81.0);
        assert!(resolved.octave_up < 1e-5);
    }

    #[test]
    fn invalid_inputs_and_overflow_are_reported() {
        assert_eq!(
            CoordinateMode::Xy.resolve([f32::NAN, 0.5], [0.0; 2], 60.0),
            Err(CoordinateError::InvalidSlot { slot: 0 })
        );
        assert_eq!(
            CoordinateMode::Xy.resolve([0.5, 1.01], [0.0; 2], 60.0),
            Err(CoordinateError::InvalidSlot { slot: 1 })
        );
        assert_eq!(
            CoordinateMode::Xy.resolve([0.5; 2], [0.0, f32::INFINITY], 60.0),
            Err(CoordinateError::NonFiniteModulation { slot: 1 })
        );
        assert_eq!(
            CoordinateMode::Xy.resolve([0.5; 2], [0.0; 2], f32::NAN),
            Err(CoordinateError::NonFiniteReference)
        );
        assert_eq!(
            CoordinateMode::Xy.resolve([0.5; 2], [f32::MAX, 0.0], 60.0),
            Err(CoordinateError::NonFiniteResult)
        );
        assert_eq!(
            CoordinateMode::TuneOctave.resolve([0.5; 2], [1e36, 0.0], f32::MAX),
            Err(CoordinateError::NonFiniteResult)
        );
    }
}
