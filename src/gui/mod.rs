use std::sync::Arc;

use truce::prelude::*;
use truce_egui::EguiEditor;
use truce_egui::widgets::param_knob;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

type Ctx = PluginContext<OrbitFmParams>;

const KNOB_GAP: f32 = 8.0;

fn envelope_group(ui: &mut egui::Ui, state: &Ctx, title: &str, ids: [P; 4]) {
    ui.group(|ui| {
        // Plain `vertical` keeps the group at its content width; `vertical_centered`
        // would claim the whole row and push sibling groups out of view.
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).heading());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = KNOB_GAP;
                for (id, label) in ids
                    .into_iter()
                    .zip(["Attack", "Decay", "Sustain", "Release"])
                {
                    param_knob(ui, state, id, label);
                }
            });
        });
    });
}

fn param_checkbox(ui: &mut egui::Ui, state: &Ctx, id: P) {
    let mut on = state.get_param(id) > 0.5;
    if ui.checkbox(&mut on, "").changed() {
        state.automate(id, if on { 1.0 } else { 0.0 });
    }
}

fn assignment_group(ui: &mut egui::Ui, state: &Ctx) {
    let matrix = [
        (
            "Envelope 0",
            [P::Env0Op0, P::Env0Op1, P::Env0Op2, P::Env0Op3],
        ),
        (
            "Envelope 1",
            [P::Env1Op0, P::Env1Op1, P::Env1Op2, P::Env1Op3],
        ),
    ];
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Envelope Assignment").heading());
            egui::Grid::new("envelope_assignment")
                .spacing([24.0, 8.0])
                .show(ui, |ui| {
                    ui.label("");
                    for operator in 0..4 {
                        ui.label(format!("Op {operator}"));
                    }
                    ui.end_row();
                    for (label, ids) in matrix {
                        ui.label(label);
                        for id in ids {
                            param_checkbox(ui, state, id);
                        }
                        ui.end_row();
                    }
                });
        });
    });
}

pub fn editor(params: Arc<OrbitFmParams>) -> Box<dyn Editor> {
    EguiEditor::new(params, (600, 400), |ui: &mut egui::Ui, state| {
        ui.vertical_centered(|ui| {
            ui.heading("OrbitFM");
            param_knob(ui, state, P::MasterVolume, "Master");
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            envelope_group(
                ui,
                state,
                "Envelope 0",
                [P::Env0Attack, P::Env0Decay, P::Env0Sustain, P::Env0Release],
            );
            envelope_group(
                ui,
                state,
                "Envelope 1",
                [P::Env1Attack, P::Env1Decay, P::Env1Sustain, P::Env1Release],
            );
        });
        ui.add_space(8.0);
        assignment_group(ui, state);
    })
    .with_visuals(truce_egui::theme::dark())
    .into_editor()
}
