use std::time::Duration;

use super::theme;
use crate::visualization::{SCOPE_CHANNELS, SCOPE_MASTER_CHANNEL, ScopeBuffer};

const DISPLAY_SAMPLES: usize = 1024;
const SEARCH_SAMPLES: usize = 2048;
const REPAINT_INTERVAL: Duration = Duration::from_millis(33);
const SOURCE_LABELS: [&str; SCOPE_CHANNELS] = ["Op 0", "Op 1", "Op 2", "Op 3", "Master out"];

/// Returns the start of the window to draw: the last rising zero crossing that
/// leaves a full window after it, or the newest window if there is none.
fn trigger_start(samples: &[f32], window: usize) -> usize {
    let newest = samples.len().saturating_sub(window);
    (1..=newest)
        .rev()
        .find(|&index| samples[index - 1] < 0.0 && samples[index] >= 0.0)
        .unwrap_or(newest)
}

pub(super) fn show(ui: &mut egui::Ui, scope: &ScopeBuffer) {
    let id = egui::Id::new("orbitfm.scope.source");
    let mut source = ui
        .ctx()
        .data_mut(|data| data.get_temp::<usize>(id))
        .unwrap_or(SCOPE_MASTER_CHANNEL)
        .min(SCOPE_MASTER_CHANNEL);

    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Oscilloscope").heading());
            egui::ComboBox::from_id_salt("orbitfm.scope.combo")
                .selected_text(SOURCE_LABELS[source])
                .show_ui(ui, |ui| {
                    for (index, label) in SOURCE_LABELS.iter().enumerate() {
                        ui.selectable_value(&mut source, index, *label);
                    }
                });
        });
        ui.ctx().data_mut(|data| data.insert_temp(id, source));

        let mut samples = [0.0_f32; SEARCH_SAMPLES];
        scope.read_recent(source, &mut samples);
        let start = trigger_start(&samples, DISPLAY_SAMPLES);
        let window = &samples[start..start + DISPLAY_SAMPLES];

        let width = ui.available_width().clamp(220.0, 360.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 110.0), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
        painter.line_segment(
            [rect.left_center(), rect.right_center()],
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
        let color = theme::OPERATOR_COLORS
            .get(source)
            .copied()
            .unwrap_or(ui.visuals().text_color());
        let half_height = rect.height() * 0.45;
        let points: Vec<egui::Pos2> = window
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let x = rect.left() + rect.width() * index as f32 / (DISPLAY_SAMPLES - 1) as f32;
                let y = rect.center().y - value.clamp(-1.0, 1.0) * half_height;
                egui::pos2(x, y)
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.2_f32, color)));
    });
    ui.ctx().request_repaint_after(REPAINT_INTERVAL);
}

#[cfg(test)]
mod tests {
    use super::trigger_start;

    #[test]
    fn trigger_picks_latest_rising_crossing_with_a_full_window() {
        let samples = [-1.0, 1.0, -1.0, 1.0, 0.5, 0.2, 0.1];
        assert_eq!(trigger_start(&samples, 3), 3);
        assert_eq!(trigger_start(&samples, 6), 1);
    }

    #[test]
    fn trigger_falls_back_to_newest_window() {
        assert_eq!(trigger_start(&[0.5; 8], 4), 4);
        assert_eq!(trigger_start(&[0.5; 2], 4), 0);
    }
}
