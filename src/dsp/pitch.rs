const LUT_MIN_OFFSET: f32 = -64.0;
const LUT_MAX_OFFSET: f32 = 64.0;
const LUT_SIZE: usize = 129;
const FRACTIONAL_SEMITONE_C: f32 = 0.059_454_83; // (ln(2)/12)*2^(0.5/12)

use std::sync::OnceLock;

fn pitch_frequency_lut() -> &'static [f32; LUT_SIZE] {
    static LUT: OnceLock<[f32; LUT_SIZE]> = OnceLock::new();

    LUT.get_or_init(|| {
        let mut lut = [0.0; LUT_SIZE];
        for (index, value) in lut.iter_mut().enumerate() {
            let offset = LUT_MIN_OFFSET + index as f32;
            *value = 440.0 * 2.0_f32.powf(offset / 12.0);
        }
        lut
    })
}

/// Converts semitone pitch to frequency in Hz, with pitch 69 at 440 Hz.
///
/// Integer pitch offsets from -64 to 64 semitones are read from a LUT.
/// Pitch conversion is capped at 123 semitones; oscillators apply their own
/// sample-rate-dependent frequency limit.
pub fn pitch_to_frequency(pitch: f32) -> f32 {
    let frequency_pitch = pitch.min(123.0);
    let offset = frequency_pitch - 69.0;

    if (LUT_MIN_OFFSET..=LUT_MAX_OFFSET).contains(&offset) {
        let lut = pitch_frequency_lut();
        let integer_offset = offset.floor();
        let fractional_semitone = offset - integer_offset;
        let lut_index = (integer_offset - LUT_MIN_OFFSET) as usize;

        lut[lut_index] * (1.0 + fractional_semitone * FRACTIONAL_SEMITONE_C)
    } else {
        440.0 * 2.0_f32.powf((frequency_pitch - 69.0) / 12.0)
    }
}

#[cfg(test)]
mod tests {
    use super::pitch_to_frequency;

    #[test]
    fn lut_size() {
        assert_eq!(
            super::LUT_SIZE,
            (super::LUT_MAX_OFFSET - super::LUT_MIN_OFFSET) as usize + 1
        );
    }

    #[test]
    fn fractional_semitone_constant() {
        let expected: f32 = (std::f32::consts::LN_2 / 12.0) * 2.0_f32.powf(0.5 / 12.0);
        assert!((super::FRACTIONAL_SEMITONE_C - expected).abs() < 1e-12);
    }

    #[test]
    fn reference_pitch_and_octaves() {
        const TOLERANCE_HZ: f32 = 1e-4;
        for (pitch, expected_hz) in [(69.0, 440.0), (81.0, 880.0), (57.0, 220.0)] {
            assert!((pitch_to_frequency(pitch) - expected_hz).abs() < TOLERANCE_HZ);
        }
    }

    #[test]
    fn fractional_semitones_produce_the_expected_ratio() {
        let ratio_tolerance: f32 = 2.0_f32.powf(0.01 / 12.0);
        let reference_hz = pitch_to_frequency(69.0);
        let half_semitone_ratio = 1.029_302_2;
        assert!(
            (pitch_to_frequency(69.5) / reference_hz - half_semitone_ratio).abs() < ratio_tolerance
        );
        assert!(
            (pitch_to_frequency(68.5) / reference_hz - 1.0 / half_semitone_ratio).abs()
                < ratio_tolerance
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
        let ratio_tolerance: f32 = 2.0_f32.powf(0.01 / 12.0);
        let mut maximum_ratio_error = 0.0_f32;

        for step in 0..=12_800 {
            let offset = -64.0 + step as f32 * 0.01;
            let pitch = 69.0 + offset;
            if pitch > 123.0 {
                continue;
            }

            let direct = 440.0 * 2.0_f32.powf(offset / 12.0);
            let approximated = pitch_to_frequency(pitch);
            let ratio_error = (approximated / direct).max(direct / approximated);
            maximum_ratio_error = maximum_ratio_error.max(ratio_error);
        }

        assert!(
            maximum_ratio_error < ratio_tolerance,
            "maximum ratio error was {maximum_ratio_error}"
        );
    }
}
