use truce::prelude::*;
use truce_egui::widgets::param_knob;

use crate::plugin::{OperatorPitchReference, OrbitFmParams, OrbitFmParamsParamId as P};

type Ctx = PluginContext<OrbitFmParams>;

const KNOB_SIZE: egui::Vec2 = egui::vec2(38.0, 56.0);

fn pitch_reference_dropdown(ui: &mut egui::Ui, state: &Ctx, operator: usize, id: P) {
    const NORMALIZED_VALUES: [f64; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
    let id: u32 = id.into();
    let value = state.get_param(id);
    egui::ComboBox::from_id_salt(("orbit-fm:pitch-reference", id))
        .selected_text(state.format_param(id))
        .width(156.0)
        .show_ui(ui, |ui| {
            for (index, (normalized, label)) in NORMALIZED_VALUES
                .into_iter()
                .zip(OperatorPitchReference::variant_names())
                .enumerate()
            {
                let selected = (f64::from(value) - normalized).abs() < 1e-4;
                let is_self_reference = index == operator + 2;
                ui.add_enabled_ui(!is_self_reference, |ui| {
                    if ui.selectable_label(selected, *label).clicked() {
                        state.automate(id, normalized);
                    }
                });
            }
        });
    ui.label(egui::RichText::new("Reference").small());
}

pub(super) fn operator_panel(ui: &mut egui::Ui, state: &Ctx, operator: usize, ids: [P; 5]) {
    let [reference, tune, carrier, modulator, octave] = ids;
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("Operator {operator}")).heading());
            pitch_reference_dropdown(ui, state, operator, reference);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                param_knob(ui, state, tune, "Tune");
                param_knob(ui, state, carrier, "Carrier");
                param_knob(ui, state, modulator, "Mod");
                param_knob(ui, state, octave, "Octave");
            });
        });
    });
}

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
