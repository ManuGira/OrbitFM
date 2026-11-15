use std::sync::Arc;

use truce::prelude::*;
use truce_egui::EguiEditor;
use truce_egui::widgets::param_knob;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

mod widgets;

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

fn assignment_matrix(ui: &mut egui::Ui, state: &Ctx) {
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Amplitude Assignment").heading());
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    egui::Grid::new("amplitude_assignment")
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("");
                            for operator in 0..4 {
                                ui.label(format!("Op {operator}"));
                            }
                            ui.end_row();
                            for (label, ids) in [
                                ("Env 0", [P::Env0Op0, P::Env0Op1, P::Env0Op2, P::Env0Op3]),
                                ("Env 1", [P::Env1Op0, P::Env1Op1, P::Env1Op2, P::Env1Op3]),
                                ("LFO 0", [P::Lfo0Op0, P::Lfo0Op1, P::Lfo0Op2, P::Lfo0Op3]),
                                ("LFO 1", [P::Lfo1Op0, P::Lfo1Op1, P::Lfo1Op2, P::Lfo1Op3]),
                            ] {
                                ui.label(label);
                                for id in ids {
                                    widgets::knob(ui, state, id);
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    });
}

pub fn editor(params: Arc<OrbitFmParams>) -> Box<dyn Editor> {
    EguiEditor::new(params, (520, 400), |ui: &mut egui::Ui, state| {
        egui::ScrollArea::vertical().show(ui, |ui| {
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
            assignment_matrix(ui, state);
        });
    })
    .resizable(true)
    .min_size((340, 240))
    .with_visuals(truce_egui::theme::dark())
    .into_editor()
}
