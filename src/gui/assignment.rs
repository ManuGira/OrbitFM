//! Drag-and-drop shortcuts for assigning modulation sources to operator knobs.
//!
//! Widgets register their screen rectangles while the Main tab is laid out;
//! [`finish`] then resolves drops, highlights, connection lines and the
//! mini-knob popup once every rectangle is known.

use super::{Ctx, amount_knob_spec, theme, widgets};
use crate::dsp::destination::{DestinationId, ModulationSource};
use crate::dsp::operator_pitch::OPERATOR_COUNT;
use crate::plugin::bindings;
use truce::core::editor::PluginContextReadF32;
use truce::prelude::*;

pub(super) const ENVELOPES: usize = 4;
const OPERATORS: usize = OPERATOR_COUNT;
const SQUARE_SIZE: f32 = 18.0;
const MINI_KNOB_SCALE: f32 = 0.7;
const HIGHLIGHT_MARGIN: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub operator: usize,
    pub destination: DestinationId,
}

pub(super) fn envelope_color(envelope: usize) -> egui::Color32 {
    theme::ENVELOPE_COLORS[envelope]
}

pub(super) fn operator_color(operator: usize) -> egui::Color32 {
    theme::OPERATOR_COLORS[operator]
}

fn source_color(source: ModulationSource) -> egui::Color32 {
    match source {
        ModulationSource::Envelope(index) => envelope_color(index),
        ModulationSource::Operator(index) => operator_color(index),
    }
}

fn supports(source: ModulationSource, target: Target) -> bool {
    target.operator < OPERATOR_COUNT && source.supports(target.destination)
}

fn assignment_param(
    source: ModulationSource,
    target: Target,
) -> crate::plugin::OrbitFmParamsParamId {
    bindings::amount_param(source, target.operator, target.destination)
        .expect("supported assignment target")
}

/// Active amounts always count as assigned, so older states and host
/// automation stay visible; the flag distinguishes an assigned zero amount.
fn is_assigned(state: &Ctx, source: ModulationSource, target: Target) -> bool {
    if !supports(source, target) {
        return false;
    }
    let flag = state
        .params()
        .assignment_flag(source, target.operator, target.destination);
    flag || state.get_param_plain(assignment_param(source, target)) != 0.0
}

pub(super) fn target_has_assignment(state: &Ctx, target: Target) -> bool {
    sources().any(|source| is_assigned(state, source, target))
}

fn set_flag(state: &Ctx, source: ModulationSource, target: Target, assigned: bool) {
    state
        .params()
        .set_assignment_flag(source, target.operator, target.destination, assigned)
}

fn assign(state: &Ctx, source: ModulationSource, target: Target) {
    set_flag(state, source, target, true);
}

fn unassign(state: &Ctx, source: ModulationSource, target: Target) {
    set_flag(state, source, target, false);
    let id: u32 = assignment_param(source, target).into();
    let zero = state
        .params()
        .param_infos()
        .into_iter()
        .find(|info| info.id == id)
        .map(|info| info.range.normalize(0.0))
        .expect("assignment parameter must exist");
    state.automate(id, zero);
}

#[derive(Clone, Default)]
struct Frame {
    targets: Vec<(egui::Rect, Target)>,
    squares: [Option<egui::Rect>; ENVELOPES],
    operator_squares: [Option<egui::Rect>; OPERATORS],
    hovered_square: Option<ModulationSource>,
    dragging: Option<ModulationSource>,
    released: Option<ModulationSource>,
}

#[derive(Clone, Copy, Default)]
struct Popup {
    target: Option<Target>,
    rect: Option<egui::Rect>,
    keep_open: bool,
}

#[derive(Clone, Copy, Default)]
struct MiniHover(Option<ModulationSource>);

fn frame_id() -> egui::Id {
    egui::Id::new("orbitfm.assignment.frame")
}

fn with_frame<R>(ctx: &egui::Context, edit: impl FnOnce(&mut Frame) -> R) -> R {
    ctx.data_mut(|data| edit(data.get_temp_mut_or_default::<Frame>(frame_id())))
}

