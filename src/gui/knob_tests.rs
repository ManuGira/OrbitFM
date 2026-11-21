#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Arc, Mutex};

    use truce::core::editor::EditorBridge;
    use truce::params::Params;
    use truce::prelude::*;

    use super::super::{Ctx, widgets::knob};
    use crate::plugin::{OrbitFmParams, OrbitFmParamsParamId as P};

    #[derive(Debug, PartialEq)]
    enum EditCall {
        Begin(u32),
        Set(u32, f64),
        End(u32),
    }

    struct TestBridge<T: Params> {
        params: Arc<T>,
        calls: Mutex<Vec<EditCall>>,
        formatted_values: Mutex<Vec<(u32, String)>>,
    }

    impl<T: Params> EditorBridge for TestBridge<T> {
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

    fn test_context() -> (Arc<OrbitFmParams>, Ctx, Arc<TestBridge<OrbitFmParams>>) {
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

    fn render_with_input<T: Params>(
        context: &egui::Context,
        state: &PluginContext<T>,
        id: impl Into<u32>,
        values: Option<&[f64]>,
        input: egui::RawInput,
    ) -> egui::Rect {
        let id = id.into();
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

    #[test]
    fn knob_accepts_a_different_parameter_set_and_resets_its_default() {
        #[derive(Params)]
        struct OtherParams {
            #[param(name = "Other", range = "linear(0, 10)", default = 2.0)]
            value: truce::prelude::FloatParam,
        }

        let params = Arc::new(OtherParams::default());
        let bridge = Arc::new(TestBridge {
            params: Arc::clone(&params),
            calls: Mutex::default(),
            formatted_values: Mutex::default(),
        });
        let state = PluginContext::new(bridge.clone(), Arc::clone(&params));
        let id: u32 = OtherParamsParamId::Value.into();
        let context = egui::Context::default();
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                None,
                egui::RawInput {
                    events,
                    ..Default::default()
                },
            )
        };
        params.value.set_value(8.0);
        let pos = render(vec![]).center();
        for _ in 0..2 {
            render(vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
            render(vec![pointer(pos, false)]);
        }
        assert!((params.value.read() - 2.0).abs() < 1e-6);
        assert_eq!(
            &*bridge.calls.lock().unwrap(),
            &[
                EditCall::Begin(id),
                EditCall::Set(id, f64::from(0.2_f32)),
                EditCall::End(id)
            ]
        );
    }
}
