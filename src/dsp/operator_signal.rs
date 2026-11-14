pub fn shape_signal(raw_signal: f32, shaping_amplitude: f32) -> f32 {
    raw_signal * shaping_amplitude
}

pub fn carrier_signal(base_signal: f32, carrier_amplitude: f32) -> f32 {
    base_signal * carrier_amplitude
}

pub fn sum_carriers(carrier_signals: &[f32]) -> f32 {
    carrier_signals.iter().copied().sum()
}

#[cfg(test)]
mod tests {
    use super::{carrier_signal, shape_signal, sum_carriers};

    #[test]
    fn neutral_shaping_preserves_the_raw_signal() {
        let raw_signal = -0.375;
        assert_eq!(shape_signal(raw_signal, 1.0), raw_signal);
    }

    #[test]
    fn carrier_amplitude_scales_mutes_and_preserves_the_base_signal() {
        let base_signal = -0.75;
        assert_eq!(carrier_signal(base_signal, 0.0), 0.0);
        assert_eq!(carrier_signal(base_signal, 1.0), base_signal);
        assert_eq!(carrier_signal(base_signal, 0.25), -0.1875);
    }

    #[test]
    fn carrier_mixer_sums_all_operator_signals() {
        assert_eq!(sum_carriers(&[0.25, -0.5, 0.75, 0.125]), 0.625);
    }
}