/// Starts a new layout pass; call before registering any widget.
pub(super) fn begin(ctx: &egui::Context) {
    with_frame(ctx, |frame| *frame = Frame::default());
}

pub(super) fn register_target(ctx: &egui::Context, rect: egui::Rect, target: Target) {
    with_frame(ctx, |frame| frame.targets.push((rect, target)));
}

/// True while a mini-knob of this envelope is hovered (as of the last frame).
pub(super) fn is_highlighted(ctx: &egui::Context, envelope: usize) -> bool {
    ctx.data(|data| data.get_temp::<MiniHover>(egui::Id::new("orbitfm.assignment.mini_hover")))
        .unwrap_or_default()
        .0
        == Some(ModulationSource::Envelope(envelope))
}

pub(super) fn is_operator_highlighted(ctx: &egui::Context, operator: usize) -> bool {
    ctx.data(|data| data.get_temp::<MiniHover>(egui::Id::new("orbitfm.assignment.mini_hover")))
        .unwrap_or_default()
        .0
        == Some(ModulationSource::Operator(operator))
}

/// Colored drag handle; dropping it on an operator knob assigns the envelope.
pub(super) fn envelope_square(ui: &mut egui::Ui, envelope: usize) {
    source_square(ui, ModulationSource::Envelope(envelope));
}

pub(super) fn operator_square(ui: &mut egui::Ui, operator: usize) {
    source_square(ui, ModulationSource::Operator(operator));
}

fn source_square(ui: &mut egui::Ui, source: ModulationSource) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(SQUARE_SIZE, SQUARE_SIZE),
        egui::Sense::click_and_drag(),
    );
    let active = response.hovered() || response.dragged();
    let highlighted = match source {
        ModulationSource::Envelope(index) => is_highlighted(ui.ctx(), index),
        ModulationSource::Operator(index) => is_operator_highlighted(ui.ctx(), index),
    };
    let stroke = if active || highlighted {
        egui::Stroke::new(2.0_f32, ui.visuals().strong_text_color())
    } else {
        egui::Stroke::NONE
    };
    ui.painter().rect(
        rect,
        3.0,
        source_color(source),
        stroke,
        egui::StrokeKind::Outside,
    );
    response.clone().on_hover_cursor(egui::CursorIcon::Grab);
    with_frame(ui.ctx(), |frame| {
        match source {
            ModulationSource::Envelope(index) => frame.squares[index] = Some(rect),
            ModulationSource::Operator(index) => frame.operator_squares[index] = Some(rect),
        }
        if response.dragged() {
            frame.dragging = Some(source);
        } else if response.hovered() {
            frame.hovered_square = Some(source);
        }
        if response.drag_stopped() {
            frame.released = Some(source);
        }
    });
}

/// The carrier has no base knob; this slot is its drop target and hover anchor.
pub(super) fn carrier_slot(ui: &mut egui::Ui, operator: usize) {
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(38.0, 56.0), egui::Sense::hover());
        let center = egui::pos2(rect.center().x, rect.top() + 17.0);
        ui.painter().circle_stroke(
            center,
            14.0,
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.fg_stroke.color),
        );
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            "env",
            egui::FontId::proportional(9.0),
            ui.visuals().weak_text_color(),
        );
        ui.label(egui::RichText::new(DestinationId::Carrier.metadata().panel_label).small());
        register_target(
            ui.ctx(),
            egui::Rect::from_center_size(center, egui::vec2(38.0, 34.0)),
            Target {
                operator,
                destination: DestinationId::Carrier,
            },
        );
    });
}

fn target_at(frame: &Frame, position: Option<egui::Pos2>) -> Option<(egui::Rect, Target)> {
    let position = position?;
    frame
        .targets
        .iter()
        .copied()
        .find(|(rect, _)| rect.contains(position))
}

