//! Drag-and-drop shortcut for assigning envelopes to operator knobs.
//!
//! Widgets register their screen rectangles while the Main tab is laid out;
//! [`finish`] then resolves drops, highlights, connection lines and the
//! mini-knob popup once every rectangle is known.

use super::{Ctx, MATRIX_VALUES, MODULATION_ROWS, PITCH_VALUES, UNIT_VALUES, knob_style, widgets};
use crate::plugin::OrbitFmParamsParamId as P;
use truce::core::editor::PluginContextReadF32;
use truce::prelude::*;

pub(super) const ENVELOPES: usize = 2;
const SQUARE_SIZE: f32 = 18.0;
const MINI_KNOB_SCALE: f32 = 0.7;
const HIGHLIGHT_MARGIN: f32 = 3.0;

/// Destination order matches the matrix columns: carrier, modulator, tune, octave.
pub(super) const CARRIER: usize = 0;
pub(super) const MODULATOR: usize = 1;
pub(super) const TUNE: usize = 2;
pub(super) const OCTAVE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub operator: usize,
    pub destination: usize,
}

pub(super) fn envelope_color(envelope: usize) -> egui::Color32 {
    [
        egui::Color32::from_rgb(255, 160, 60),
        egui::Color32::from_rgb(80, 200, 255),
    ][envelope]
}

fn assignment_param(envelope: usize, target: Target) -> P {
    MODULATION_ROWS[4 + envelope].1[target.operator * 5 + 1 + target.destination]
        .expect("every operator destination has an envelope assignment parameter")
}

/// Active amounts always count as assigned, so older states and host
/// automation stay visible; the flag distinguishes an assigned zero amount.
fn is_assigned(state: &Ctx, envelope: usize, target: Target) -> bool {
    state
        .params()
        .assignment_flag(envelope, target.operator, target.destination)
        || state.get_param_plain(assignment_param(envelope, target)) != 0.0
}

fn assign(state: &Ctx, envelope: usize, target: Target) {
    state
        .params()
        .set_assignment_flag(envelope, target.operator, target.destination, true);
}

fn unassign(state: &Ctx, envelope: usize, target: Target) {
    state
        .params()
        .set_assignment_flag(envelope, target.operator, target.destination, false);
    let id: u32 = assignment_param(envelope, target).into();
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
    hovered_square: Option<usize>,
    dragging: Option<usize>,
    released: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct Popup {
    target: Option<Target>,
    rect: Option<egui::Rect>,
    keep_open: bool,
}

#[derive(Clone, Copy, Default)]
struct MiniHover(Option<usize>);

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
        == Some(envelope)
}

