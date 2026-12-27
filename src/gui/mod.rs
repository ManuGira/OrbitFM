use std::sync::{Arc, LazyLock};

use truce::params::ParamRange;
use truce::prelude::*;
use truce_egui::EguiEditor;

use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};
use crate::visualization::PitchSnapshot;
use crate::{dsp::operator_pitch::PitchConfigError, plugin::operator_pitch_config};

mod assignment;
#[cfg(test)]
mod knob_tests;
mod operator_panel;
mod pitch_spiral;
mod refresh;
mod scope;
#[cfg(test)]
mod test_support;
mod theme;
pub(crate) mod widgets;

type Ctx = PluginContext<OrbitFmParams>;

const KNOB_GAP: f32 = 8.0;
const UNIT_VALUES: [f64; 101] = {
    let mut values = [0.0; 101];
    let mut index = 0;
    while index < values.len() {
        values[index] = index as f64 / 100.0;
        index += 1;
    }
    values
};
static PITCH_VALUES: [f64; 12801] = {
    let mut values = [0.0; 12801];
    let mut index = 0;
    while index < values.len() {
        values[index] = (index as f64 - 6400.0) / 100.0;
        index += 1;
    }
    values
};
static COORDINATE_VALUES: [f64; 53201] = {
    let mut values = [0.0; 53201];
    let mut index = 0;
    while index < values.len() {
        values[index] = (index as f64 - 26600.0) / 100.0;
        index += 1;
    }
    values
};
const ENVELOPE_VALUES: [f64; 361] = {
    let mut values = [0.0; 361];
    let mut index = 0;
    while index < 360 {
        let decade = index / 90;
        let scale = match decade {
            0 => 1.0,
            1 => 10.0,
            2 => 100.0,
            _ => 1000.0,
        };
        values[index] = scale * (10 + index % 90) as f64 / 10000.0;
        index += 1;
    }
    values[360] = 10.0;
    values
};
const MATRIX_VALUES: [f64; 201] = {
    let mut values = [0.0; 201];
    let mut index = 0;
    while index < values.len() {
        values[index] = (index as f64 - 100.0) / 100.0;
        index += 1;
    }
    values
};
/// Tune amounts span -128..=128 semitones in 0.01-semitone editor steps.
static TUNE_AMOUNT_VALUES: [f64; 25601] = {
    let mut values = [0.0; 25601];
    let mut index = 0;
    while index < values.len() {
        values[index] = (index as f64 - 12800.0) / 100.0;
        index += 1;
    }
    values
};
/// X and Y amounts span -532..=532 in 0.1 editor steps.
static XY_AMOUNT_VALUES: [f64; 10641] = {
    let mut values = [0.0; 10641];
    let mut index = 0;
    while index < values.len() {
        values[index] = (index as f64 - 5320.0) / 10.0;
        index += 1;
    }
    values
};

fn linear_step_scale(values: &[f64], min: f64, max: f64) -> widgets::StepScale {
    widgets::StepScale::new(values, ParamRange::Linear { min, max })
        .expect("knob value table must match its host range")
}

static UNIT_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&UNIT_VALUES, 0.0, 1.0));
static PITCH_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&PITCH_VALUES, -64.0, 64.0));
static COORDINATE_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&COORDINATE_VALUES, -266.0, 266.0));
static ENVELOPE_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&ENVELOPE_VALUES, 0.001, 10.0));
static MATRIX_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&MATRIX_VALUES, -1.0, 1.0));
static TUNE_AMOUNT_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&TUNE_AMOUNT_VALUES, -128.0, 128.0));
static XY_AMOUNT_SCALE: LazyLock<widgets::StepScale> =
    LazyLock::new(|| linear_step_scale(&XY_AMOUNT_VALUES, -532.0, 532.0));
const MODULATION_ROWS: [(&str, [Option<P>; 16]); 8] = [
    (
        "Op 0",
        [
            None,
            None,
            Some(P::Route0To0Tune),
            Some(P::Route0To0Octave),
            None,
            None,
            Some(P::Route0To1Tune),
            Some(P::Route0To1Octave),
            None,
            None,
            Some(P::Route0To2Tune),
            Some(P::Route0To2Octave),
            None,
            None,
            Some(P::Route0To3Tune),
            Some(P::Route0To3Octave),
        ],
    ),
    (
        "Op 1",
        [
            None,
            None,
            Some(P::Route1To0Tune),
            Some(P::Route1To0Octave),
            None,
            None,
            Some(P::Route1To1Tune),
            Some(P::Route1To1Octave),
            None,
            None,
            Some(P::Route1To2Tune),
            Some(P::Route1To2Octave),
            None,
            None,
            Some(P::Route1To3Tune),
            Some(P::Route1To3Octave),
        ],
    ),
    (
        "Op 2",
        [
            None,
            None,
            Some(P::Route2To0Tune),
            Some(P::Route2To0Octave),
            None,
            None,
            Some(P::Route2To1Tune),
            Some(P::Route2To1Octave),
            None,
            None,
            Some(P::Route2To2Tune),
            Some(P::Route2To2Octave),
            None,
            None,
            Some(P::Route2To3Tune),
            Some(P::Route2To3Octave),
        ],
    ),
    (
        "Op 3",
        [
            None,
            None,
            Some(P::Route3To0Tune),
            Some(P::Route3To0Octave),
            None,
            None,
            Some(P::Route3To1Tune),
            Some(P::Route3To1Octave),
            None,
            None,
            Some(P::Route3To2Tune),
            Some(P::Route3To2Octave),
            None,
            None,
            Some(P::Route3To3Tune),
            Some(P::Route3To3Octave),
        ],
    ),
    (
        "Env 0",
        [
            Some(P::Env0Op0Carrier),
            Some(P::Env0Op0Modulator),
            Some(P::Env0Op0Tune),
            Some(P::Env0Op0Octave),
            Some(P::Env0Op1Carrier),
            Some(P::Env0Op1Modulator),
            Some(P::Env0Op1Tune),
            Some(P::Env0Op1Octave),
            Some(P::Env0Op2Carrier),
            Some(P::Env0Op2Modulator),
            Some(P::Env0Op2Tune),
            Some(P::Env0Op2Octave),
            Some(P::Env0Op3Carrier),
            Some(P::Env0Op3Modulator),
            Some(P::Env0Op3Tune),
            Some(P::Env0Op3Octave),
        ],
    ),
    (
        "Env 1",
        [
            Some(P::Env1Op0Carrier),
            Some(P::Env1Op0Modulator),
            Some(P::Env1Op0Tune),
            Some(P::Env1Op0Octave),
            Some(P::Env1Op1Carrier),
            Some(P::Env1Op1Modulator),
            Some(P::Env1Op1Tune),
            Some(P::Env1Op1Octave),
            Some(P::Env1Op2Carrier),
            Some(P::Env1Op2Modulator),
            Some(P::Env1Op2Tune),
            Some(P::Env1Op2Octave),
            Some(P::Env1Op3Carrier),
            Some(P::Env1Op3Modulator),
            Some(P::Env1Op3Tune),
            Some(P::Env1Op3Octave),
        ],
    ),
    (
        "Env 2",
        [
            Some(P::Env2Op0Carrier),
            Some(P::Env2Op0Modulator),
            Some(P::Env2Op0Tune),
            Some(P::Env2Op0Octave),
            Some(P::Env2Op1Carrier),
            Some(P::Env2Op1Modulator),
            Some(P::Env2Op1Tune),
            Some(P::Env2Op1Octave),
            Some(P::Env2Op2Carrier),
            Some(P::Env2Op2Modulator),
            Some(P::Env2Op2Tune),
            Some(P::Env2Op2Octave),
            Some(P::Env2Op3Carrier),
            Some(P::Env2Op3Modulator),
            Some(P::Env2Op3Tune),
            Some(P::Env2Op3Octave),
        ],
    ),
    (
        "Env 3",
        [
            Some(P::Env3Op0Carrier),
            Some(P::Env3Op0Modulator),
            Some(P::Env3Op0Tune),
            Some(P::Env3Op0Octave),
            Some(P::Env3Op1Carrier),
            Some(P::Env3Op1Modulator),
            Some(P::Env3Op1Tune),
            Some(P::Env3Op1Octave),
            Some(P::Env3Op2Carrier),
            Some(P::Env3Op2Modulator),
            Some(P::Env3Op2Tune),
            Some(P::Env3Op2Octave),
            Some(P::Env3Op3Carrier),
            Some(P::Env3Op3Modulator),
            Some(P::Env3Op3Tune),
            Some(P::Env3Op3Octave),
        ],
    ),
];

