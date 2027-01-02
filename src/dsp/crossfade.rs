//! Small, waveform-agnostic crossfade helpers shared by DSP features.

pub(crate) const XY_BLEND_XF_THRESHOLD: f32 = 0.002;
pub(crate) const XY_BLEND_XF_DURATION_S: f32 = 32.0 / 44_100.0;

/// Returns the nearest sample count for the fixed crossfade duration, bounded to
/// the `u8`-representable range used by the per-voice countdown.
///
/// Invalid or non-positive rates safely select one sample. Very large finite
/// rates saturate at 255 samples.
pub(crate) fn crossfade_length_samples(sample_rate_hz: f32) -> u32 {
    if !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
        return 1;
    }

    (sample_rate_hz * XY_BLEND_XF_DURATION_S)
        .round()
        .clamp(1.0, 255.0) as u32
}

/// Raised-cosine Hann weight for `step` in `1..=total`; the final weight is
/// explicitly one so the last mixed sample is exactly the new signal.
pub(crate) fn hann_weight(step: u32, total: u32) -> f32 {
    debug_assert!(total > 0 && step > 0 && step <= total);
    if step == total {
        return 1.0;
    }
    let t = step as f32 / total as f32;
    0.5 * (1.0 - (core::f32::consts::PI * t).cos())
}

#[cfg(test)]
mod tests {
    use super::{crossfade_length_samples, hann_weight};

    #[test]
    fn crossfade_lengths_scale_and_clamp() {
        assert_eq!(crossfade_length_samples(44_100.0), 32);
        assert_eq!(crossfade_length_samples(48_000.0), 35);
        assert_eq!(crossfade_length_samples(96_000.0), 70);
        assert_eq!(crossfade_length_samples(8_000.0), 6);
        assert_eq!(crossfade_length_samples(1.0), 1);
        assert_eq!(crossfade_length_samples(f32::MIN_POSITIVE), 1);
        assert_eq!(crossfade_length_samples(0.0), 1);
        assert_eq!(crossfade_length_samples(f32::NAN), 1);
        assert_eq!(crossfade_length_samples(f32::INFINITY), 1);
        assert_eq!(crossfade_length_samples(f32::MAX), 255);
    }

    #[test]
    fn hann_weights_are_finite_bounded_monotonic_and_end_exactly() {
        for total in [1, 6, 32, 35, 67, 255] {
            let mut previous = 0.0;
            for step in 1..=total {
                let weight = hann_weight(step, total);
                assert!(weight.is_finite());
                assert!((0.0..=1.0).contains(&weight));
                assert!(weight >= previous, "{weight} < {previous}");
                previous = weight;
            }
            assert_eq!(hann_weight(total, total), 1.0);
        }
    }
}