/// Resolves the registered widgets of this frame; call after the Main tab layout.
pub(super) fn finish(ctx: &egui::Context, state: &Ctx) {
    let frame = with_frame(ctx, |frame| frame.clone());
    let pointer = ctx.pointer_latest_pos();

    if let Some(source) = frame.released
        && let Some((_, target)) = target_at(&frame, pointer)
        && supports(source, target)
        && !is_assigned(state, source, target)
    {
        assign(state, source, target);
    }

    if let Some(source) = frame.dragging.or(frame.hovered_square) {
        paint_connections(ctx, state, &frame, source, pointer);
    }

    let hovered_source = show_popup(ctx, state, &frame, pointer);
    ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::new("orbitfm.assignment.mini_hover"),
            MiniHover(hovered_source),
        )
    });
}

fn paint_connections(
    ctx: &egui::Context,
    state: &Ctx,
    frame: &Frame,
    source: ModulationSource,
    pointer: Option<egui::Pos2>,
) {
    let square = match source {
        ModulationSource::Envelope(index) => frame.squares[index],
        ModulationSource::Operator(index) => frame.operator_squares[index],
    };
    let Some(square) = square else {
        return;
    };
    let color = source_color(source);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("orbitfm.assignment.overlay"),
    ));
    for &(rect, target) in &frame.targets {
        if !supports(source, target) {
            continue;
        }
        painter.rect_stroke(
            rect.expand(HIGHLIGHT_MARGIN),
            4.0,
            egui::Stroke::new(1.5_f32, color),
            egui::StrokeKind::Outside,
        );
        if is_assigned(state, source, target) {
            painter.line_segment(
                [square.center(), rect.center()],
                egui::Stroke::new(2.0_f32, color),
            );
        }
    }
    if frame.dragging == Some(source)
        && let Some(pointer) = pointer
    {
        painter.line_segment(
            [square.center(), pointer],
            egui::Stroke::new(2.0_f32, color.gamma_multiply(0.6)),
        );
    }
}

/// Shows mini-knobs for the hovered assigned knob and reports their hovered source.
fn show_popup(
    ctx: &egui::Context,
    state: &Ctx,
    frame: &Frame,
    pointer: Option<egui::Pos2>,
) -> Option<ModulationSource> {
    let popup_id = egui::Id::new("orbitfm.assignment.popup");
    let previous = ctx
        .data(|data| data.get_temp::<Popup>(popup_id))
        .unwrap_or_default();
    let in_previous_popup = previous
        .rect
        .zip(pointer)
        .is_some_and(|(rect, pointer)| rect.expand(2.0).contains(pointer));
    let kept = previous
        .target
        .filter(|_| frame.dragging.is_none() && (previous.keep_open || in_previous_popup));
    let hovered = target_at(frame, pointer)
        .map(|(_, target)| target)
        .filter(|&target| {
            frame.dragging.is_none() && sources().any(|source| is_assigned(state, source, target))
        });
    let mut next = Popup::default();
    let mut hovered_source = None;
    if let Some(target) = kept.or(hovered)
        && let Some(&(anchor, _)) = frame.targets.iter().find(|(_, t)| *t == target)
    {
        let response = egui::Area::new(popup_id.with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom())
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for source in sources() {
                            if is_assigned(state, source, target) {
                                mini_knob(
                                    ui,
                                    state,
                                    source,
                                    target,
                                    &mut next,
                                    &mut hovered_source,
                                );
                            }
                        }
                    });
                });
            });
        next.target = Some(target);
        next.rect = Some(response.response.rect);
    }
    ctx.data_mut(|data| data.insert_temp(popup_id, next));
    hovered_source
}

fn sources() -> impl Iterator<Item = ModulationSource> {
    ModulationSource::ALL.into_iter()
}

