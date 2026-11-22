const LUT_MIN_OFFSET: f32 = -64.0;
const LUT_MAX_OFFSET: f32 = 64.0;
const LUT_STEP: f32 = 0.01;
const LUT_SIZE: usize = 12_801;

use std::sync::OnceLock;

fn pitch_frequency_lut() -> &'static [f32; LUT_SIZE] {
    static LUT: OnceLock<[f32; LUT_SIZE]> = OnceLock::new();

    LUT.get_or_init(|| {
        let mut lut = [0.0; LUT_SIZE];
        for (index, value) in lut.iter_mut().enumerate() {
            let offset = LUT_MIN_OFFSET + index as f32 * LUT_STEP;
            *value = 440.0 * 2.0_f32.powf(offset / 12.0);
        }
        lut
    })
}

/// Converts semitone pitch to frequency in Hz, with pitch 69 at 440 Hz.
///
/// Pitch offsets from -64 to 64 semitones are read from a 0.01-semitone LUT.
/// Pitch conversion is capped at 123 semitones; oscillators apply their own
/// sample-rate-dependent frequency limit.
pub fn pitch_to_frequency(pitch: f32) -> f32 {
    let frequency_pitch = pitch.min(123.0);
    let offset = frequency_pitch - 69.0;

    if offset >= LUT_MIN_OFFSET && offset <= LUT_MAX_OFFSET {
        let lut = pitch_frequency_lut();
        let lut_position = (offset - LUT_MIN_OFFSET) / LUT_STEP;
        let lower_index = lut_position.floor() as usize;
        let fraction = lut_position - lut_position.floor();
        let lower = lut[lower_index];

        if fraction == 0.0 || lower_index + 1 >= LUT_SIZE {
            lower
        } else {
            lower + (lut[lower_index + 1] - lower) * fraction
        }
    } else {
        440.0 * 2.0_f32.powf((frequency_pitch - 69.0) / 12.0)
    }
}

#[cfg(test)]
mod tests {
    use super::pitch_to_frequency;

    #[test]
    fn reference_pitch_and_octaves() {
        const TOLERANCE_HZ: f32 = 1e-4;
        for (pitch, expected_hz) in [(69.0, 440.0), (81.0, 880.0), (57.0, 220.0)] {
            assert!((pitch_to_frequency(pitch) - expected_hz).abs() < TOLERANCE_HZ);
        }
    }

    #[test]
    fn fractional_semitones_produce_the_expected_ratio() {
        const RATIO_TOLERANCE: f32 = 1e-6;
        let reference_hz = pitch_to_frequency(69.0);
        let half_semitone_ratio = 1.029_302_2;
        assert!(
            (pitch_to_frequency(69.5) / reference_hz - half_semitone_ratio).abs() < RATIO_TOLERANCE
        );
        assert!(
            (pitch_to_frequency(68.5) / reference_hz - 1.0 / half_semitone_ratio).abs()
                < RATIO_TOLERANCE
        );
    }

    #[test]
    fn frequency_conversion_is_capped_at_123_semitones_and_handles_extremes() {
        assert_eq!(pitch_to_frequency(200.0), pitch_to_frequency(123.0));
        assert_eq!(pitch_to_frequency(-f32::MAX), 0.0);
        assert!(pitch_to_frequency(f32::MAX).is_finite());
    }

    #[test]
    fn lut_values_match_direct_conversion_with_small_error() {
        const TOLERANCE_HZ: f32 = 1e-3;
        for step in 0..=12800 {
            let offset = -64.0 + step as f32 * 0.01;
            let pitch = 69.0 + offset;
            if pitch > 123.0 {
                continue;
            }
            let direct = 440.0 * 2.0_f32.powf(offset / 12.0);
            assert!(
                (pitch_to_frequency(pitch) - direct).abs() < TOLERANCE_HZ,
                "pitch {pitch} exceeded tolerance"
            );
        }
    }
}
