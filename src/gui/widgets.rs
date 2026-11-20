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

pub(super) fn operator_panel(ui: &mut egui::Ui, state: &Ctx, operator: usize, ids: [P; 5]) {
    let [reference, tune, carrier, modulator, octave] = ids;
    ui.group(|ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(format!("Operator {operator}")).heading());
            pitch_reference_dropdown(ui, state, operator, reference);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                param_knob(ui, state, tune, "Tune");
                param_knob(ui, state, carrier, "Carrier");
                param_knob(ui, state, modulator, "Mod");
                param_knob(ui, state, octave, "Octave");
            });
        });
    });
}

pub(super) fn knob(ui: &mut egui::Ui, state: &Ctx, id: P) -> egui::Response {
    let id: u32 = id.into();
    let (rect, response) = ui.allocate_exact_size(KNOB_SIZE, egui::Sense::drag());
    // The editor bridge uses normalized values; Truce maps signed plain ranges.
    let mut normalized = state.get_param(id);
    let acc_id = ui.make_persistent_id(("orbit-fm:knob:acc", id));

    if response.drag_started() {
        state.begin_edit(id);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, normalized));
    }
    if response.dragged() {
        let previous: f32 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or(normalized);
        let next = (previous - response.drag_delta().y / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, next));
        if (next - normalized).abs() > 1e-5 {
            normalized = next;
            state.set_param(id, f64::from(normalized));
        }
    }

    if response.drag_stopped() {
        state.end_edit(id);
        ui.memory_mut(|memory| memory.data.remove_temp::<f32>(acc_id));
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let center = egui::pos2(rect.center().x, rect.top() + 17.0);
        let radius = 14.0;
        painter.circle(
            center,
            radius,
            ui.visuals().widgets.inactive.bg_fill,
            ui.visuals().widgets.inactive.fg_stroke,
        );
        let angle = std::f32::consts::TAU * (normalized + 0.25);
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
        let mut rect = None;
        let _output = context.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                rect = Some(knob(ui, state, id).rect);
            },
        );
        rect.expect("knob should be rendered")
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
}
