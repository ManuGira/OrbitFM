use super::{Ctx, MainKnobRange, assignment, operator_knob};
use crate::dsp::destination::DestinationId;
use crate::operator_coordinates::CoordinateMode;
use crate::plugin::{OperatorPitchReference, OrbitFmParamsParamId as P, bindings};
use truce::prelude::*;

fn selected_reference_index(
    raw_index: usize,
    mode: CoordinateMode,
    frame: Option<&crate::visualization::PitchSnapshotFrame>,
    operator: usize,
) -> usize {
    let mode_index = match mode {
        CoordinateMode::TuneOctave => 0,
        CoordinateMode::Xy => 1,
    };
    let selected_from_controls = || {
        if mode == CoordinateMode::Xy && raw_index == 1 {
            6
        } else {
            raw_index
        }
    };
    let Some(frame) = frame.filter(|frame| frame.settings_generation > 0) else {
        return selected_from_controls();
    };

    let previous_reference = frame.control_references[operator] as usize;
    let previous_mode = frame.coordinate_modes[operator] as usize;
    if raw_index != previous_reference {
        return selected_from_controls();
    }
    if mode_index != previous_mode {
        return match (mode, frame.effective_references[operator] as usize) {
            (CoordinateMode::Xy, 1) => 6,
            (CoordinateMode::TuneOctave, 6) => 1,
            (_, reference) => reference,
        };
    }
    frame.effective_references[operator] as usize
}

fn pitch_reference_dropdown(
    ui: &mut egui::Ui,
    state: &Ctx,
    operator: usize,
    id: P,
    mode: CoordinateMode,
) {
    let id: u32 = id.into();
    let raw_index = state.get_param_plain(id).round() as usize;
    let snapshot = state.params().pitch_snapshot.read_latest();
    let selected_index = selected_reference_index(raw_index, mode, snapshot.as_ref(), operator);
    let selected_text = OperatorPitchReference::variant_names()
        .get(selected_index)
        .copied()
        .unwrap_or("Invalid reference");
    egui::ComboBox::from_id_salt(("orbit-fm:pitch-reference", id))
        .selected_text(selected_text)
        .width(156.0)
        .show_ui(ui, |ui| {
            let names = OperatorPitchReference::variant_names();
            for (index, label) in names.iter().enumerate() {
                if mode == CoordinateMode::Xy && index == 1 {
                    continue;
                }
                let selected = index == selected_index;
                let is_self_reference = index == operator + 2;
                ui.add_enabled_ui(!is_self_reference, |ui| {
                    if ui.selectable_label(selected, *label).clicked() {
                        state.automate(
                            id,
                            index as f64 / (OperatorPitchReference::variant_count() - 1) as f64,
                        );
                    }
                });
            }
        });
    ui.label(egui::RichText::new("Reference").small());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visualization::PitchSnapshotFrame;

    #[test]
    fn stale_snapshot_yields_to_host_reference_and_mode_changes() {
        let frame = PitchSnapshotFrame {
            effective_references: [1, 0, 0, 0],
            control_references: [1, 0, 0, 0],
            coordinate_modes: [0, 0, 0, 0],
            settings_generation: 1,
            ..PitchSnapshotFrame::default()
        };

        assert_eq!(
            selected_reference_index(1, CoordinateMode::Xy, Some(&frame), 0),
            6
        );
        assert_eq!(
            selected_reference_index(2, CoordinateMode::TuneOctave, Some(&frame), 0),
            2
        );

        let xy_frame = PitchSnapshotFrame {
            effective_references: [6, 0, 0, 0],
            control_references: [6, 0, 0, 0],
            coordinate_modes: [1, 0, 0, 0],
            settings_generation: 1,
            ..PitchSnapshotFrame::default()
        };
        assert_eq!(
            selected_reference_index(6, CoordinateMode::TuneOctave, Some(&xy_frame), 0),
            1
        );
    }
}

