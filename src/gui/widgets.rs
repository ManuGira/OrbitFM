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

pub(super) fn operator_panel(ui: &mut egui::Ui, state: &Ctx, operator: usize, ids: [P; 4]) {
    let [reference, modulator, tune, octave] = ids;
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("Operator {operator}")).heading());
            pitch_reference_dropdown(ui, state, operator, reference);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                param_knob(ui, state, modulator, "Mod");
                param_knob(ui, state, tune, "Tune");
                param_knob(ui, state, octave, "Octave");
            });
        });
    });
}

/// `values`, when supplied, contains strictly increasing plain parameter values
/// spanning the host range. User edits snap to them; host automation need not.
pub(super) fn knob(
    ui: &mut egui::Ui,
    state: &Ctx,
    id: P,
    values: Option<&[f64]>,
) -> egui::Response {
    let id: u32 = id.into();
    let (rect, response) = ui.allocate_exact_size(KNOB_SIZE, egui::Sense::click_and_drag());
    let param_info = || {
        state
            .params()
            .param_infos()
            .into_iter()
            .find(|info| info.id == id)
            .expect("knob parameter must exist")
    };
    let steps = values.map(|values| {
        let info = param_info();
        assert!(values.len() >= 2, "knob needs at least two discrete values");
        assert!(
            values.iter().all(|value| value.is_finite())
                && values.windows(2).all(|pair| pair[0] < pair[1]),
            "knob values must be finite and strictly increasing"
        );
        let normalized: Vec<f32> = values
            .iter()
            .map(|&value| info.range.normalize(value) as f32)
            .collect();
        assert!(
            normalized[0] == 0.0
                && normalized[normalized.len() - 1] == 1.0
                && values[0] == info.range.denormalize(0.0)
                && values[values.len() - 1] == info.range.denormalize(1.0)
                && values.iter().all(|&plain| {
                    (info.range.denormalize(info.range.normalize(plain)) - plain).abs()
                        <= 1e-9 * plain.abs().max(1.0)
                })
                && normalized.windows(2).all(|pair| pair[0] < pair[1]),
            "knob values must span the parameter range in normalized order"
        );
        normalized
    });
    // The editor bridge uses normalized values; Truce maps signed plain ranges.
    let mut normalized = state.get_param(id);
    let acc_id = ui.make_persistent_id(("orbit-fm:knob:acc", id));

    if response.clicked() {
        response.request_focus();
    }
    if response.drag_started() {
        state.begin_edit(id);
        ui.memory_mut(|memory| {
            memory
                .data
                .insert_temp(acc_id, knob_position(normalized, steps.as_deref()))
        });
    }
    if response.dragged() {
        let previous: f32 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or_else(|| knob_position(normalized, steps.as_deref()));
        let sensitivity = if ui.input(|input| input.modifiers.shift) {
            0.1
        } else {
            1.0
        };
        let position = (previous - response.drag_delta().y * sensitivity / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, position));
        let next = knob_value(position, steps.as_deref());
        if value_changed(normalized, next, steps.is_some()) {
            normalized = next;
            state.set_param(id, f64::from(normalized));
        }
    }

    if response.drag_stopped() {
        state.end_edit(id);
        ui.memory_mut(|memory| memory.data.remove_temp::<f32>(acc_id));
    }

    if response.double_clicked() {
        let info = param_info();
        normalized = info.range.normalize(info.default_plain) as f32;
        state.automate(id, f64::from(normalized));
    } else if response.has_focus() && !response.dragged() {
        let (up, down) = ui.input_mut(|input| {
            let modifiers = input.modifiers;
            (
                input.consume_key(modifiers, egui::Key::ArrowUp),
                input.consume_key(modifiers, egui::Key::ArrowDown),
            )
        });
        if up != down {
            let next = match steps.as_deref() {
                Some(steps) if up => steps.iter().copied().find(|&step| step > normalized),
                Some(steps) => steps.iter().rev().copied().find(|&step| step < normalized),
                None => Some((normalized + if up { 0.01 } else { -0.01 }).clamp(0.0, 1.0)),
            };
            if let Some(next) =
                next.filter(|&next| value_changed(normalized, next, steps.is_some()))
            {
                normalized = next;
                state.automate(id, f64::from(next));
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let center = egui::pos2(rect.center().x, rect.top() + 17.0);
        let radius = 14.0;
        painter.circle(
            center,
            radius,
            ui.visuals().widgets.inactive.bg_fill,
            if response.has_focus() {
                ui.visuals().widgets.active.fg_stroke
            } else {
                ui.visuals().widgets.inactive.fg_stroke
            },
        );
        let angle = std::f32::consts::TAU * (knob_position(normalized, steps.as_deref()) + 0.25);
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

    response
}

fn value_changed(previous: f32, next: f32, discrete: bool) -> bool {
    if discrete {
        previous != next
    } else {
        (previous - next).abs() > 1e-5
    }
}

fn knob_position(value: f32, steps: Option<&[f32]>) -> f32 {
    let Some(steps) = steps else { return value };
    let value = value.clamp(0.0, 1.0);
    let index = steps.partition_point(|&step| step < value);
    if index == 0 {
        return 0.0;
    }
    if index == steps.len() {
        return 1.0;
    }
    let fraction = (value - steps[index - 1]) / (steps[index] - steps[index - 1]);
    (index as f32 - 1.0 + fraction) / (steps.len() - 1) as f32
}

fn knob_value(position: f32, steps: Option<&[f32]>) -> f32 {
    match steps {
        Some(steps) => steps[(position * (steps.len() - 1) as f32).round() as usize],
        None => position,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Arc, Mutex};

    use truce::core::editor::EditorBridge;
    use truce::params::Params;
    use truce::prelude::PluginContext;

    use super::*;

    #[derive(Debug, PartialEq)]
    enum EditCall {
        Begin(u32),
        Set(u32, f64),
        End(u32),
    }

    struct TestBridge {
        params: Arc<OrbitFmParams>,
        calls: Mutex<Vec<EditCall>>,
        formatted_values: Mutex<Vec<(u32, String)>>,
    }

    impl EditorBridge for TestBridge {
        fn begin_edit(&self, id: u32) {
            self.calls.lock().unwrap().push(EditCall::Begin(id));
        }

        fn set_param(&self, id: u32, normalized: f64) {
            self.params.set_normalized(id, normalized);
            self.calls
                .lock()
                .unwrap()
                .push(EditCall::Set(id, normalized));
        }

        fn end_edit(&self, id: u32) {
            self.calls.lock().unwrap().push(EditCall::End(id));
        }

        fn request_resize(&self, _w: u32, _h: u32) -> bool {
            false
        }

        fn get_param(&self, id: u32) -> f64 {
            self.params.get_normalized(id).unwrap_or_default()
        }

        fn get_param_plain(&self, id: u32) -> f64 {
            self.params.get_plain(id).unwrap_or_default()
        }

        fn format_param(&self, id: u32) -> String {
            let value = self.get_param_plain(id);
            let formatted = self.params.format_value(id, value).unwrap_or_default();
            self.formatted_values
                .lock()
                .unwrap()
                .push((id, formatted.clone()));
            formatted
        }

        fn get_meter(&self, _id: u32) -> f32 {
            0.0
        }

        fn get_state(&self) -> Vec<u8> {
            Vec::new()
        }

        fn set_state(&self, _data: Vec<u8>) {}

        fn transport(&self) -> Option<truce::prelude::TransportInfo> {
            None
        }
    }

    fn test_context() -> (Arc<OrbitFmParams>, Ctx, Arc<TestBridge>) {
        let params = Arc::new(OrbitFmParams::default());
        let bridge = Arc::new(TestBridge {
            params: Arc::clone(&params),
            calls: Mutex::default(),
            formatted_values: Mutex::default(),
        });
        let state = PluginContext::new(bridge.clone(), Arc::clone(&params));
        (params, state, bridge)
    }

    pub(in crate::gui) fn layout_test_context() -> Ctx {
        test_context().1
    }

    fn render_knob(
        context: &egui::Context,
        state: &Ctx,
        id: P,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        render_with_input(
            context,
            state,
            id,
            None,
            egui::RawInput {
                events,
                ..Default::default()
            },
        )
    }

    fn render_with_input(
        context: &egui::Context,
        state: &Ctx,
        id: P,
        values: Option<&[f64]>,
        input: egui::RawInput,
    ) -> egui::Rect {
        let mut rect = None;
        let _output = context.run_ui(input, |ui| {
            rect = Some(knob(ui, state, id, values).rect);
        });
        rect.expect("knob should be rendered")
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn drag_knob(state: &Ctx, id: P, delta_y: f32) {
        let context = egui::Context::default();
        let rect = render_knob(&context, state, id, Vec::new());
        let start = rect.center();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        render_knob(
            &context,
            state,
            id,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let end = start + egui::vec2(0.0, delta_y);
        render_knob(&context, state, id, vec![egui::Event::PointerMoved(end)]);
        render_knob(&context, state, id, vec![button(end, false)]);
    }

    #[test]
    fn signed_matrix_knobs_edit_host_values_and_reach_both_endpoints() {
        let (params, state, bridge) = test_context();
        let route_id = P::Route0To1;

        assert_eq!(params.route_0_to_1.read(), 0.0);
        drag_knob(&state, route_id, 25.0);
        assert!((params.route_0_to_1.read() + 0.5).abs() < 1e-6);

        params.route_0_to_1.set_value(0.0);
        drag_knob(&state, route_id, -25.0);
        assert!((params.route_0_to_1.read() - 0.5).abs() < 1e-6);

        params.route_0_to_1.set_value(0.0);
        drag_knob(&state, route_id, 50.0);
        assert_eq!(params.route_0_to_1.read(), -1.0);

        params.route_0_to_1.set_value(0.0);
        drag_knob(&state, route_id, -50.0);
        assert_eq!(params.route_0_to_1.read(), 1.0);

        let id = u32::from(route_id);
        let calls = bridge.calls.lock().unwrap();
        assert!(calls.contains(&EditCall::Begin(id)));
        assert!(calls.contains(&EditCall::Set(id, 0.0)));
        assert!(calls.contains(&EditCall::Set(id, 1.0)));
        assert_eq!(calls.last(), Some(&EditCall::End(id)));
    }

    #[test]
    fn assignment_knob_uses_signed_host_mapping_and_tracks_host_updates() {
        let (params, state, bridge) = test_context();
        let id = P::Env0Op0;

        drag_knob(&state, id, -25.0);
        assert!((params.env0_op0.read() - 0.5).abs() < 1e-6);

        params.env0_op0.set_value(-0.75);
        render_knob(&egui::Context::default(), &state, id, Vec::new());
        let formatted = params
            .format_value(u32::from(id), -0.75)
            .expect("assignment parameter should format");
        assert_eq!(
            bridge.formatted_values.lock().unwrap().last(),
            Some(&(u32::from(id), formatted))
        );
        assert_eq!(state.get_param(u32::from(id)), 0.125);
    }

    #[test]
    fn double_click_resets_and_arrow_keys_edit_the_focused_knob() {
        let (params, state, bridge) = test_context();
        let id = P::Route0To1;
        params.route_0_to_1.set_value(0.5);
        let context = egui::Context::default();
        let pos = render_knob(&context, &state, id, vec![]).center();

        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1.read(), 0.5);
        for _ in 0..2 {
            render_knob(
                &context,
                &state,
                id,
                vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
            );
            render_knob(&context, &state, id, vec![pointer(pos, false)]);
        }
        assert_eq!(params.route_0_to_1.read(), 0.0);
        assert_eq!(
            &*bridge.calls.lock().unwrap(),
            &[
                EditCall::Begin(id.into()),
                EditCall::Set(id.into(), 0.5),
                EditCall::End(id.into())
            ]
        );

        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1.read() - 0.02).abs() < 1e-6);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowDown)]);
        assert!(params.route_0_to_1.read().abs() < 1e-6);
        let calls = bridge.calls.lock().unwrap();
        assert_eq!(calls.len(), 9);
        assert_eq!(calls[3], EditCall::Begin(id.into()));
        assert_eq!(calls[5], EditCall::End(id.into()));
        assert_eq!(calls[6], EditCall::Begin(id.into()));
        assert_eq!(calls[8], EditCall::End(id.into()));
        drop(calls);
        params.route_0_to_1.set_value(1.0);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1.read(), 1.0);
        assert_eq!(bridge.calls.lock().unwrap().len(), 9);
    }

    #[test]
    fn shift_drag_is_ten_times_finer() {
        let (params, state, _) = test_context();
        let id = P::Route0To1;
        let context = egui::Context::default();
        let start = render_knob(&context, &state, id, vec![]).center();
        render_knob(
            &context,
            &state,
            id,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        );
        let end = start + egui::vec2(0.0, -25.0);
        render_with_input(
            &context,
            &state,
            id,
            None,
            egui::RawInput {
                modifiers: egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
                events: vec![egui::Event::PointerMoved(end)],
                ..Default::default()
            },
        );
        render_knob(&context, &state, id, vec![pointer(end, false)]);
        assert!((params.route_0_to_1.read() - 0.05).abs() < 1e-6);
    }

    #[test]
    fn discrete_values_snap_edits_but_preserve_off_grid_host_values() {
        let (params, state, _) = test_context();
        let id = P::Route0To1;
        let values = [-1.0, -0.8, 0.0, 1.0];
        let context = egui::Context::default();
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&values),
                egui::RawInput {
                    events,
                    ..Default::default()
                },
            )
        };
        params.route_0_to_1.set_value(-0.4);
        let pos = render(vec![]).center();
        assert!((params.route_0_to_1.read() + 0.4).abs() < 1e-6);
        render(vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
        render(vec![pointer(pos, false)]);
        render(vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1.read(), 0.0);
        render(vec![key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_1.read() + 0.8).abs() < 1e-6);
        render(vec![pointer(pos, true)]);
        let end = pos + egui::vec2(0.0, -20.0);
        render(vec![egui::Event::PointerMoved(end)]);
        render(vec![pointer(end, false)]);
        assert_eq!(params.route_0_to_1.read(), 0.0);
        assert!((knob_position(0.3, Some(&[0.0, 0.1, 0.5, 1.0])) - 0.5).abs() < 1e-6);
        assert_eq!(knob_value(0.36, Some(&[0.0, 0.1, 0.5, 1.0])), 0.1);
    }

    #[test]
    fn discrete_keyboard_steps_can_be_closer_than_continuous_drag_tolerance() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let id = P::Route0To1;
        let values = [-1.0, 0.0, 0.000002, 1.0];
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&values),
                egui::RawInput {
                    events,
                    ..Default::default()
                },
            )
        };
        let pos = render(vec![]).center();
        render(vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
        render(vec![pointer(pos, false)]);
        render(vec![key(egui::Key::ArrowUp)]);
        assert!(params.route_0_to_1.read() > 0.000001);
    }
}
