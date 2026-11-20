use std::sync::Arc;

use truce::prelude::*;
use truce_egui::EguiEditor;
use truce_egui::widgets::param_knob;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};
use crate::{dsp::operator_pitch::PitchConfigError, plugin::operator_pitch_config};

mod pitch_spiral;
mod widgets;

type Ctx = PluginContext<OrbitFmParams>;

const KNOB_GAP: f32 = 8.0;
const ROUTING_PARAMETER_IDS: [[P; 4]; 4] = [
    [P::Route0To0, P::Route0To1, P::Route0To2, P::Route0To3],
    [P::Route1To0, P::Route1To1, P::Route1To2, P::Route1To3],
    [P::Route2To0, P::Route2To1, P::Route2To2, P::Route2To3],
    [P::Route3To0, P::Route3To1, P::Route3To2, P::Route3To3],
];
const ASSIGNMENT_PARAMETER_IDS: [[P; 4]; 4] = [
    [P::Env0Op0, P::Env0Op1, P::Env0Op2, P::Env0Op3],
    [P::Env1Op0, P::Env1Op1, P::Env1Op2, P::Env1Op3],
    [P::Lfo0Op0, P::Lfo0Op1, P::Lfo0Op2, P::Lfo0Op3],
    [P::Lfo1Op0, P::Lfo1Op1, P::Lfo1Op2, P::Lfo1Op3],
];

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

fn parameter_matrix(
    ui: &mut egui::Ui,
    state: &Ctx,
    title: &str,
    grid_id: &'static str,
    row_labels: [&str; 4],
    column_labels: [&str; 4],
    parameter_ids: [[P; 4]; 4],
) {
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).heading());
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    egui::Grid::new(grid_id).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label("");
                        for label in column_labels {
                            ui.label(label);
                        }
                        ui.end_row();
                        for (label, ids) in row_labels.into_iter().zip(parameter_ids) {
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

fn routing_matrix(ui: &mut egui::Ui, state: &Ctx) {
    parameter_matrix(
        ui,
        state,
        "Operator Routing (source rows -> destination columns)",
        "operator_routing",
        ["From Op 0", "From Op 1", "From Op 2", "From Op 3"],
        ["To Op 0", "To Op 1", "To Op 2", "To Op 3"],
        ROUTING_PARAMETER_IDS,
    );
}

fn assignment_matrix(ui: &mut egui::Ui, state: &Ctx) {
    parameter_matrix(
        ui,
        state,
        "Amplitude Assignment",
        "amplitude_assignment",
        ["Env 0", "Env 1", "LFO 0", "LFO 1"],
        ["Op 0", "Op 1", "Op 2", "Op 3"],
        ASSIGNMENT_PARAMETER_IDS,
    );
}

fn pitch_config_error_message(error: PitchConfigError) -> String {
    match error {
        PitchConfigError::OperatorOutOfRange { operator } => {
            format!("Pitch reference targets unknown Operator {operator}.")
        }
        PitchConfigError::SelfReference { operator } => {
            format!("Operator {operator} cannot reference itself.")
        }
        PitchConfigError::CyclicReference { operator } => {
            format!("Pitch references form a cycle involving Operator {operator}.")
        }
        PitchConfigError::NonFiniteTune { operator } => {
            format!("Operator {operator} tuning must be finite.")
        }
        PitchConfigError::NonFiniteMidiPitch => "The incoming MIDI pitch is not finite.".into(),
        PitchConfigError::NonFiniteBasePitch { operator } => {
            format!("Operator {operator} base pitch is not finite.")
        }
    }
}

pub fn editor(params: Arc<OrbitFmParams>) -> Box<dyn Editor> {
    let pitch_snapshot = Arc::clone(&params.pitch_snapshot);
    EguiEditor::new(params, (520, 400), move |ui: &mut egui::Ui, state| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading("OrbitFM");
                param_knob(ui, state, P::MasterVolume, "Master");
            });
            ui.separator();
            pitch_spiral::show(ui, &pitch_snapshot);
            ui.separator();
            ui.heading("Operator Controls");
            ui.horizontal_wrapped(|ui| {
                for (operator, ids) in [
                    [
                        P::PitchReference0,
                        P::TunePitch0,
                        P::CarrierAmplitude0,
                        P::ModulatorAmplitude0,
                        P::OctaveUp0,
                    ],
                    [
                        P::PitchReference1,
                        P::TunePitch1,
                        P::CarrierAmplitude1,
                        P::ModulatorAmplitude1,
                        P::OctaveUp1,
                    ],
                    [
                        P::PitchReference2,
                        P::TunePitch2,
                        P::CarrierAmplitude2,
                        P::ModulatorAmplitude2,
                        P::OctaveUp2,
                    ],
                    [
                        P::PitchReference3,
                        P::TunePitch3,
                        P::CarrierAmplitude3,
                        P::ModulatorAmplitude3,
                        P::OctaveUp3,
                    ],
                ]
                .into_iter()
                .enumerate()
                {
                    widgets::operator_panel(ui, state, operator, ids);
                }
            });
            if let Err(error) = operator_pitch_config(state.params().as_ref()).validate() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!(
                        "Invalid pitch configuration: {} The last valid pitch settings remain active.",
                        pitch_config_error_message(error)
                    ),
                );
            }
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
            routing_matrix(ui, state);
            ui.add_space(8.0);
            assignment_matrix(ui, state);
        });
    })
    .resizable(true)
    .min_size((340, 240))
    .with_visuals(truce_egui::theme::dark())
    .into_editor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_matrix_rows_are_sources_and_columns_are_destinations() {
        assert_eq!(
            ROUTING_PARAMETER_IDS,
            [
                [P::Route0To0, P::Route0To1, P::Route0To2, P::Route0To3],
                [P::Route1To0, P::Route1To1, P::Route1To2, P::Route1To3],
                [P::Route2To0, P::Route2To1, P::Route2To2, P::Route2To3],
                [P::Route3To0, P::Route3To1, P::Route3To2, P::Route3To3],
            ]
        );
    }

    #[test]
    fn assignment_matrix_rows_follow_source_order_and_operator_columns() {
        assert_eq!(
            ASSIGNMENT_PARAMETER_IDS,
            [
                [P::Env0Op0, P::Env0Op1, P::Env0Op2, P::Env0Op3],
                [P::Env1Op0, P::Env1Op1, P::Env1Op2, P::Env1Op3],
                [P::Lfo0Op0, P::Lfo0Op1, P::Lfo0Op2, P::Lfo0Op3],
                [P::Lfo1Op0, P::Lfo1Op1, P::Lfo1Op2, P::Lfo1Op3],
            ]
        );
    }
}