/// Colored drag handle; dropping it on an operator knob assigns the envelope.
pub(super) fn envelope_square(ui: &mut egui::Ui, envelope: usize) {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(SQUARE_SIZE, SQUARE_SIZE),
        egui::Sense::click_and_drag(),
    );
    let active = response.hovered() || response.dragged();
    let stroke = if active || is_highlighted(ui.ctx(), envelope) {
        egui::Stroke::new(2.0_f32, ui.visuals().strong_text_color())
    } else {
        egui::Stroke::NONE
    };
    ui.painter().rect(
        rect,
        3.0,
        envelope_color(envelope),
        stroke,
        egui::StrokeKind::Outside,
    );
    response.clone().on_hover_cursor(egui::CursorIcon::Grab);
    with_frame(ui.ctx(), |frame| {
        frame.squares[envelope] = Some(rect);
        if response.dragged() {
            frame.dragging = Some(envelope);
        } else if response.hovered() {
            frame.hovered_square = Some(envelope);
        }
        if response.drag_stopped() {
            frame.released = Some(envelope);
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
        ui.label(egui::RichText::new("Carrier").small());
        register_target(
            ui.ctx(),
            egui::Rect::from_center_size(center, egui::vec2(38.0, 34.0)),
            Target {
                operator,
                destination: CARRIER,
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

    if let Some(envelope) = frame.released
        && let Some((_, target)) = target_at(&frame, pointer)
        && !is_assigned(state, envelope, target)
    {
        assign(state, envelope, target);
    }

    if let Some(envelope) = frame.dragging.or(frame.hovered_square) {
        paint_connections(ctx, state, &frame, envelope, pointer);
    }

    let hovered_envelope = show_popup(ctx, state, &frame, pointer);
    ctx.data_mut(|data| {
        data.insert_temp(
            egui::Id::new("orbitfm.assignment.mini_hover"),
            MiniHover(hovered_envelope),
        )
    });
}

fn paint_connections(
    ctx: &egui::Context,
    state: &Ctx,
    frame: &Frame,
    envelope: usize,
    pointer: Option<egui::Pos2>,
) {
    let Some(square) = frame.squares[envelope] else {
        return;
    };
    let color = envelope_color(envelope);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("orbitfm.assignment.overlay"),
    ));
    for &(rect, target) in &frame.targets {
        painter.rect_stroke(
            rect.expand(HIGHLIGHT_MARGIN),
            4.0,
            egui::Stroke::new(1.5_f32, color),
            egui::StrokeKind::Outside,
        );
        if is_assigned(state, envelope, target) {
            painter.line_segment(
                [square.center(), rect.center()],
                egui::Stroke::new(2.0_f32, color),
            );
        }
    }
    if frame.dragging == Some(envelope)
        && let Some(pointer) = pointer
    {
        painter.line_segment(
            [square.center(), pointer],
            egui::Stroke::new(2.0_f32, color.gamma_multiply(0.6)),
        );
    }
}

/// Shows mini-knobs for the hovered assigned knob; returns the hovered mini-knob's envelope.
fn show_popup(
    ctx: &egui::Context,
    state: &Ctx,
    frame: &Frame,
    pointer: Option<egui::Pos2>,
) -> Option<usize> {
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
            frame.dragging.is_none()
                && (0..ENVELOPES).any(|envelope| is_assigned(state, envelope, target))
        });
    let mut next = Popup::default();
    let mut hovered_envelope = None;
    if let Some(target) = kept.or(hovered)
        && let Some(&(anchor, _)) = frame.targets.iter().find(|(_, t)| *t == target)
    {
        let response = egui::Area::new(popup_id.with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom())
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for envelope in 0..ENVELOPES {
                            if is_assigned(state, envelope, target) {
                                mini_knob(
                                    ui,
                                    state,
                                    envelope,
                                    target,
                                    &mut next,
                                    &mut hovered_envelope,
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
    hovered_envelope
}

fn mini_knob(
    ui: &mut egui::Ui,
    state: &Ctx,
    envelope: usize,
    target: Target,
    popup: &mut Popup,
    hovered_envelope: &mut Option<usize>,
) {
    let mut style = if matches!(target.destination, MODULATOR | TUNE) {
        knob_style(ui, 6400, -450.0, 270.0)
    } else {
        knob_style(ui, 100, -450.0, 270.0)
    };
    style.active_arc_color = envelope_color(envelope);
    let values = mini_knob_values(target.destination);
    ui.vertical(|ui| {
        let response = widgets::knob_scaled(
            ui,
            state,
            assignment_param(envelope, target),
            values,
            &style,
            MINI_KNOB_SCALE,
        );
        ui.label(egui::RichText::new(format!("Env {envelope}")).small());
        if response.hovered() || response.dragged() {
            *hovered_envelope = Some(envelope);
        }
        popup.keep_open |= response.dragged();
        let menu = response.context_menu(|ui| {
            if ui.button("Remove assignation").clicked() {
                unassign(state, envelope, target);
                ui.close();
            }
        });
        popup.keep_open |= menu.is_some();
    });
}

fn mini_knob_values(destination: usize) -> &'static [f64] {
    match destination {
        MODULATOR | TUNE => &PITCH_VALUES,
        OCTAVE => &UNIT_VALUES,
        CARRIER => &MATRIX_VALUES,
        _ => unreachable!("assignment destinations are carrier, modulator, tune, or octave"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::{EditorTab, editor_contents, knob_tests, refresh};
    use crate::plugin::OrbitFmParams;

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

    fn target_center(frame: &Frame, operator: usize, destination: usize) -> egui::Pos2 {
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
        let state = knob_tests::tests::layout_test_context();
        let target = Target {
            operator: 1,
            destination: TUNE,
        };
        let end = target_center(&layout(&context, &state), 1, TUNE);
        assert!(!is_assigned(&state, 1, target));

        drag_square(&context, &state, 1, end);

        assert!(state.params().assignment_flag(1, 1, TUNE));
        assert!(is_assigned(&state, 1, target));
        assert_eq!(state.get_param_plain(assignment_param(1, target)), 0.0);
        assert!(!state.params().assignment_flag(0, 1, TUNE));
    }

    #[test]
    fn dropping_outside_every_knob_assigns_nothing() {
        let context = egui::Context::default();
        let state = knob_tests::tests::layout_test_context();
        drag_square(&context, &state, 0, egui::pos2(2.0, SIZE.y - 2.0));
        assert_eq!(*state.params().envelope_assignments.lock().unwrap(), 0);
    }

    #[test]
    fn mini_knob_value_ranges_match_assignment_destinations() {
        assert_eq!(mini_knob_values(CARRIER).first(), Some(&-1.0));
        assert_eq!(mini_knob_values(CARRIER).last(), Some(&1.0));
        assert_eq!(mini_knob_values(OCTAVE).first(), Some(&0.0));
        assert_eq!(mini_knob_values(OCTAVE).last(), Some(&1.0));
        assert_eq!(mini_knob_values(MODULATOR).first(), Some(&-64.0));
        assert_eq!(mini_knob_values(MODULATOR).last(), Some(&64.0));
        assert_eq!(mini_knob_values(TUNE).first(), Some(&-64.0));
        assert_eq!(mini_knob_values(TUNE).last(), Some(&64.0));
    }

    #[test]
    fn dropping_on_the_default_assigned_carrier_keeps_its_amount() {
        let context = egui::Context::default();
        let state = knob_tests::tests::layout_test_context();
        let end = target_center(&layout(&context, &state), 0, CARRIER);
        drag_square(&context, &state, 0, end);
        let target = Target {
            operator: 0,
            destination: CARRIER,
        };
        assert_eq!(state.get_param_plain(assignment_param(0, target)), 1.0);
        assert!(!state.params().assignment_flag(0, 0, CARRIER));
    }

    #[test]
    fn hovering_the_square_connects_only_assigned_knobs() {
        let context = egui::Context::default();
        let state = knob_tests::tests::layout_test_context();
        state.params().set_assignment_flag(1, 2, OCTAVE, true);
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
        let state = knob_tests::tests::layout_test_context();
        state.params().set_assignment_flag(1, 2, TUNE, true);
        let frame = layout(&context, &state);
        let knob = target_center(&frame, 2, TUNE);
        let unassigned = target_center(&frame, 3, TUNE);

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
                .find(|(_, t)| t.operator == 2 && t.destination == TUNE)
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
        let state = knob_tests::tests::layout_test_context();
        let target = Target {
            operator: 0,
            destination: CARRIER,
        };
        let frame = layout(&context, &state);
        let knob = target_center(&frame, 0, CARRIER);
        render(&context, &state, vec![egui::Event::PointerMoved(knob)]);
        render(&context, &state, vec![]);
        let anchor = with_frame(&context, |frame| {
            frame
                .targets
                .iter()
                .find(|(_, t)| t.operator == 0 && t.destination == CARRIER)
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

        assert!(!is_assigned(&state, 0, target));
        assert_eq!(state.get_param_plain(assignment_param(0, target)), 0.0);
    }

    #[test]
    fn assignment_flags_are_saved_with_the_plugin_state() {
        let source = OrbitFmParams::default();
        source.set_assignment_flag(1, 3, MODULATOR, true);
        let restored = OrbitFmParams::default();
        restored.load_persist(&source.serialize_persist());
        assert!(restored.assignment_flag(1, 3, MODULATOR));
        assert!(!restored.assignment_flag(0, 3, MODULATOR));
    }
}
