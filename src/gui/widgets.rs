use truce::prelude::*;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

type Ctx = PluginContext<OrbitFmParams>;

const KNOB_SIZE: egui::Vec2 = egui::vec2(38.0, 56.0);

pub(super) fn knob(ui: &mut egui::Ui, state: &Ctx, id: P) {
    let id: u32 = id.into();
    let (rect, response) = ui.allocate_exact_size(KNOB_SIZE, egui::Sense::drag());
    let mut value = state.get_param(id);
    let acc_id = ui.make_persistent_id(("orbit-fm:knob:acc", id));

    if response.drag_started() {
        state.begin_edit(id);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, value));
    }
    if response.dragged() {
        let previous: f32 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or(value);
        let next = (previous - response.drag_delta().y / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, next));
        if (next - value).abs() > 1e-5 {
            value = next;
            state.set_param(id, f64::from(value));
        }
    }
    if response.drag_stopped() {
        state.end_edit(id);
        ui.memory_mut(|memory| memory.data.remove_temp::<f32>(acc_id));
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let center = egui::pos2(rect.center().x, rect.top() + 17.0);
        let radius = 14.0;
        painter.circle(
            center,
            radius,
            ui.visuals().widgets.inactive.bg_fill,
            ui.visuals().widgets.inactive.fg_stroke,
        );
        let angle = std::f32::consts::TAU * (value + 0.25);
        let pointer = center + egui::vec2(angle.cos(), angle.sin()) * radius * 0.7;
        painter.line_segment([center, pointer], ui.visuals().widgets.active.fg_stroke);
        painter.text(
            egui::pos2(rect.center().x, center.y + radius + 1.0),
            egui::Align2::CENTER_TOP,
            state.format_param(id),
            egui::FontId::proportional(9.0),
            ui.visuals().text_color(),
        );
    }
}
