pub fn carrier_signal(raw_signal: f32, carrier_level: f32) -> f32 {
    raw_signal * carrier_level
}

pub fn sum_carriers(carrier_signals: &[f32]) -> f32 {
    carrier_signals.iter().copied().sum()
}

#[cfg(test)]
mod tests {
    use super::{carrier_signal, sum_carriers};

    #[test]
    fn carrier_level_scales_mutes_and_inverts_the_raw_signal() {
        let raw_signal = -0.75;
        assert_eq!(carrier_signal(raw_signal, 0.0), 0.0);
        assert_eq!(carrier_signal(raw_signal, 1.0), raw_signal);
        assert_eq!(carrier_signal(raw_signal, -2.0), 1.5);
    }

    #[test]
    fn carrier_mixer_sums_all_operator_signals() {
        assert_eq!(sum_carriers(&[0.25, -0.5, 0.75, 0.125]), 0.625);
    }
}