/// X and Y amount parameters used instead of the Tune and Octave columns for an
/// operator in X/Y mode, indexed by source row then destination operator.
const XY_MODULATION_ROWS: [[(P, P); 4]; 8] = [
    [
        (P::Route0To0X, P::Route0To0Y),
        (P::Route0To1X, P::Route0To1Y),
        (P::Route0To2X, P::Route0To2Y),
        (P::Route0To3X, P::Route0To3Y),
    ],
    [
        (P::Route1To0X, P::Route1To0Y),
        (P::Route1To1X, P::Route1To1Y),
        (P::Route1To2X, P::Route1To2Y),
        (P::Route1To3X, P::Route1To3Y),
    ],
    [
        (P::Route2To0X, P::Route2To0Y),
        (P::Route2To1X, P::Route2To1Y),
        (P::Route2To2X, P::Route2To2Y),
        (P::Route2To3X, P::Route2To3Y),
    ],
    [
        (P::Route3To0X, P::Route3To0Y),
        (P::Route3To1X, P::Route3To1Y),
        (P::Route3To2X, P::Route3To2Y),
        (P::Route3To3X, P::Route3To3Y),
    ],
    [
        (P::Env0Op0X, P::Env0Op0Y),
        (P::Env0Op1X, P::Env0Op1Y),
        (P::Env0Op2X, P::Env0Op2Y),
        (P::Env0Op3X, P::Env0Op3Y),
    ],
    [
        (P::Env1Op0X, P::Env1Op0Y),
        (P::Env1Op1X, P::Env1Op1Y),
        (P::Env1Op2X, P::Env1Op2Y),
        (P::Env1Op3X, P::Env1Op3Y),
    ],
    [
        (P::Env2Op0X, P::Env2Op0Y),
        (P::Env2Op1X, P::Env2Op1Y),
        (P::Env2Op2X, P::Env2Op2Y),
        (P::Env2Op3X, P::Env2Op3Y),
    ],
    [
        (P::Env3Op0X, P::Env3Op0Y),
        (P::Env3Op1X, P::Env3Op1Y),
        (P::Env3Op2X, P::Env3Op2Y),
        (P::Env3Op3X, P::Env3Op3Y),
    ],
];

/// The parameter for a source row and destination operator column, where `slot`
/// is carrier, modulator, first coordinate (Tune or X) or second (Octave or Y).
fn modulation_param(
    row: usize,
    operator: usize,
    slot: usize,
    mode: crate::operator_coordinates::CoordinateMode,
) -> Option<P> {
    match (mode, slot) {
        (crate::operator_coordinates::CoordinateMode::Xy, 2) => {
            Some(XY_MODULATION_ROWS[row][operator].0)
        }
        (crate::operator_coordinates::CoordinateMode::Xy, 3) => {
            Some(XY_MODULATION_ROWS[row][operator].1)
        }
        _ => MODULATION_ROWS[row].1[operator * 4 + slot],
    }
}

/// Discrete values of a modulation amount knob, matching its host range.
#[cfg(test)]
fn amount_values(mode: crate::operator_coordinates::CoordinateMode, slot: usize) -> &'static [f64] {
    match (mode, slot) {
        (crate::operator_coordinates::CoordinateMode::TuneOctave, 2) => &TUNE_AMOUNT_VALUES,
        (crate::operator_coordinates::CoordinateMode::Xy, 2 | 3) => &XY_AMOUNT_VALUES,
        _ => &MATRIX_VALUES,
    }
}

