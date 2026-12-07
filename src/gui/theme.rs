pub(super) const MATRIX_KNOB_ACTIVE: egui::Color32 = egui::Color32::WHITE;

pub(super) const ENVELOPE_COLORS: [egui::Color32; 4] = [
    egui::Color32::from_rgb(0, 206, 125),
    egui::Color32::from_rgb(89, 161, 190),
    egui::Color32::from_rgb(177, 206, 255),
    egui::Color32::from_rgb(216, 206, 190),
];

pub(super) const OPERATOR_COLORS: [egui::Color32; 4] = [
    egui::Color32::from_rgb(255, 84, 75),
    egui::Color32::from_rgb(232, 207, 42),
    egui::Color32::from_rgb(102, 207, 91),
    egui::Color32::from_rgb(42, 226, 223),
];

#[cfg(test)]
mod tests {
    use super::{ENVELOPE_COLORS, OPERATOR_COLORS};

    #[test]
    fn operator_and_envelope_colors_match_the_requested_palette() {
        assert_eq!(
            OPERATOR_COLORS,
            [
                egui::Color32::from_rgb(0xff, 0x54, 0x4b),
                egui::Color32::from_rgb(0xe8, 0xcf, 0x2a),
                egui::Color32::from_rgb(0x66, 0xcf, 0x5b),
                egui::Color32::from_rgb(0x2a, 0xe2, 0xdf),
            ]
        );
        assert_eq!(
            ENVELOPE_COLORS,
            [
                egui::Color32::from_rgb(0x00, 0xce, 0x7d),
                egui::Color32::from_rgb(0x59, 0xa1, 0xbe),
                egui::Color32::from_rgb(0xb1, 0xce, 0xff),
                egui::Color32::from_rgb(0xd8, 0xce, 0xbe),
            ]
        );
    }
}
