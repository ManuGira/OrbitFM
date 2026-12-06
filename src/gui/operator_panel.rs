use super::{Ctx, MainKnobRange, assignment, main_knob};
use crate::plugin::{OperatorPitchReference, OrbitFmParamsParamId as P};
use truce::prelude::*;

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

pub(super) fn operator_panel(ui: &mut egui::Ui, state: &Ctx, operator: usize, ids: [P; 4]) {
    let [reference, modulator, tune, octave] = ids;
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("Operator {operator}")).heading());
            pitch_reference_dropdown(ui, state, operator, reference);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let knobs = [
                    (tune, "Tune", MainKnobRange::Pitch, assignment::TUNE),
                    (octave, "Octave", MainKnobRange::Unit, assignment::OCTAVE),
                    (
                        modulator,
                        "Mod",
                        MainKnobRange::Pitch,
                        assignment::MODULATOR,
                    ),
                ];
                for (id, label, range, destination) in knobs {
                    let response = main_knob(ui, state, id, label, range);
                    assignment::register_target(
                        ui.ctx(),
                        response.rect,
                        assignment::Target {
                            operator,
                            destination,
                        },
                    );
                }
                assignment::carrier_slot(ui, operator);
            });
        });
    });
}