fn amount_step_scale(
    mode: crate::operator_coordinates::CoordinateMode,
    slot: usize,
) -> &'static widgets::StepScale {
    match (mode, slot) {
        (crate::operator_coordinates::CoordinateMode::TuneOctave, 2) => &TUNE_AMOUNT_SCALE,
        (crate::operator_coordinates::CoordinateMode::Xy, 2 | 3) => &XY_AMOUNT_SCALE,
        _ => &MATRIX_SCALE,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainKnobRange {
    Unit,
    Bipolar,
    EnvelopeTime,
    Pitch,
    Coordinate,
}

fn knob_style(ui: &egui::Ui) -> widgets::KnobStyle {
    widgets::KnobStyle::from_visuals(ui.visuals())
}

/// Ready-to-render knob configuration shared by preset constructors.
struct KnobSpec {
    step_scale: &'static widgets::StepScale,
    style: widgets::KnobStyle,
    arcs: [widgets::KnobArc; 2],
    arc_count: usize,
}

impl KnobSpec {
    fn arcs(&self) -> &[widgets::KnobArc] {
        &self.arcs[..self.arc_count]
    }
}

fn main_knob_spec(
    ui: &egui::Ui,
    range: MainKnobRange,
    active_arc_color: Option<egui::Color32>,
) -> KnobSpec {
    let (step_scale, origin, has_fractional): (&widgets::StepScale, f32, bool) = match range {
        MainKnobRange::Unit => (&UNIT_SCALE, 0.0, false),
        MainKnobRange::Bipolar => (&MATRIX_SCALE, 0.5, false),
        MainKnobRange::EnvelopeTime => (&ENVELOPE_SCALE, 0.0, false),
        MainKnobRange::Pitch => (&PITCH_SCALE, 0.5, true),
        MainKnobRange::Coordinate => (&COORDINATE_SCALE, 0.5, false),
    };
    let mut style = knob_style(ui);
    if let Some(color) = active_arc_color {
        style.active_arc_color = color;
    }
    if has_fractional {
        style.value_format = widgets::ValueFormat::Decimals(2);
    }
    KnobSpec {
        step_scale,
        style,
        arcs: [
            widgets::KnobArc::new(-135.0, 135.0, origin, widgets::ArcMapping::Normalized),
            widgets::KnobArc::new(-135.0, 135.0, 0.5, widgets::ArcMapping::FractionalPlain)
                .with_geometry(-4.0, 0.5),
        ],
        arc_count: if has_fractional { 2 } else { 1 },
    }
}

/// Preset for modulation amount knobs shared by the matrix and mini-knob popups:
/// 300-degree tracks with a fractional-semitone sub-arc and 2-decimal text on
/// Tune amounts in Tune/Octave mode.
fn amount_knob_spec(
    ui: &egui::Ui,
    mode: crate::operator_coordinates::CoordinateMode,
    slot: usize,
    active_arc_color: egui::Color32,
) -> KnobSpec {
    let step_scale = amount_step_scale(mode, slot);
    let is_tune_amount =
        mode == crate::operator_coordinates::CoordinateMode::TuneOctave && slot == assignment::TUNE;
    let mut style = knob_style(ui);
    style.active_arc_color = active_arc_color;
    if is_tune_amount {
        style.value_format = widgets::ValueFormat::Decimals(2);
    }
    KnobSpec {
        step_scale,
        style,
        arcs: [
            widgets::KnobArc::new(-150.0, 150.0, 0.5, widgets::ArcMapping::Normalized),
            widgets::KnobArc::new(-150.0, 150.0, 0.5, widgets::ArcMapping::FractionalPlain)
                .with_geometry(-4.0, 0.5),
        ],
        arc_count: if is_tune_amount { 2 } else { 1 },
    }
}

fn main_knob(
    ui: &mut egui::Ui,
    state: &Ctx,
    id: P,
    label: &str,
    range: MainKnobRange,
) -> egui::Response {
    main_knob_with_color(ui, state, id, label, range, None, None)
}

fn operator_knob(
    ui: &mut egui::Ui,
    state: &Ctx,
    id: P,
    label: &str,
    range: MainKnobRange,
    operator: usize,
    modulation: Option<f32>,
) -> egui::Response {
    main_knob_with_color(
        ui,
        state,
        id,
        label,
        range,
        Some(assignment::operator_color(operator)),
        modulation,
    )
}

fn main_knob_with_color(
    ui: &mut egui::Ui,
    state: &Ctx,
    id: P,
    label: &str,
    range: MainKnobRange,
    active_arc_color: Option<egui::Color32>,
    modulation: Option<f32>,
) -> egui::Response {
    let spec = main_knob_spec(ui, range, active_arc_color);
    let preview_position = modulation.map(|modulation| {
        let id: u32 = id.into();
        let info = widgets::cached_param_info(ui.ctx(), state.params().as_ref(), id)
            .expect("knob parameter must exist");
        info.range
            .normalize(state.bridge().get_param_plain(id) + f64::from(modulation))
    });
    ui.vertical(|ui| {
        let response = ui.add(
            widgets::Knob::new(state, id, spec.step_scale, spec.arcs())
                .style(spec.style)
                .preview_position(preview_position),
        );
        ui.label(egui::RichText::new(label).small());
        response
    })
    .inner
}

fn envelope_group(ui: &mut egui::Ui, state: &Ctx, envelope: usize, ids: [P; 4]) {
    let stroke = if assignment::is_highlighted(ui.ctx(), envelope) {
        egui::Stroke::new(2.0_f32, assignment::envelope_color(envelope))
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    egui::Frame::group(ui.style())
        .stroke(stroke)
        .show(ui, |ui| {
            // Plain `vertical` keeps the group at its content width; `vertical_centered`
            // would claim the whole row and push sibling groups out of view.
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    assignment::envelope_square(ui, envelope);
                    ui.label(egui::RichText::new(format!("Envelope {envelope}")).heading());
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = KNOB_GAP;
                    for ((id, label), range) in ids
                        .into_iter()
                        .zip(["Attack", "Decay", "Sustain", "Release"])
                        .zip([
                            MainKnobRange::EnvelopeTime,
                            MainKnobRange::EnvelopeTime,
                            MainKnobRange::Unit,
                            MainKnobRange::EnvelopeTime,
                        ])
                    {
                        main_knob_with_color(
                            ui,
                            state,
                            id,
                            label,
                            range,
                            Some(assignment::envelope_color(envelope)),
                            None,
                        );
                    }
                });
            });
        });
}

fn modulation_matrix(ui: &mut egui::Ui, state: &Ctx) {
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new("Modulation Matrix").heading());
            egui::Grid::new("modulation_matrix")
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Source");
                    for operator in 0..4 {
                        let mode = coordinate_mode(state, operator);
                        let (first, second) = coordinate_labels(mode);
                        ui.label(format!("Op {operator}\nCarrier"));
                        ui.label(format!("Op {operator}\nMod"));
                        ui.label(format!("Op {operator}\n{first}"));
                        ui.label(format!("Op {operator}\n{second}"));
                    }
                    ui.end_row();
                    for (row, (label, _)) in MODULATION_ROWS.iter().enumerate() {
                        ui.label(*label);
                        for operator in 0..4 {
                            let mode = coordinate_mode(state, operator);
                            for slot in 0..4 {
                                if let Some(id) = modulation_param(row, operator, slot, mode) {
                                    let active_color = if row < 4 {
                                        assignment::operator_color(row)
                                    } else {
                                        assignment::envelope_color(row - 4)
                                    };
                                    let spec = amount_knob_spec(ui, mode, slot, active_color);
                                    ui.add(
                                        widgets::Knob::new(state, id, spec.step_scale, spec.arcs())
                                            .style(spec.style),
                                    );
                                } else {
                                    ui.label("");
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
        });
    });
}

