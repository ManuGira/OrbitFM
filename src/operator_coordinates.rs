//! Interpretation of normalized operator-control slots.

use crate::spiral::{SPIRAL_MAX_RADIUS, SpiralPoint, pitch_to_point, point_to_pitch};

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
    InvalidSlot {
        slot: usize,
    },
    NonFiniteModulation {
        slot: usize,
    },
    NonFiniteReference,
    /// The reference pitch is below the spiral center, so it has no spiral
    /// point with octave blend 0 from which X/Y can be measured.
    UnmappableReference,
    NonFiniteResult,
}

impl CoordinateMode {
    /// Converts the two normalized slot positions to physical coordinates and
    /// adds the summed modulation, which is already in destination units
    /// (semitones for Tune and X/Y, blend units for Octave). Modulation is not
    /// clipped to the base knob range.
    #[inline]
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
            let position = f64::from(positions[index]);
            let (minimum, span) = match (self, index) {
                (Self::TuneOctave, 0) => (-64.0, 128.0),
                (Self::TuneOctave, _) => (0.0, 1.0),
                (Self::Xy, _) => (
                    -f64::from(SPIRAL_MAX_RADIUS),
                    2.0 * f64::from(SPIRAL_MAX_RADIUS),
                ),
            };
            values[index] = (minimum + position * span + f64::from(modulation[index])) as f32;
            if !values[index].is_finite() {
                return Err(CoordinateError::NonFiniteResult);
            }
        }
        Ok(values)
    }

    /// Resolves modulated slots relative to an already-resolved reference.
    ///
    /// In X/Y mode the reference pitch is mapped to a spiral point with
    /// octave blend 0, the modulated X/Y values are added to that point in
    /// spiral space, and the sum is inverse-mapped to pitch and blend. X=Y=0
    /// therefore resolves to the reference. A reference below the spiral
    /// center (negative radius at blend 0) has no spiral point and is
    /// rejected with `UnmappableReference`. No display-range or disk clamp
    /// is applied.
    #[inline]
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
        let (pitch, octave_up) = match self {
            Self::TuneOctave => (reference_pitch + first, second.clamp(0.0, 1.0)),
            Self::Xy => {
                let reference = pitch_to_point(reference_pitch, 0.0)
                    .ok_or(CoordinateError::UnmappableReference)?;
                point_to_pitch(SpiralPoint {
                    x: (f64::from(reference.x) + f64::from(first)) as f32,
                    y: (f64::from(reference.y) + f64::from(second)) as f32,
                })
                .ok_or(CoordinateError::NonFiniteResult)?
            }
        };
        if !pitch.is_finite() {
            return Err(CoordinateError::NonFiniteResult);
        }
        Ok(ResolvedCoordinates { pitch, octave_up })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spiral::{DISPLAY_PITCH_MAX, SPIRAL_CENTER_PITCH};

    fn near(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }

    fn slot(value: f32) -> f32 {
        0.5 + value / (2.0 * SPIRAL_MAX_RADIUS)
    }

    /// Resolves X/Y offsets and returns the resulting spiral point.
    fn moved_point(reference: f32, x: f32, y: f32) -> SpiralPoint {
        let resolved = CoordinateMode::Xy
            .resolve([slot(x), slot(y)], [0.0; 2], reference)
            .unwrap();
        pitch_to_point(resolved.pitch, resolved.octave_up).unwrap()
    }

    fn assert_point(actual: SpiralPoint, x: f32, y: f32) {
        assert!(
            (actual.x - x).abs() < 1e-3 && (actual.y - y).abs() < 1e-3,
            "({}, {}) != ({x}, {y})",
            actual.x,
            actual.y
        );
    }

    #[test]
    fn slots_use_full_spans_and_modulation_is_added_in_destination_units() {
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
            Ok([33.0, -0.75])
        );
        assert_eq!(
            CoordinateMode::Xy.slot_values(slots, [10.0, -20.0]),
            Ok([
                SPIRAL_MAX_RADIUS / 2.0 + 10.0,
                -SPIRAL_MAX_RADIUS / 2.0 - 20.0
            ])
        );

        let normalized_x = (100.0 + 123.0) / 246.0;
        let tune = CoordinateMode::TuneOctave
            .slot_values([normalized_x, 0.0], [0.0; 2])
            .unwrap()[0];
        near(tune, 64.0 * 100.0 / 123.0);
    }

    #[test]
    fn zero_xy_starts_at_the_reference_with_zero_blend() {
        for reference in [-64.0, -10.5, 0.0, 60.0, 69.0, 69.25, 127.0, 200.0] {
            let resolved = CoordinateMode::Xy
                .resolve([0.5, 0.5], [0.0; 2], reference)
                .unwrap();
            near(resolved.pitch, reference);
            assert!(resolved.octave_up < 1e-4, "reference {reference}");
        }
    }

    #[test]
    fn horizontal_and_vertical_moves_follow_the_reference_point() {
        let origin = pitch_to_point(69.0, 0.0).unwrap();
        assert_point(origin, -133.0, 0.0);
        assert_point(moved_point(69.0, 10.0, 0.0), -123.0, 0.0);
        assert_point(moved_point(69.0, -10.0, 0.0), -143.0, 0.0);
        assert_point(moved_point(69.0, 0.0, 10.0), -133.0, 10.0);
        assert_point(moved_point(69.0, 0.0, -10.0), -133.0, -10.0);
        let reference = pitch_to_point(60.0, 0.0).unwrap();
        assert_point(
            moved_point(60.0, 7.0, -3.0),
            reference.x + 7.0,
            reference.y - 3.0,
        );

        // X=10 from MIDI 69 lands at radius 123, a different pitch and blend.
        let resolved = CoordinateMode::Xy
            .resolve([slot(10.0), 0.5], [0.0; 2], 69.0)
            .unwrap();
        near(resolved.pitch, 57.0);
        near(resolved.octave_up, 1.0 / 6.0);
    }

    #[test]
    fn modulation_adds_in_spiral_space_in_destination_units() {
        let modulated = CoordinateMode::Xy
            .resolve([0.5, 0.5], [10.0, -20.0], 69.0)
            .unwrap();
        let point = pitch_to_point(modulated.pitch, modulated.octave_up).unwrap();
        assert_point(point, -123.0, -20.0);

        let base_plus_modulation = CoordinateMode::Xy
            .resolve([slot(4.0), 0.5], [6.0, 0.0], 69.0)
            .unwrap();
        let direct = CoordinateMode::Xy
            .resolve([slot(10.0), 0.5], [0.0; 2], 69.0)
            .unwrap();
        near(base_plus_modulation.pitch, direct.pitch);
        near(base_plus_modulation.octave_up, direct.octave_up);
    }

    #[test]
    fn center_reference_is_absolute_and_other_references_are_relative() {
        let point = pitch_to_point(69.0, 0.5).unwrap();
        let slots = [
            (point.x / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
            (point.y / SPIRAL_MAX_RADIUS + 1.0) / 2.0,
        ];
        let absolute = CoordinateMode::Xy
            .resolve(slots, [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        near(absolute.pitch, 69.0);
        near(absolute.octave_up, 0.5);

        let relative = CoordinateMode::Xy.resolve(slots, [0.0; 2], 60.0).unwrap();
        let reference = pitch_to_point(60.0, 0.0).unwrap();
        assert_point(
            pitch_to_point(relative.pitch, relative.octave_up).unwrap(),
            reference.x + point.x,
            reference.y + point.y,
        );
    }

    #[test]
    fn results_are_not_clamped_to_the_display_range_or_disk() {
        let corner = CoordinateMode::Xy
            .resolve([1.0, 1.0], [0.0; 2], SPIRAL_CENTER_PITCH)
            .unwrap();
        assert!(corner.pitch > DISPLAY_PITCH_MAX);
        assert!((0.0..=1.0).contains(&corner.octave_up));

        let outside_square = CoordinateMode::Xy
            .resolve(
                [0.5, 0.5],
                [2.0 * SPIRAL_MAX_RADIUS, 0.0],
                SPIRAL_CENTER_PITCH,
            )
            .unwrap();
        let (expected, _) = point_to_pitch(SpiralPoint {
            x: 2.0 * SPIRAL_MAX_RADIUS,
            y: 0.0,
        })
        .unwrap();
        near(outside_square.pitch, expected);
    }

    #[test]
    fn references_below_the_spiral_center_are_unmappable() {
        assert!(
            CoordinateMode::Xy
                .resolve([0.5; 2], [0.0; 2], SPIRAL_CENTER_PITCH)
                .is_ok()
        );
        for reference in [-64.01, -100.0, f32::MIN] {
            assert_eq!(
                CoordinateMode::Xy.resolve([0.5; 2], [0.0; 2], reference),
                Err(CoordinateError::UnmappableReference)
            );
        }
        // Tune/Octave needs no spiral point, so it still accepts them.
        assert!(
            CoordinateMode::TuneOctave
                .resolve([0.5; 2], [0.0; 2], -100.0)
                .is_ok()
        );
    }

    #[test]
    fn zero_xy_on_a_seam_keeps_the_reference_turn() {
        // Pitch 57 at blend 0 is the same point as pitch 45 at blend 1.
        let resolved = CoordinateMode::Xy
            .resolve([0.5; 2], [0.0; 2], 57.0)
            .unwrap();
        near(resolved.pitch, 57.0);
        assert!(resolved.octave_up < 1e-4);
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
            CoordinateMode::Xy.resolve([0.5; 2], [f32::MAX, f32::MAX], 60.0),
            Err(CoordinateError::NonFiniteResult)
        );
        assert_eq!(
            CoordinateMode::TuneOctave.resolve([0.5; 2], [1e36, 0.0], f32::MAX),
            Err(CoordinateError::NonFiniteResult)
        );
    }
}