fn coordinate_mode_dropdown(ui: &mut egui::Ui, state: &Ctx, id: P) -> CoordinateMode {
    let id: u32 = id.into();
    let index = state.get_param_plain(id).round() as usize;
    let mode = match index {
        0 => CoordinateMode::TuneOctave,
        1 => CoordinateMode::Xy,
        _ => CoordinateMode::TuneOctave,
    };
    egui::ComboBox::from_id_salt(("orbit-fm:coordinate-mode", id))
        .selected_text(match mode {
            CoordinateMode::TuneOctave => "Tune / Octave",
            CoordinateMode::Xy => "X / Y",
        })
        .show_ui(ui, |ui| {
            for (index, label) in ["Tune / Octave", "X / Y"].into_iter().enumerate() {
                if ui
                    .selectable_label(index == state.get_param_plain(id) as usize, label)
                    .clicked()
                {
                    state.automate(id, index as f64);
                }
            }
        });
    ui.label(egui::RichText::new("Coordinates").small());
    mode
}

pub(super) fn operator_panel(
    ui: &mut egui::Ui,
    state: &Ctx,
    operator: usize,
    ids: [P; 7],
    frame: &crate::visualization::PitchSnapshotFrame,
) {
    let [reference, coordinate_mode, ..] = ids;
    let modulator = bindings::base_param(operator, DestinationId::Modulator)
        .expect("modulator destination has a base control");
    let tune = bindings::base_param(operator, DestinationId::Tune)
        .expect("Tune destination has a base control");
    let octave = bindings::base_param(operator, DestinationId::Octave)
        .expect("Octave destination has a base control");
    let xy_x =
        bindings::base_param(operator, DestinationId::X).expect("X destination has a base control");
    let xy_y =
        bindings::base_param(operator, DestinationId::Y).expect("Y destination has a base control");
    let stroke = if assignment::is_operator_highlighted(ui.ctx(), operator) {
        egui::Stroke::new(2.0_f32, assignment::operator_color(operator))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    egui::Frame::group(ui.style())
        .stroke(stroke)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    assignment::operator_square(ui, operator);
                    ui.label(egui::RichText::new(format!("Operator {operator}")).heading());
                });
                let mode = coordinate_mode_dropdown(ui, state, coordinate_mode);
                pitch_reference_dropdown(ui, state, operator, reference, mode);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let coordinate_knobs = match mode {
                        CoordinateMode::TuneOctave => [
                            (
                                tune,
                                DestinationId::Tune.metadata().panel_label,
                                MainKnobRange::Pitch,
                                DestinationId::Tune,
                            ),
                            (
                                octave,
                                DestinationId::Octave.metadata().panel_label,
                                MainKnobRange::Unit,
                                DestinationId::Octave,
                            ),
                        ],
                        CoordinateMode::Xy => [
                            (
                                xy_x,
                                DestinationId::X.metadata().panel_label,
                                MainKnobRange::Coordinate,
                                DestinationId::X,
                            ),
                            (
                                xy_y,
                                DestinationId::Y.metadata().panel_label,
                                MainKnobRange::Coordinate,
                                DestinationId::Y,
                            ),
                        ],
                    };
                    let knobs = [
                        coordinate_knobs[0],
                        coordinate_knobs[1],
                        (
                            modulator,
                            DestinationId::Modulator.metadata().panel_label,
                            MainKnobRange::Bipolar,
                            DestinationId::Modulator,
                        ),
                    ];
                    for (id, label, range, destination) in knobs {
                        let target = assignment::Target {
                            operator,
                            destination,
                        };
                        let offset = frame.displayed_voice.and_then(|_| {
                            assignment::target_has_assignment(state, target).then(|| {
                                match destination {
                                    DestinationId::Tune | DestinationId::X => {
                                        frame.first_coordinate_modulations[operator]
                                    }
                                    DestinationId::Octave | DestinationId::Y => {
                                        frame.second_coordinate_modulations[operator]
                                    }
                                    DestinationId::Modulator => {
                                        frame.modulator_modulations[operator]
                                    }
                                    _ => 0.0,
                                }
                            })
                        });
                        let response = operator_knob(ui, state, id, label, range, operator, offset);
                        assignment::register_target(ui.ctx(), response.rect, target);
                    }
                    assignment::carrier_slot(ui, operator);
                });
            });
        });
}