fn coordinate_mode(state: &Ctx, operator: usize) -> crate::operator_coordinates::CoordinateMode {
    let mode = match operator {
        0 => state.params().coordinate_mode_0.value(),
        1 => state.params().coordinate_mode_1.value(),
        2 => state.params().coordinate_mode_2.value(),
        _ => state.params().coordinate_mode_3.value(),
    };
    match mode {
        crate::plugin::OperatorCoordinateMode::TuneOctave => {
            crate::operator_coordinates::CoordinateMode::TuneOctave
        }
        crate::plugin::OperatorCoordinateMode::Xy => {
            crate::operator_coordinates::CoordinateMode::Xy
        }
    }
}

fn coordinate_labels(
    mode: crate::operator_coordinates::CoordinateMode,
) -> (&'static str, &'static str) {
    match mode {
        crate::operator_coordinates::CoordinateMode::TuneOctave => ("Tune", "Octave"),
        crate::operator_coordinates::CoordinateMode::Xy => ("X (st)", "Y (st)"),
    }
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
        PitchConfigError::InvalidCoordinates {
            operator,
            error: crate::operator_coordinates::CoordinateError::UnmappableReference,
        } => {
            format!(
                "Operator {operator} X/Y needs a reference at or above the spiral center (-64 st)."
            )
        }
        PitchConfigError::InvalidCoordinates { operator, error } => {
            format!("Operator {operator} coordinates are invalid: {error:?}.")
        }
    }
}

