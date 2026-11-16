/// Converts semitone pitch to frequency in Hz, with pitch 69 at 440 Hz.
///
/// Pitch conversion is capped at 123 semitones; oscillators apply their own
/// sample-rate-dependent frequency limit.
pub fn pitch_to_frequency(pitch: f32) -> f32 {
    let frequency_pitch = pitch.min(123.0);
    440.0 * 2.0_f32.powf((frequency_pitch - 69.0) / 12.0)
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
}
