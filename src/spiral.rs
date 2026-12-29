//! Shared spiral coordinates in semitone units.

pub const SPIRAL_CENTER_PITCH: f32 = -64.0;
pub const SPIRAL_TURN_PITCH: f32 = 12.0;
pub const DISPLAY_PITCH_MAX: f32 = 190.0;
pub const SPIRAL_MAX_RADIUS: f32 = DISPLAY_PITCH_MAX - SPIRAL_CENTER_PITCH + SPIRAL_TURN_PITCH;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralPoint {
    pub x: f32,
    pub y: f32,
}

/// Maps a pitch and octave blend to a point when its radius is nonnegative.
#[inline]
pub fn pitch_to_point(pitch: f32, octave_up: f32) -> Option<SpiralPoint> {
    if !pitch.is_finite() || !octave_up.is_finite() || !(0.0..=1.0).contains(&octave_up) {
        return None;
    }
    let pitch = f64::from(pitch);
    let radius = pitch - f64::from(SPIRAL_CENTER_PITCH)
        + f64::from(octave_up) * f64::from(SPIRAL_TURN_PITCH);
    if radius < 0.0 {
        return None;
    }
    let angle =
        std::f64::consts::FRAC_PI_2 - pitch * std::f64::consts::TAU / f64::from(SPIRAL_TURN_PITCH);
    let point = SpiralPoint {
        x: (radius * angle.cos()) as f32,
        y: (radius * angle.sin()) as f32,
    };
    (point.x.is_finite() && point.y.is_finite()).then_some(point)
}

/// Resolves a point to the lower-pitch turn and its octave blend.
///
/// The origin is the center pitch with zero blend. At a turn seam, zero
/// blend is chosen over the coincident preceding turn's blend of one.
#[inline]
pub fn point_to_pitch(point: SpiralPoint) -> Option<(f32, f32)> {
    if !point.x.is_finite() || !point.y.is_finite() {
        return None;
    }
    let x = f64::from(point.x);
    let y = f64::from(point.y);
    let radius = x.hypot(y);
    if radius == 0.0 {
        return Some((SPIRAL_CENTER_PITCH, 0.0));
    }
    let turn = f64::from(SPIRAL_TURN_PITCH);
    let residue = ((std::f64::consts::FRAC_PI_2 - y.atan2(x)) * turn / std::f64::consts::TAU)
        .rem_euclid(turn);
    let upper_pitch = f64::from(SPIRAL_CENTER_PITCH) + radius;
    let turns = (upper_pitch - residue) / turn;
    // Account for f32 coordinate rounding at a seam, without moving visibly
    // distinct positions onto the seam.
    let nearest = turns.round();
    let seam_tolerance = 2.0 * f64::from(f32::EPSILON) * (radius + turn);
    let turns = if (turns - nearest).abs() * turn <= seam_tolerance {
        nearest
    } else {
        turns.floor()
    };
    let pitch = residue + turns * turn;
    let blend = ((upper_pitch - pitch) / turn).clamp(0.0, 1.0);
    let result = (pitch as f32, blend as f32);
    (result.0.is_finite() && result.1.is_finite()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_and_invalid_inputs_are_explicit() {
        assert_eq!(
            point_to_pitch(SpiralPoint { x: 0.0, y: 0.0 }),
            Some((SPIRAL_CENTER_PITCH, 0.0))
        );
        assert!(
            point_to_pitch(SpiralPoint {
                x: f32::NAN,
                y: 0.0
            })
            .is_none()
        );
        assert!(pitch_to_point(f32::INFINITY, 0.0).is_none());
        assert!(pitch_to_point(0.0, 1.01).is_none());
    }

    #[test]
    fn round_trips_points_and_selects_zero_at_seams() {
        for (pitch, blend) in [(-70.0, 0.75), (0.0, 0.25), (69.0, 0.5), (250.0, 0.4)] {
            let point = pitch_to_point(pitch, blend).unwrap();
            let (recovered_pitch, recovered_blend) = point_to_pitch(point).unwrap();
            assert!((recovered_pitch - pitch).abs() < 1e-4);
            assert!((recovered_blend - blend).abs() < 1e-4);
        }
        for pitch in [-64.0, 0.0, 69.0, 190.0, 250.0] {
            let point = pitch_to_point(pitch, 1.0).unwrap();
            let (recovered_pitch, blend) = point_to_pitch(point).unwrap();
            assert!((recovered_pitch - pitch - 12.0).abs() < 1e-4);
            assert!(blend < 1e-5);
        }
    }

    #[test]
    fn coincident_seam_representations_have_different_frequencies() {
        let point = pitch_to_point(69.0, 1.0).unwrap();
        let (pitch, blend) = point_to_pitch(point).unwrap();
        assert!((pitch - 81.0).abs() < 1e-4);
        assert!(blend < 1e-5);
        let low = crate::dsp::pitch::pitch_to_frequency(69.0);
        let high = crate::dsp::pitch::pitch_to_frequency(pitch);
        assert!((high - 2.0 * low).abs() < 0.01);
    }

    #[test]
    fn square_corners_are_not_clamped_to_display_radius() {
        for x in [-266.0, 266.0] {
            for y in [-266.0, 266.0] {
                let point = SpiralPoint { x, y };
                let (pitch, blend) = point_to_pitch(point).unwrap();
                assert!(pitch > 190.0);
                let recovered = pitch_to_point(pitch, blend).unwrap();
                assert!((recovered.x - x).abs() < 1e-3);
                assert!((recovered.y - y).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn seams_across_the_coordinate_square_choose_zero_blend() {
        for step in 0..=30_000 {
            let pitch = SPIRAL_CENTER_PITCH + step as f32 * 0.01;
            let point = pitch_to_point(pitch, 0.0).unwrap();
            let (recovered_pitch, blend) = point_to_pitch(point).unwrap();
            assert!(
                (recovered_pitch - pitch).abs() < 1e-3 && blend < 1e-4,
                "pitch {pitch}: recovered {recovered_pitch} with blend {blend}"
            );
        }
    }
}