pub fn editor(params: Arc<OrbitFmParams>) -> Box<dyn Editor> {
    let pitch_snapshot = Arc::clone(&params.pitch_snapshot);
    let editor_snapshot = Arc::clone(&pitch_snapshot);
    let refresh_state = Arc::new(refresh::RefreshState::default());
    let editor_refresh_state = Arc::clone(&refresh_state);
    let mut tab = EditorTab::Main;
    let editor = EguiEditor::new(params, (1040, 820), move |ui: &mut egui::Ui, state| {
        editor_contents(ui, state, &pitch_snapshot, &refresh_state, &mut tab);
    })
    .resizable(true)
    .min_size((340, 240))
    .with_visuals(truce_egui::theme::dark());
    refresh::RefreshEditor::new(editor, editor_refresh_state, editor_snapshot).into_editor()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorTab {
    Main,
    Matrix,
    #[cfg(debug_assertions)]
    Debug,
}

fn editor_contents(
    ui: &mut egui::Ui,
    state: &Ctx,
    pitch_snapshot: &PitchSnapshot,
    refresh_state: &refresh::RefreshState,
    tab: &mut EditorTab,
) {
    ui.horizontal(|ui| {
        ui.selectable_value(tab, EditorTab::Main, "Main");
        ui.selectable_value(tab, EditorTab::Matrix, "Matrix");
        #[cfg(debug_assertions)]
        ui.selectable_value(tab, EditorTab::Debug, "Debug");
    });
    ui.separator();

    let scroll_id = match tab {
        EditorTab::Main => "orbitfm.main.scroll",
        EditorTab::Matrix => "orbitfm.matrix.scroll",
        #[cfg(debug_assertions)]
        EditorTab::Debug => "orbitfm.debug.scroll",
    };
    egui::ScrollArea::both()
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            #[cfg(debug_assertions)]
            if *tab == EditorTab::Debug {
                refresh_state.hidden();
                let enabled = &state.params().debug_sequencer_enabled;
                let mut value = enabled.load(std::sync::atomic::Ordering::Relaxed);
                if ui.checkbox(&mut value, "Enable MIDI sequencer").changed() {
                    enabled.store(value, std::sync::atomic::Ordering::Relaxed);
                }
                return;
            }
            if *tab == EditorTab::Matrix {
                refresh_state.hidden();
                modulation_matrix(ui, state);
                return;
            }
            assignment::begin(ui.ctx());
            let frame = pitch_spiral::cached_frame(ui, pitch_snapshot);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.heading("Operator Controls");
                for (operator, ids) in [
                    [
                        P::PitchReference0,
                        P::CoordinateMode0,
                        P::ModulatorAmplitude0,
                        P::TunePitch0,
                        P::OctaveUp0,
                        P::XyX0,
                        P::XyY0,
                    ],
                    [
                        P::PitchReference1,
                        P::CoordinateMode1,
                        P::ModulatorAmplitude1,
                        P::TunePitch1,
                        P::OctaveUp1,
                        P::XyX1,
                        P::XyY1,
                    ],
                    [
                        P::PitchReference2,
                        P::CoordinateMode2,
                        P::ModulatorAmplitude2,
                        P::TunePitch2,
                        P::OctaveUp2,
                        P::XyX2,
                        P::XyY2,
                    ],
                    [
                        P::PitchReference3,
                        P::CoordinateMode3,
                        P::ModulatorAmplitude3,
                        P::TunePitch3,
                        P::OctaveUp3,
                        P::XyX3,
                        P::XyY3,
                    ],
                ]
                .into_iter()
                .enumerate()
                {
                    operator_panel::operator_panel(ui, state, operator, ids, &frame);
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
                        0,
                        [P::Env0Attack, P::Env0Decay, P::Env0Sustain, P::Env0Release],
                    );
                    envelope_group(
                        ui,
                        state,
                        1,
                        [P::Env1Attack, P::Env1Decay, P::Env1Sustain, P::Env1Release],
                    );
                    envelope_group(
                        ui,
                        state,
                        2,
                        [P::Env2Attack, P::Env2Decay, P::Env2Sustain, P::Env2Release],
                    );
                    envelope_group(
                        ui,
                        state,
                        3,
                        [P::Env3Attack, P::Env3Decay, P::Env3Sustain, P::Env3Release],
                    );
                });
                ui.vertical(|ui| {
                    ui.set_max_width(380.0);
                    pitch_spiral::show(ui, &frame);
                    refresh_state.rendered(ui.ctx(), &frame);
                    scope::show(ui, &state.params().scope);
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.heading("OrbitFM");
                ui.horizontal(|ui| {
                    main_knob(ui, state, P::MasterVolume, "Master", MainKnobRange::Unit);
                });
            });
            assignment::finish(ui.ctx(), state);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_text(output: &egui::FullOutput, text: &str) -> bool {
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.job.text == text)
        })
    }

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
        tab: &mut EditorTab,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, egui::Id) {
        let mut scroll_id = None;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                editor_contents(
                    ui,
                    state,
                    &state.params().pitch_snapshot,
                    &refresh::RefreshState::default(),
                    tab,
                );
                let id = match tab {
                    EditorTab::Main => "orbitfm.main.scroll",
                    EditorTab::Matrix => "orbitfm.matrix.scroll",
                    #[cfg(debug_assertions)]
                    EditorTab::Debug => "orbitfm.debug.scroll",
                };
                scroll_id = Some(ui.make_persistent_id(egui::Id::new(id)));
            },
        );
        (output, scroll_id.unwrap())
    }

    fn click_tab(
        context: &egui::Context,
        state: &Ctx,
        size: egui::Vec2,
        tab: &mut EditorTab,
        pos: egui::Pos2,
    ) -> egui::FullOutput {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        render_layout(
            context,
            state,
            size,
            tab,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        render_layout(context, state, size, tab, vec![button(false)]).0
    }

    fn render_matrix(
        context: &egui::Context,
        state: &Ctx,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1800.0, 800.0),
                )),
                events,
                ..Default::default()
            },
            |ui| modulation_matrix(ui, state),
        )
    }

    fn drag_matrix_cell(context: &egui::Context, state: &Ctx, start: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        render_matrix(
            context,
            state,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let end = start - egui::vec2(0.0, 25.0);
        render_matrix(context, state, vec![egui::Event::PointerMoved(end)]);
        render_matrix(context, state, vec![button(end, false)]);
    }

    #[test]
    fn main_knob_value_lists_match_the_requested_ranges() {
        assert_eq!((UNIT_VALUES[0], UNIT_VALUES[100]), (0.0, 1.0));
        assert!(
            UNIT_VALUES
                .windows(2)
                .all(|pair| (pair[1] - pair[0] - 0.01).abs() < 1e-12)
        );
        assert_eq!(MATRIX_VALUES.len(), 201);
        assert_eq!(
            (MATRIX_VALUES[0], MATRIX_VALUES[100], MATRIX_VALUES[200]),
            (-1.0, 0.0, 1.0)
        );
        assert!(
            MATRIX_VALUES
                .windows(2)
                .all(|pair| (pair[1] - pair[0] - 0.01).abs() < 1e-12)
        );
        assert_eq!(
            (PITCH_VALUES[0], PITCH_VALUES[6400], PITCH_VALUES[12800]),
            (-64.0, 0.0, 64.0)
        );
        assert!(
            PITCH_VALUES
                .windows(2)
                .all(|pair| (pair[1] - pair[0] - 0.01).abs() < 1e-12)
        );
        assert_eq!(
            [
                ENVELOPE_VALUES[0],
                ENVELOPE_VALUES[40],
                ENVELOPE_VALUES[90],
                ENVELOPE_VALUES[180],
                ENVELOPE_VALUES[270],
                ENVELOPE_VALUES[360]
            ],
            [0.001, 0.005, 0.01, 0.1, 1.0, 10.0]
        );
        for decade in 0..4 {
            let step = 0.0001 * 10_f64.powi(decade);
            for pair in ENVELOPE_VALUES[decade as usize * 90..=decade as usize * 90 + 90].windows(2)
            {
                assert!((pair[1] - pair[0] - step).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn main_tab_envelope_knob_uses_the_non_linear_value_list() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let size = egui::vec2(1040.0, 900.0);
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(&context, &state, size, &mut tab, vec![]);
        let carrier_count = output
            .shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape, egui::Shape::Circle(circle) if circle.radius == 14.0)
            })
            .count();
        assert_eq!(carrier_count, 4);
        let attack = text_position(&output, "Attack") + egui::vec2(5.0, -40.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: attack,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        render_layout(
            &context,
            &state,
            size,
            &mut tab,
            vec![egui::Event::PointerMoved(attack), button(true)],
        );
        render_layout(&context, &state, size, &mut tab, vec![button(false)]);
        render_layout(
            &context,
            &state,
            size,
            &mut tab,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert!((state.params().env0_attack.read() - 0.0051).abs() < 1e-7);
        assert!((state.params().env1_attack.read() - 0.005).abs() < 1e-7);

        let tune = text_position(&output, "Tune") + egui::vec2(5.0, -40.0);
        let tune_button = |pressed| egui::Event::PointerButton {
            pos: tune,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        render_layout(
            &context,
            &state,
            size,
            &mut tab,
            vec![egui::Event::PointerMoved(tune), tune_button(true)],
        );
        render_layout(&context, &state, size, &mut tab, vec![tune_button(false)]);
        render_layout(
            &context,
            &state,
            size,
            &mut tab,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert!((state.params().tune_pitch_0.read() - 0.01).abs() < 1e-5);
        assert_eq!(state.params().modulator_amplitude_0.read(), 1.0);
    }

    #[test]
    fn tabs_show_their_controls_and_switch_back() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let size = egui::vec2(1040.0, 900.0);
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());

        let op0 = text_position(&output, "Operator 0");
        let op1 = text_position(&output, "Operator 1");
        let op3 = text_position(&output, "Operator 3");
        let env0 = text_position(&output, "Envelope 0");
        let env1 = text_position(&output, "Envelope 1");
        let env2 = text_position(&output, "Envelope 2");
        let env3 = text_position(&output, "Envelope 3");
        let spiral = text_position(&output, "Live Operator Pitch Spiral");
        let master = text_position(&output, "Master");

        assert!(op0.x < env0.x && env0.x < spiral.x);
        assert!(op0.y < op1.y && op1.y < op3.y);
        assert!(env0.y < env1.y && env1.y < env2.y && env2.y < env3.y);
        assert!(master.y > op3.y && master.y > env3.y && master.y > spiral.y);
        assert!(!has_text(&output, "Modulation Matrix"));

        let matrix_button = text_position(&output, "Matrix") + egui::vec2(4.0, 4.0);
        let matrix_output = click_tab(&context, &state, size, &mut tab, matrix_button);
        assert_eq!(tab, EditorTab::Matrix);
        assert!(has_text(&matrix_output, "Modulation Matrix"));
        assert!(!has_text(&matrix_output, "Operator Controls"));
        assert!(!has_text(&matrix_output, "Master"));
        assert!(!has_text(&matrix_output, "Live Operator Pitch Spiral"));

        let main_button = text_position(&matrix_output, "Main") + egui::vec2(4.0, 4.0);
        let main_output = click_tab(&context, &state, size, &mut tab, main_button);
        assert_eq!(tab, EditorTab::Main);
        assert!(has_text(&main_output, "Operator Controls"));
        assert!(has_text(&main_output, "Master"));
        assert!(!has_text(&main_output, "Modulation Matrix"));
        assert!(output.shapes.iter().all(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) =>
                !shape.galley.job.text.contains("use of Widget ID")
                    && !shape.galley.job.text.contains("use of ScrollArea ID"),
            _ => true,
        }));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_tab_toggles_the_sequencer() {
        use std::sync::atomic::Ordering;

        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let size = egui::vec2(1040.0, 900.0);
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());
        let debug_button = text_position(&output, "Debug") + egui::vec2(4.0, 4.0);
        let debug_output = click_tab(&context, &state, size, &mut tab, debug_button);
        assert_eq!(tab, EditorTab::Debug);
        assert!(
            !state
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );
        let checkbox = text_position(&debug_output, "Enable MIDI sequencer") + egui::vec2(4.0, 4.0);
        click_tab(&context, &state, size, &mut tab, checkbox);
        assert!(
            state
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );
        click_tab(&context, &state, size, &mut tab, checkbox);
        assert!(
            !state
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn release_editor_has_no_debug_tab() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(
            &context,
            &state,
            egui::vec2(1040.0, 900.0),
            &mut tab,
            Vec::new(),
        );
        assert!(!has_text(&output, "Debug"));
    }

    #[test]
    fn envelope_knobs_use_their_envelope_colors() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(
            &context,
            &state,
            egui::vec2(1040.0, 900.0),
            &mut tab,
            Vec::new(),
        );

        for color in (0..4).map(assignment::envelope_color) {
            assert!(output.shapes.iter().any(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Path(path)
                        if matches!(
                            path.stroke.color,
                            egui::epaint::ColorMode::Solid(actual) if actual == color
                        )
                )
            }));
        }
    }

    #[test]
    fn operator_and_carrier_knobs_are_ordered_and_edit_their_own_parameters() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let size = egui::vec2(1040.0, 900.0);
        let mut tab = EditorTab::Main;
        render_layout(&context, &state, size, &mut tab, Vec::new());
        let (output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());
        let positions = |label: &str| -> Vec<egui::Pos2> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(shape) if shape.galley.job.text == label => Some(shape.pos),
                    _ => None,
                })
                .collect()
        };
        let tunes = positions("Tune");
        let octaves = positions("Octave");
        let mods = positions("Mod");
        assert_eq!((mods.len(), tunes.len(), octaves.len()), (4, 4, 4));
        let operator_ids = [
            [P::ModulatorAmplitude0, P::TunePitch0, P::OctaveUp0],
            [P::ModulatorAmplitude1, P::TunePitch1, P::OctaveUp1],
            [P::ModulatorAmplitude2, P::TunePitch2, P::OctaveUp2],
            [P::ModulatorAmplitude3, P::TunePitch3, P::OctaveUp3],
        ];
        let mut controls = Vec::new();
        for operator in 0..4 {
            assert!(tunes[operator].x < octaves[operator].x);
            assert!(octaves[operator].x < mods[operator].x);
            assert!((mods[operator].y - tunes[operator].y).abs() < 1.0);
            assert!((mods[operator].y - octaves[operator].y).abs() < 1.0);
            for (position, id) in [mods[operator], tunes[operator], octaves[operator]]
                .into_iter()
                .zip(operator_ids[operator])
            {
                controls.push((position, id));
            }
        }
        let carriers = [("Master", P::MasterVolume)];
        let mut previous_x = f32::NEG_INFINITY;
        for (label, id) in carriers {
            let position = text_position(&output, label);
            assert!(position.x > previous_x);
            assert!(position.y > mods[3].y);
            previous_x = position.x;
            controls.push((position, id));
        }

        for (position, target) in &controls {
            let before: Vec<_> = controls
                .iter()
                .map(|(_, id)| state.get_param(*id))
                .collect();
            let start = *position + egui::vec2(5.0, -40.0);
            let end = start
                + egui::vec2(
                    0.0,
                    if state.get_param(*target) >= 0.9 {
                        25.0
                    } else {
                        -25.0
                    },
                );
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            render_layout(
                &context,
                &state,
                size,
                &mut tab,
                vec![egui::Event::PointerMoved(start)],
            );
            render_layout(&context, &state, size, &mut tab, vec![button(start, true)]);
            render_layout(
                &context,
                &state,
                size,
                &mut tab,
                vec![egui::Event::PointerMoved(end)],
            );
            render_layout(&context, &state, size, &mut tab, vec![button(end, false)]);
            for (index, (_, id)) in controls.iter().enumerate() {
                if id == target {
                    assert_ne!(
                        state.get_param(*id),
                        before[index],
                        "{id:?}: start {start:?}, changed {:?}",
                        controls
                            .iter()
                            .zip(&before)
                            .filter(|((_, id), old)| state.get_param(*id) != **old)
                            .map(|((_, id), _)| *id)
                            .collect::<Vec<_>>()
                    );
                } else {
                    assert_eq!(state.get_param(*id), before[index], "{id:?}");
                }
            }
        }
    }

    #[test]
    fn operator_knob_active_trace_uses_its_operator_color() {
        let (params, state, _) = test_support::test_context();
        params.tune_pitch_2.set_value(1.0);
        let color = assignment::operator_color(2);
        let output = egui::Context::default().run_ui(Default::default(), |ui| {
            operator_knob(
                ui,
                &state,
                P::TunePitch2,
                "Tune",
                MainKnobRange::Pitch,
                2,
                None,
            );
        });

        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Path(path)
                if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(actual) if actual == color)
        )));
    }

    #[test]
    fn knob_presets_apply_fractional_arc_only_to_pitch_and_tune_amounts() {
        use crate::operator_coordinates::CoordinateMode;

        let context = egui::Context::default();
        let _output = context.run_ui(Default::default(), |ui| {
            let pitch = main_knob_spec(ui, MainKnobRange::Pitch, None);
            assert_eq!(pitch.arcs().len(), 2);
            assert_eq!(pitch.style.value_format, widgets::ValueFormat::Decimals(2));
            let unit = main_knob_spec(ui, MainKnobRange::Unit, None);
            assert_eq!(unit.arcs().len(), 1);
            assert_eq!(unit.style.value_format, widgets::ValueFormat::Host);

            let tune_color = egui::Color32::RED;
            let tune =
                amount_knob_spec(ui, CoordinateMode::TuneOctave, assignment::TUNE, tune_color);
            assert_eq!(tune.arcs().len(), 2);
            assert_eq!(tune.style.value_format, widgets::ValueFormat::Decimals(2));
            assert_eq!(tune.style.active_arc_color, tune_color);

            let octave = amount_knob_spec(
                ui,
                CoordinateMode::TuneOctave,
                assignment::OCTAVE,
                tune_color,
            );
            assert_eq!(octave.arcs().len(), 1);
            assert_eq!(octave.style.value_format, widgets::ValueFormat::Host);

            let xy_tune = amount_knob_spec(ui, CoordinateMode::Xy, assignment::TUNE, tune_color);
            assert_eq!(xy_tune.arcs().len(), 1);
            assert_eq!(xy_tune.style.value_format, widgets::ValueFormat::Host);
        });
    }

    #[test]
    fn assigned_main_knob_shows_clamped_live_modulation() {
        use crate::visualization::PitchSnapshotFrame;

        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        state.params().tune_pitch_0.set_value(64.0);
        state
            .params()
            .set_assignment_flag(0, 0, assignment::TUNE, true);
        state.params().pitch_snapshot.publish(&PitchSnapshotFrame {
            displayed_voice: Some(0),
            active_voices: [
                true, false, false, false, false, false, false, false, false, false, false, false,
                false, false, false, false,
            ],
            first_coordinate_modulations: [128.0, 0.0, 0.0, 0.0],
            ..PitchSnapshotFrame::default()
        });
        let mut tab = EditorTab::Main;
        let (output, _) = render_layout(
            &context,
            &state,
            egui::vec2(1040.0, 900.0),
            &mut tab,
            Vec::new(),
        );

        let secondary = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == egui::Color32::WHITE =>
                {
                    Some(points)
                }
                _ => None,
            })
            .expect("assigned knob secondary needle");
        assert!(secondary[1].x > secondary[0].x);
        assert!(secondary[1].y > secondary[0].y);
    }

    #[test]
    fn narrow_editor_can_scroll_to_spiral_and_bottom_controls() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let size = egui::vec2(340.0, 240.0);
        let mut tab = EditorTab::Main;
        let (_, scroll_id) = render_layout(&context, &state, size, &mut tab, Vec::new());
        let mut scroll = egui::scroll_area::State::load(&context, scroll_id).unwrap();
        scroll.offset = egui::vec2(250.0, 0.0);
        scroll.store(&context, scroll_id);
        let (spiral_output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());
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
        render_layout(&context, &state, size, &mut tab, Vec::new());
        let (bottom_output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());
        let master = text_position(&bottom_output, "Master");
        assert!((0.0..size.y).contains(&master.y));

        tab = EditorTab::Matrix;
        let (_, matrix_scroll_id) = render_layout(&context, &state, size, &mut tab, Vec::new());
        assert_ne!(scroll_id, matrix_scroll_id);
        let mut matrix_scroll = egui::scroll_area::State::load(&context, matrix_scroll_id).unwrap();
        matrix_scroll.offset = egui::vec2(5000.0, 0.0);
        matrix_scroll.store(&context, matrix_scroll_id);
        render_layout(&context, &state, size, &mut tab, Vec::new());
        let (matrix_output, _) = render_layout(&context, &state, size, &mut tab, Vec::new());
        let far_column = text_position(&matrix_output, "Op 3\nOctave");
        assert!((0.0..size.x).contains(&far_column.x));
        assert!((0.0..size.y).contains(&far_column.y));
    }

    #[test]
    fn modulation_matrix_maps_only_existing_controls_to_their_destinations() {
        let routing = [
            [
                (P::Route0To0Tune, P::Route0To0Octave),
                (P::Route0To1Tune, P::Route0To1Octave),
                (P::Route0To2Tune, P::Route0To2Octave),
                (P::Route0To3Tune, P::Route0To3Octave),
            ],
            [
                (P::Route1To0Tune, P::Route1To0Octave),
                (P::Route1To1Tune, P::Route1To1Octave),
                (P::Route1To2Tune, P::Route1To2Octave),
                (P::Route1To3Tune, P::Route1To3Octave),
            ],
            [
                (P::Route2To0Tune, P::Route2To0Octave),
                (P::Route2To1Tune, P::Route2To1Octave),
                (P::Route2To2Tune, P::Route2To2Octave),
                (P::Route2To3Tune, P::Route2To3Octave),
            ],
            [
                (P::Route3To0Tune, P::Route3To0Octave),
                (P::Route3To1Tune, P::Route3To1Octave),
                (P::Route3To2Tune, P::Route3To2Octave),
                (P::Route3To3Tune, P::Route3To3Octave),
            ],
        ];
        let carriers = [
            [
                P::Env0Op0Carrier,
                P::Env0Op1Carrier,
                P::Env0Op2Carrier,
                P::Env0Op3Carrier,
            ],
            [
                P::Env1Op0Carrier,
                P::Env1Op1Carrier,
                P::Env1Op2Carrier,
                P::Env1Op3Carrier,
            ],
            [
                P::Env2Op0Carrier,
                P::Env2Op1Carrier,
                P::Env2Op2Carrier,
                P::Env2Op3Carrier,
            ],
            [
                P::Env3Op0Carrier,
                P::Env3Op1Carrier,
                P::Env3Op2Carrier,
                P::Env3Op3Carrier,
            ],
        ];
        let modulators = [
            [
                P::Env0Op0Modulator,
                P::Env0Op1Modulator,
                P::Env0Op2Modulator,
                P::Env0Op3Modulator,
            ],
            [
                P::Env1Op0Modulator,
                P::Env1Op1Modulator,
                P::Env1Op2Modulator,
                P::Env1Op3Modulator,
            ],
            [
                P::Env2Op0Modulator,
                P::Env2Op1Modulator,
                P::Env2Op2Modulator,
                P::Env2Op3Modulator,
            ],
            [
                P::Env3Op0Modulator,
                P::Env3Op1Modulator,
                P::Env3Op2Modulator,
                P::Env3Op3Modulator,
            ],
        ];
        let tunes = [
            [
                P::Env0Op0Tune,
                P::Env0Op1Tune,
                P::Env0Op2Tune,
                P::Env0Op3Tune,
            ],
            [
                P::Env1Op0Tune,
                P::Env1Op1Tune,
                P::Env1Op2Tune,
                P::Env1Op3Tune,
            ],
            [
                P::Env2Op0Tune,
                P::Env2Op1Tune,
                P::Env2Op2Tune,
                P::Env2Op3Tune,
            ],
            [
                P::Env3Op0Tune,
                P::Env3Op1Tune,
                P::Env3Op2Tune,
                P::Env3Op3Tune,
            ],
        ];
        let octaves = [
            [
                P::Env0Op0Octave,
                P::Env0Op1Octave,
                P::Env0Op2Octave,
                P::Env0Op3Octave,
            ],
            [
                P::Env1Op0Octave,
                P::Env1Op1Octave,
                P::Env1Op2Octave,
                P::Env1Op3Octave,
            ],
            [
                P::Env2Op0Octave,
                P::Env2Op1Octave,
                P::Env2Op2Octave,
                P::Env2Op3Octave,
            ],
            [
                P::Env3Op0Octave,
                P::Env3Op1Octave,
                P::Env3Op2Octave,
                P::Env3Op3Octave,
            ],
        ];
        for (row, (_, cells)) in MODULATION_ROWS.iter().enumerate() {
            for operator in 0..4 {
                if row < 4 {
                    assert_eq!(cells[4 * operator], None);
                    assert_eq!(cells[4 * operator + 1], None);
                    assert_eq!(cells[4 * operator + 2], Some(routing[row][operator].0));
                    assert_eq!(cells[4 * operator + 3], Some(routing[row][operator].1));
                } else {
                    assert_eq!(cells[4 * operator], Some(carriers[row - 4][operator]));
                    assert_eq!(cells[4 * operator + 1], Some(modulators[row - 4][operator]));
                    assert_eq!(cells[4 * operator + 2], Some(tunes[row - 4][operator]));
                    assert_eq!(cells[4 * operator + 3], Some(octaves[row - 4][operator]));
                }
            }
        }
    }

    #[test]
    fn matrix_amount_knobs_use_destination_unit_steps_for_the_active_mode() {
        use crate::plugin::OperatorCoordinateMode;

        assert_eq!(
            (TUNE_AMOUNT_VALUES[0], TUNE_AMOUNT_VALUES[12800]),
            (-128.0, 0.0)
        );
        assert_eq!(TUNE_AMOUNT_VALUES[25600], 128.0);
        assert!(
            TUNE_AMOUNT_VALUES
                .windows(2)
                .all(|pair| (pair[1] - pair[0] - 0.01).abs() < 1e-9)
        );
        assert_eq!(
            (XY_AMOUNT_VALUES[0], XY_AMOUNT_VALUES[10640]),
            (-532.0, 532.0)
        );

        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let press_arrow_up_on = |point: egui::Pos2| {
            let button = |pressed| egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            render_matrix(
                &context,
                &state,
                vec![egui::Event::PointerMoved(point), button(true)],
            );
            render_matrix(&context, &state, vec![button(false)]);
            render_matrix(
                &context,
                &state,
                vec![egui::Event::Key {
                    key: egui::Key::ArrowUp,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                }],
            );
        };
        let knob_centers = |output: &egui::FullOutput| -> Vec<egui::Pos2> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::LineSegment { points, .. } => Some(points[0]),
                    _ => None,
                })
                .collect()
        };

        render_matrix(&context, &state, Vec::new());
        // The first source row's tune cell for destination operator 2.
        let output = render_matrix(&context, &state, Vec::new());
        let tune_cell = knob_centers(&output)[12];
        let has_active_trace = output.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Path(path)
                    if matches!(
                        path.stroke.color,
                        egui::epaint::ColorMode::Solid(color)
                            if color == assignment::operator_color(1)
                    )
                    && path
                        .points
                        .iter()
                        .all(|point| point.distance(tune_cell) < 16.0)
            )
        });
        assert!(
            !has_active_trace,
            "a zero Tune assignment must not paint a colored trace"
        );
        press_arrow_up_on(tune_cell);
        // Host values are normalized f32 values, so plain readbacks are approximate.
        assert!((state.params().route_1_to_2_tune.read() - 0.01).abs() < 1e-4);
        assert_eq!(state.params().route_1_to_2_x.read(), 0.0);

        state
            .params()
            .coordinate_mode_2
            .set_value(OperatorCoordinateMode::Xy);
        render_matrix(&context, &state, Vec::new());
        let x_cell = knob_centers(&render_matrix(&context, &state, Vec::new()))[12];
        press_arrow_up_on(x_cell);
        assert!((state.params().route_1_to_2_x.read() - 0.1).abs() < 1e-3);
        assert!((state.params().route_1_to_2_tune.read() - 0.01).abs() < 1e-4);
    }

    #[test]
    fn matrix_assignment_traces_use_the_source_colors() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        state.params().route_0_to_1_tune.set_value(0.5);
        state.params().env2_op3_octave.set_value(0.5);

        let output = render_matrix(&context, &state, Vec::new());
        let has_trace = |color| {
            output.shapes.iter().any(|clipped| {
                matches!(
                    &clipped.shape,
                    egui::Shape::Path(path)
                        if matches!(
                            path.stroke.color,
                            egui::epaint::ColorMode::Solid(actual) if actual == color
                        )
                )
            })
        };

        assert!(has_trace(assignment::operator_color(0)));
        assert!(has_trace(assignment::envelope_color(2)));
    }

    #[test]
    fn matrix_renders_96_knobs_and_edits_only_supported_cells() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        render_matrix(&context, &state, Vec::new());
        let output = render_matrix(&context, &state, Vec::new());
        let points: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::LineSegment { points, .. } => Some(points[0]),
                _ => None,
            })
            .collect();
        assert_eq!(points.len(), 96);

        for operator in 0..4 {
            assert!(points[32 + operator * 4].x < points[operator * 2].x);
            assert!(points[32 + operator * 4].y > points[operator * 2].y);
            if operator < 3 {
                assert!(points[operator * 2 + 1].x < points[(operator + 1) * 2].x);
            }
        }

        let ids: Vec<_> = MODULATION_ROWS
            .iter()
            .flat_map(|(_, cells)| cells.iter().flatten().copied())
            .collect();
        let before: Vec<_> = ids.iter().map(|id| state.get_param(*id)).collect();
        drag_matrix_cell(&context, &state, egui::pos2(points[32].x, points[0].y));
        assert_eq!(
            before,
            ids.iter()
                .map(|id| state.get_param(*id))
                .collect::<Vec<_>>()
        );

        drag_matrix_cell(&context, &state, points[12]);
        drag_matrix_cell(&context, &state, points[13]);
        drag_matrix_cell(&context, &state, points[36]);
        drag_matrix_cell(&context, &state, points[37]);
        drag_matrix_cell(&context, &state, points[38]);
        drag_matrix_cell(&context, &state, points[39]);
        drag_matrix_cell(&context, &state, points[64]);
        drag_matrix_cell(&context, &state, points[80]);
        for (index, id) in ids.iter().copied().enumerate() {
            let current = state.get_param(id);
            if matches!(
                id,
                P::Route1To2Tune
                    | P::Route1To2Octave
                    | P::Env0Op1Carrier
                    | P::Env0Op1Modulator
                    | P::Env0Op1Tune
                    | P::Env0Op1Octave
                    | P::Env2Op0Carrier
                    | P::Env3Op0Carrier
            ) {
                assert_ne!(current, before[index], "{id:?}");
            } else {
                assert_eq!(current, before[index]);
            }
        }
    }
}
