use std::sync::Arc;

use truce::prelude::*;
use truce_egui::EguiEditor;
use truce_egui::widgets::param_knob;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};
use crate::visualization::PitchSnapshot;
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
                .id_salt(grid_id)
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
    EguiEditor::new(params, (1040, 760), move |ui: &mut egui::Ui, state| {
        editor_contents(ui, state, &pitch_snapshot);
    })
    .resizable(true)
    .min_size((340, 240))
    .with_visuals(truce_egui::theme::dark())
    .into_editor()
}

fn editor_contents(ui: &mut egui::Ui, state: &Ctx, pitch_snapshot: &PitchSnapshot) {
    egui::ScrollArea::both()
        .id_salt("orbitfm.editor.scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.heading("Operator Controls");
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
                    if let Err(error) = operator_pitch_config(state.params().as_ref()).validate() {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            format!(
                                "Invalid pitch configuration: {} The last valid pitch settings remain active.",
                                pitch_config_error_message(error)
                            ),
                        );
                    }
                });
                ui.vertical(|ui| {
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
                ui.vertical(|ui| {
                    ui.set_max_width(380.0);
                    pitch_spiral::show(ui, pitch_snapshot);
                });
            });
            ui.separator();
            ui.add_space(8.0);
            routing_matrix(ui, state);
            ui.add_space(8.0);
            assignment_matrix(ui, state);
            ui.separator();
            ui.vertical(|ui| {
                ui.heading("OrbitFM");
                param_knob(ui, state, P::MasterVolume, "Master");
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_position(output: &egui::FullOutput, text: &str) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing editor label: {text}"))
    }

    fn render_layout(
        context: &egui::Context,
        state: &Ctx,
        size: egui::Vec2,
    ) -> (egui::FullOutput, egui::Id) {
        let mut scroll_id = None;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| {
                scroll_id = Some(ui.make_persistent_id(egui::Id::new("orbitfm.editor.scroll")));
                editor_contents(ui, state, &state.params().pitch_snapshot);
            },
        );
        (output, scroll_id.unwrap())
    }

    #[test]
    fn editor_places_columns_above_matrices_and_master() {
        let context = egui::Context::default();
        let state = widgets::tests::layout_test_context();
        let (output, _) = render_layout(&context, &state, egui::vec2(1040.0, 1800.0));

        let op0 = text_position(&output, "Operator 0");
        let op1 = text_position(&output, "Operator 1");
        let op3 = text_position(&output, "Operator 3");
        let env0 = text_position(&output, "Envelope 0");
        let env1 = text_position(&output, "Envelope 1");
        let spiral = text_position(&output, "Live Operator Pitch Spiral");
        let routing = text_position(
            &output,
            "Operator Routing (source rows -> destination columns)",
        );
        let assignment = text_position(&output, "Amplitude Assignment");
        let master = text_position(&output, "Master");

        assert!(op0.x < env0.x && env0.x < spiral.x);
        assert!(op0.y < op1.y && op1.y < op3.y);
        assert!(env0.y < env1.y);
        assert!(routing.y > op3.y && routing.y > env1.y && routing.y > spiral.y);
        assert!(routing.y < assignment.y && assignment.y < master.y);
        assert!(output.shapes.iter().all(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) =>
                !shape.galley.job.text.contains("use of Widget ID")
                    && !shape.galley.job.text.contains("use of ScrollArea ID"),
            _ => true,
        }));
    }

    #[test]
    fn narrow_editor_can_scroll_to_spiral_and_bottom_controls() {
        let context = egui::Context::default();
        let state = widgets::tests::layout_test_context();
        let size = egui::vec2(340.0, 240.0);
        let (_, scroll_id) = render_layout(&context, &state, size);
        let mut scroll = egui::scroll_area::State::load(&context, scroll_id).unwrap();
        scroll.offset = egui::vec2(500.0, 0.0);
        scroll.store(&context, scroll_id);
        let (spiral_output, _) = render_layout(&context, &state, size);
        let spiral = text_position(&spiral_output, "Live Operator Pitch Spiral");
        assert!(
            (0.0..size.x).contains(&spiral.x),
            "spiral x = {}, scroll = {:?}",
            spiral.x,
            egui::scroll_area::State::load(&context, scroll_id)
                .unwrap()
                .offset
        );

        let mut scroll = egui::scroll_area::State::load(&context, scroll_id).unwrap();
        assert!(scroll.offset.x > 0.0);
        scroll.offset = egui::vec2(0.0, 5000.0);
        scroll.store(&context, scroll_id);
        render_layout(&context, &state, size);
        let (bottom_output, _) = render_layout(&context, &state, size);
        let master = text_position(&bottom_output, "Master");
        assert!((0.0..size.y).contains(&master.y));
    }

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