fn mini_knob(
    ui: &mut egui::Ui,
    state: &Ctx,
    source: ModulationSource,
    target: Target,
    popup: &mut Popup,
    hovered_source: &mut Option<ModulationSource>,
) {
    let spec = amount_knob_spec(ui, target.destination, source_color(source));
    ui.vertical(|ui| {
        let response = ui.add(
            widgets::Knob::new(
                state,
                assignment_param(source, target),
                spec.step_scale,
                spec.arcs(),
            )
            .style(spec.style)
            .scale(MINI_KNOB_SCALE),
        );
        let label = match source {
            ModulationSource::Envelope(index) => format!("Env {index}"),
            ModulationSource::Operator(index) => format!("Op {index}"),
        };
        ui.label(egui::RichText::new(label).small());
        if response.hovered() || response.dragged() {
            *hovered_source = Some(source);
        }
        popup.keep_open |= response.dragged();
        let menu = response.context_menu(|ui| {
            if ui.button("Remove assignation").clicked() {
                unassign(state, source, target);
                ui.close();
            }
        });
        popup.keep_open |= menu.is_some();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::{EditorTab, amount_values, editor_contents, refresh, test_support};
    use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

    const SIZE: egui::Vec2 = egui::vec2(1040.0, 900.0);

    fn render(context: &egui::Context, state: &Ctx, events: Vec<egui::Event>) -> egui::FullOutput {
        context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
                events,
                ..Default::default()
            },
            |ui| {
                editor_contents(
                    ui,
                    state,
                    &state.params().pitch_snapshot,
                    &refresh::RefreshState::default(),
                    &mut EditorTab::Main,
                );
            },
        )
    }

    fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn layout(context: &egui::Context, state: &Ctx) -> Frame {
        render(context, state, vec![]);
        with_frame(context, |frame| frame.clone())
    }

    fn target_center(frame: &Frame, operator: usize, destination: DestinationId) -> egui::Pos2 {
        frame
            .targets
            .iter()
            .find(|(_, target)| {
                *target
                    == Target {
                        operator,
                        destination,
                    }
            })
            .expect("registered target")
            .0
            .center()
    }

    fn drag_square(context: &egui::Context, state: &Ctx, envelope: usize, end: egui::Pos2) {
        let frame = layout(context, state);
        let start = frame.squares[envelope].expect("square").center();
        drag_from(context, state, start, end);
    }

    fn drag_operator(context: &egui::Context, state: &Ctx, operator: usize, end: egui::Pos2) {
        let frame = layout(context, state);
        let start = frame.operator_squares[operator]
            .expect("operator square")
            .center();
        drag_from(context, state, start, end);
    }

    fn drag_from(context: &egui::Context, state: &Ctx, start: egui::Pos2, end: egui::Pos2) {
        let primary = egui::PointerButton::Primary;
        render(
            context,
            state,
            vec![
                egui::Event::PointerMoved(start),
                button(start, primary, true),
            ],
        );
        render(context, state, vec![egui::Event::PointerMoved(end)]);
        render(context, state, vec![button(end, primary, false)]);
    }

    fn has_text(output: &egui::FullOutput, text: &str) -> bool {
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(shape) if shape.galley.job.text == text)
        })
    }

    #[test]
    fn dropping_an_envelope_on_a_knob_assigns_it_with_a_zero_amount() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 1,
            destination: DestinationId::Tune,
        };
        let end = target_center(&layout(&context, &state), 1, DestinationId::Tune);
        assert!(!is_assigned(&state, ModulationSource::Envelope(1), target));

        drag_square(&context, &state, 1, end);

        assert!(state.params().assignment_flag(
            ModulationSource::Envelope(1),
            1,
            DestinationId::Tune
        ));
        assert!(is_assigned(&state, ModulationSource::Envelope(1), target));
        assert_eq!(
            state.get_param_plain(assignment_param(ModulationSource::Envelope(1), target)),
            0.0
        );
        assert!(!state.params().assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Tune
        ));
    }

    #[test]
    fn fourth_envelope_can_be_assigned_to_an_operator_control() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 1,
            destination: DestinationId::Tune,
        };
        let end = target_center(&layout(&context, &state), 1, DestinationId::Tune);

        drag_square(&context, &state, 3, end);

        assert!(state.params().assignment_flag(
            ModulationSource::Envelope(3),
            1,
            DestinationId::Tune
        ));
        assert_eq!(state.get_param_plain(P::Env3Op1Tune), 0.0);
        assert!(is_assigned(&state, ModulationSource::Envelope(3), target));
    }

    #[test]
    fn dropping_outside_every_knob_assigns_nothing() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        drag_square(&context, &state, 0, egui::pos2(2.0, SIZE.y - 2.0));
        assert!(
            state
                .params()
                .with_assignment_flags(|flags| flags.is_empty())
        );
    }

    #[test]
    fn mini_knob_value_ranges_match_assignment_destinations() {
        let ends = |destination| {
            let values = amount_values(destination);
            (values[0], values[values.len() - 1])
        };
        assert_eq!(ends(DestinationId::Tune), (-128.0, 128.0));
        assert_eq!(ends(DestinationId::Octave), (-1.0, 1.0));
        assert_eq!(ends(DestinationId::Modulator), (-1.0, 1.0));
        assert_eq!(ends(DestinationId::X), (-532.0, 532.0));
        assert_eq!(ends(DestinationId::Y), (-532.0, 532.0));
    }

    #[test]
    fn zero_tune_assignment_has_no_active_trace() {
        let state = test_support::layout_test_context();
        let source = ModulationSource::Envelope(1);
        let target = Target {
            operator: 2,
            destination: DestinationId::Tune,
        };
        let mut popup = Popup::default();
        let mut hovered_source = None;
        let output = egui::Context::default().run_ui(Default::default(), |ui| {
            mini_knob(ui, &state, source, target, &mut popup, &mut hovered_source);
        });
        let color = source_color(source);

        assert!(!output.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            egui::Shape::Path(path)
                if matches!(
                    path.stroke.color,
                    egui::epaint::ColorMode::Solid(actual) if actual == color
                )
        )));
    }

    #[test]
    fn dropping_on_the_default_assigned_carrier_keeps_its_amount() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let end = target_center(&layout(&context, &state), 0, DestinationId::Carrier);
        drag_square(&context, &state, 0, end);
        let target = Target {
            operator: 0,
            destination: DestinationId::Carrier,
        };
        assert_eq!(
            state.get_param_plain(assignment_param(ModulationSource::Envelope(0), target)),
            1.0
        );
        assert!(!state.params().assignment_flag(
            ModulationSource::Envelope(0),
            0,
            DestinationId::Carrier
        ));
    }

    #[test]
    fn hovering_the_square_connects_only_assigned_knobs() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        state.params().set_assignment_flag(
            ModulationSource::Envelope(1),
            2,
            DestinationId::Octave,
            true,
        );
        let frame = layout(&context, &state);
        let lines = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
                .count()
        };
        let idle = lines(&render(&context, &state, vec![]));
        let square = frame.squares[1].unwrap().center();
        render(&context, &state, vec![egui::Event::PointerMoved(square)]);
        let hovered = lines(&render(&context, &state, vec![]));
        assert_eq!(hovered, idle + 1);

        let other = frame.squares[0].unwrap().center();
        render(&context, &state, vec![egui::Event::PointerMoved(other)]);
        let other_hovered = lines(&render(&context, &state, vec![]));
        // Envelope 0 only drives operator 0's carrier by default.
        assert_eq!(other_hovered, idle + 1);
    }

    #[test]
    fn hovering_an_assigned_knob_lists_mini_knobs_and_highlights_the_envelope() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        state.params().set_assignment_flag(
            ModulationSource::Envelope(1),
            2,
            DestinationId::Tune,
            true,
        );
        let frame = layout(&context, &state);
        let knob = target_center(&frame, 2, DestinationId::Tune);
        let unassigned = target_center(&frame, 3, DestinationId::Tune);

        render(
            &context,
            &state,
            vec![egui::Event::PointerMoved(unassigned)],
        );
        assert!(!has_text(&render(&context, &state, vec![]), "Env 1"));

        render(&context, &state, vec![egui::Event::PointerMoved(knob)]);
        let output = render(&context, &state, vec![]);
        assert!(has_text(&output, "Env 1"));
        assert!(!has_text(&output, "Env 0"));

        let anchor = with_frame(&context, |frame| {
            frame
                .targets
                .iter()
                .find(|(_, t)| t.operator == 2 && t.destination == DestinationId::Tune)
                .unwrap()
                .0
        });
        let mini = anchor.left_bottom() + egui::vec2(12.0, 14.0);
        render(&context, &state, vec![egui::Event::PointerMoved(mini)]);
        render(&context, &state, vec![]);
        assert!(is_highlighted(&context, 1));
        assert!(!is_highlighted(&context, 0));
    }

    #[test]
    fn removing_an_assignment_clears_its_flag_and_amount() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 0,
            destination: DestinationId::Carrier,
        };
        let frame = layout(&context, &state);
        let knob = target_center(&frame, 0, DestinationId::Carrier);
        render(&context, &state, vec![egui::Event::PointerMoved(knob)]);
        render(&context, &state, vec![]);
        let anchor = with_frame(&context, |frame| {
            frame
                .targets
                .iter()
                .find(|(_, t)| t.operator == 0 && t.destination == DestinationId::Carrier)
                .unwrap()
                .0
        });
        let mini = anchor.left_bottom() + egui::vec2(12.0, 14.0);
        let secondary = egui::PointerButton::Secondary;
        render(&context, &state, vec![egui::Event::PointerMoved(mini)]);
        render(&context, &state, vec![button(mini, secondary, true)]);
        render(&context, &state, vec![button(mini, secondary, false)]);
        let output = render(&context, &state, vec![]);
        assert!(has_text(&output, "Remove assignation"));
        let entry = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == "Remove assignation" => {
                    Some(shape.pos + egui::vec2(4.0, 4.0))
                }
                _ => None,
            })
            .unwrap();
        let primary = egui::PointerButton::Primary;
        render(&context, &state, vec![egui::Event::PointerMoved(entry)]);
        render(&context, &state, vec![button(entry, primary, true)]);
        render(&context, &state, vec![button(entry, primary, false)]);
        render(&context, &state, vec![]);

        assert!(!is_assigned(&state, ModulationSource::Envelope(0), target));
        assert_eq!(
            state.get_param_plain(assignment_param(ModulationSource::Envelope(0), target)),
            0.0
        );
    }

    #[test]
    fn assignment_flags_are_saved_with_the_plugin_state() {
        let source = OrbitFmParams::default();
        source.set_assignment_flag(
            ModulationSource::Envelope(1),
            3,
            DestinationId::Modulator,
            true,
        );
        source.set_assignment_flag(
            ModulationSource::Envelope(3),
            3,
            DestinationId::Modulator,
            true,
        );
        let restored = OrbitFmParams::default();
        restored.load_persist(&source.serialize_persist());
        assert!(restored.assignment_flag(
            ModulationSource::Envelope(1),
            3,
            DestinationId::Modulator
        ));
        assert!(restored.assignment_flag(
            ModulationSource::Envelope(3),
            3,
            DestinationId::Modulator
        ));
        assert!(!restored.assignment_flag(
            ModulationSource::Envelope(0),
            3,
            DestinationId::Modulator
        ));
        assert!(!restored.assignment_flag(
            ModulationSource::Envelope(2),
            3,
            DestinationId::Modulator
        ));
    }

    #[test]
    fn each_mode_keeps_its_own_assignment_flags_and_amounts() {
        use crate::plugin::OperatorCoordinateMode;

        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 1,
            destination: DestinationId::Tune,
        };
        let envelope = ModulationSource::Envelope(1);
        let operator = ModulationSource::Operator(2);

        assert_eq!(assignment_param(envelope, target), P::Env1Op1Tune);
        assert_eq!(assignment_param(operator, target), P::Route2To1Tune);
        drag_square(
            &context,
            &state,
            1,
            target_center(&layout(&context, &state), 1, DestinationId::Tune),
        );
        state.params().env1_op1_tune.set_value(12.0);
        assert!(state.params().assignment_flag(
            ModulationSource::Envelope(1),
            1,
            DestinationId::Tune
        ));

        state
            .params()
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::Xy);
        let target_x = Target {
            operator: 1,
            destination: DestinationId::X,
        };
        assert_eq!(assignment_param(envelope, target_x), P::Env1Op1X);
        assert_eq!(assignment_param(operator, target_x), P::Route2To1X);
        assert!(!is_assigned(&state, envelope, target_x));
        drag_square(
            &context,
            &state,
            1,
            target_center(&layout(&context, &state), 1, DestinationId::X),
        );
        assert!(
            state
                .params()
                .assignment_flag(ModulationSource::Envelope(1), 1, DestinationId::X)
        );
        state.params().env1_op1_x.set_value(-200.5);
        assert!(is_assigned(&state, envelope, target_x));
        assert!(!state.params().assignment_flag(
            ModulationSource::Envelope(1),
            1,
            DestinationId::Y
        ));

        // Removing the X assignment leaves the Tune/Octave one untouched.
        unassign(&state, envelope, target_x);
        assert!(!state.params().assignment_flag(
            ModulationSource::Envelope(1),
            1,
            DestinationId::X
        ));
        assert_eq!(state.params().env1_op1_x.read(), 0.0);
        assert!(state.params().assignment_flag(
            ModulationSource::Envelope(1),
            1,
            DestinationId::Tune
        ));
        assert_eq!(state.params().env1_op1_tune.read(), 12.0);

        state
            .params()
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::TuneOctave);
        assert!(is_assigned(&state, envelope, target));

        let second = Target {
            operator: 1,
            destination: DestinationId::Octave,
        };
        assign(&state, operator, second);
        state
            .params()
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::Xy);
        let second_y = Target {
            operator: 1,
            destination: DestinationId::Y,
        };
        assert_eq!(assignment_param(operator, second_y), P::Route2To1Y);
        assert!(!is_assigned(&state, operator, second_y));
        assign(&state, operator, second_y);
        assert!(
            state
                .params()
                .assignment_flag(ModulationSource::Operator(2), 1, DestinationId::Y)
        );
        assert!(state.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Octave
        ));
        unassign(&state, operator, second_y);
        assert!(!state.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Y
        ));
        assert!(state.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Octave
        ));
    }

    #[test]
    fn operator_drop_supports_tune_octave_and_self_routing_but_not_other_targets() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let frame = layout(&context, &state);
        drag_operator(
            &context,
            &state,
            2,
            target_center(&frame, 2, DestinationId::Tune),
        );
        drag_operator(
            &context,
            &state,
            2,
            target_center(&frame, 1, DestinationId::Octave),
        );
        drag_operator(
            &context,
            &state,
            2,
            target_center(&frame, 3, DestinationId::Modulator),
        );
        drag_operator(
            &context,
            &state,
            2,
            target_center(&frame, 3, DestinationId::Carrier),
        );
        assert!(state.params().assignment_flag(
            ModulationSource::Operator(2),
            2,
            DestinationId::Tune
        ));
        assert!(state.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Octave
        ));
        assert!(!state.params().assignment_flag(
            ModulationSource::Operator(2),
            3,
            DestinationId::Tune
        ));
        assert!(!state.params().assignment_flag(
            ModulationSource::Operator(2),
            3,
            DestinationId::Octave
        ));
        assert_eq!(state.get_param_plain(P::Route2To2Tune), 0.0);
        assert_eq!(state.get_param_plain(P::Route2To1Octave), 0.0);

        state
            .params()
            .coordinate_mode_3
            .set_value(crate::plugin::OperatorCoordinateMode::Xy);
        let xy_frame = layout(&context, &state);
        drag_operator(
            &context,
            &state,
            2,
            target_center(&xy_frame, 3, DestinationId::X),
        );
        drag_operator(
            &context,
            &state,
            2,
            target_center(&xy_frame, 3, DestinationId::Y),
        );
        for destination in [DestinationId::X, DestinationId::Y] {
            assert!(
                state
                    .params()
                    .assignment_flag(ModulationSource::Operator(2), 3, destination)
            );
        }
        for destination in [DestinationId::Tune, DestinationId::Octave] {
            assert!(
                !state
                    .params()
                    .assignment_flag(ModulationSource::Operator(2), 3, destination)
            );
        }
    }

    #[test]
    fn operator_assignment_popup_and_removal_preserve_other_sources() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 1,
            destination: DestinationId::Tune,
        };
        state.params().set_assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Tune,
            true,
        );
        state.params().set_assignment_flag(
            ModulationSource::Operator(3),
            1,
            DestinationId::Tune,
            true,
        );
        let knob = target_center(&layout(&context, &state), 1, DestinationId::Tune);
        render(&context, &state, vec![egui::Event::PointerMoved(knob)]);
        let output = render(&context, &state, vec![]);
        assert!(has_text(&output, "Env 0"));
        assert!(has_text(&output, "Op 3"));

        let id: u32 = P::Route3To1Tune.into();
        state.automate(id, 0.75);
        assert_ne!(state.get_param_plain(P::Route3To1Tune), 0.0);
        unassign(&state, ModulationSource::Operator(3), target);
        assert!(!is_assigned(&state, ModulationSource::Operator(3), target));
        assert_eq!(state.get_param_plain(P::Route3To1Tune), 0.0);
        assert!(is_assigned(&state, ModulationSource::Envelope(0), target));
    }

    #[test]
    fn operator_popup_supports_highlight_and_context_menu_removal() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 2,
            destination: DestinationId::Octave,
        };
        let frame = layout(&context, &state);
        let knob = target_center(&frame, 2, DestinationId::Octave);
        drag_operator(&context, &state, 1, knob);
        let id: u32 = P::Route1To2Octave.into();
        state.automate(id, 0.75);
        drag_operator(&context, &state, 1, knob);
        assert_eq!(state.get_param_plain(P::Route1To2Octave), 0.5);

        render(&context, &state, vec![egui::Event::PointerMoved(knob)]);
        let output = render(&context, &state, vec![]);
        assert!(has_text(&output, "Op 1"));
        let anchor = frame
            .targets
            .iter()
            .find(|(_, candidate)| *candidate == target)
            .unwrap()
            .0;
        let mini = anchor.left_bottom() + egui::vec2(12.0, 14.0);
        render(&context, &state, vec![egui::Event::PointerMoved(mini)]);
        render(&context, &state, vec![]);
        assert!(is_operator_highlighted(&context, 1));
        let secondary = egui::PointerButton::Secondary;
        render(&context, &state, vec![button(mini, secondary, true)]);
        render(&context, &state, vec![button(mini, secondary, false)]);
        let output = render(&context, &state, vec![]);
        let entry = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == "Remove assignation" => {
                    Some(shape.pos + egui::vec2(4.0, 4.0))
                }
                _ => None,
            })
            .expect("operator assignment context menu");
        let primary = egui::PointerButton::Primary;
        render(&context, &state, vec![egui::Event::PointerMoved(entry)]);
        render(&context, &state, vec![button(entry, primary, true)]);
        render(&context, &state, vec![button(entry, primary, false)]);
        assert!(!state.params().assignment_flag(
            ModulationSource::Operator(1),
            2,
            DestinationId::Octave
        ));
        assert_eq!(state.get_param_plain(P::Route1To2Octave), 0.0);
    }

    #[test]
    fn operator_automation_is_visible_and_flags_are_persisted() {
        let state = test_support::layout_test_context();
        let target = Target {
            operator: 0,
            destination: DestinationId::Octave,
        };
        let id: u32 = P::Route1To0Octave.into();
        state.automate(id, 0.75);
        assert!(is_assigned(&state, ModulationSource::Operator(1), target));
        assign(&state, ModulationSource::Operator(1), target);
        let restored = OrbitFmParams::default();
        restored.load_persist(&state.params().serialize_persist());
        assert!(restored.assignment_flag(ModulationSource::Operator(1), 0, DestinationId::Octave));
        assert!(!restored.assignment_flag(ModulationSource::Operator(1), 0, DestinationId::Tune));
    }

    #[test]
    fn hovering_operator_draws_connections_for_its_assigned_destinations() {
        let context = egui::Context::default();
        let state = test_support::layout_test_context();
        state.params().set_assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Tune,
            true,
        );
        state.params().set_assignment_flag(
            ModulationSource::Operator(2),
            2,
            DestinationId::Octave,
            true,
        );
        let frame = layout(&context, &state);
        let count_lines = |output: &egui::FullOutput| {
            output
                .shapes
                .iter()
                .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
                .count()
        };
        let idle = count_lines(&render(&context, &state, vec![]));
        let square = frame.operator_squares[2].unwrap().center();
        render(&context, &state, vec![egui::Event::PointerMoved(square)]);
        assert_eq!(count_lines(&render(&context, &state, vec![])), idle + 2);
    }
}
