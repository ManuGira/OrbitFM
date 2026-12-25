#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Arc, Mutex};

    use truce::params::{ParamRange, Params};
    use truce::prelude::*;

    use super::super::{
        Ctx, MATRIX_SCALE, MATRIX_VALUES, MainKnobRange, TUNE_AMOUNT_SCALE, UNIT_SCALE, assignment,
        operator_knob,
        test_support::{EditCall, TestBridge, test_context},
        widgets::{
            FRACTIONAL_ARC_POSITION, KnobArc, KnobStyle, NORMAL_ARC_POSITION, StepScale, knob,
        },
    };
    use crate::plugin::OrbitFmParamsParamId as P;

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
        step_scale: Option<&StepScale>,
        input: egui::RawInput,
    ) -> egui::Rect {
        let id = id.into();
        let mut rect = None;
        let _output = context.run_ui(input, |ui| {
            let step_scale = step_scale.unwrap_or(&MATRIX_SCALE);
            let style = KnobStyle {
                active_arc_color: egui::Color32::RED,
                secondary_arc_color: egui::Color32::WHITE,
                secondary_needle_color: egui::Color32::WHITE,
                track_color: egui::Color32::GRAY,
                text_color: egui::Color32::WHITE,
                text_decimals: None,
                secondary_position: None,
            };
            let arcs = [KnobArc::new(-150.0, 150.0, 0.5, NORMAL_ARC_POSITION)];
            rect = Some(knob(ui, state, id, step_scale, &arcs, &style).rect);
        });
        rect.expect("knob should be rendered")
    }

    fn bipolar_step_scale(values: &[f64]) -> StepScale {
        StepScale::new(
            values,
            ParamRange::Linear {
                min: -1.0,
                max: 1.0,
            },
        )
        .unwrap()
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
        let route_id = P::Route0To1Octave;

        assert_eq!(params.route_0_to_1_octave.read(), 0.0);
        drag_knob(&state, route_id, 25.0);
        assert!((params.route_0_to_1_octave.read() + 0.5).abs() < 1e-6);

        params.route_0_to_1_octave.set_value(0.0);
        drag_knob(&state, route_id, -25.0);
        assert!((params.route_0_to_1_octave.read() - 0.5).abs() < 1e-6);

        params.route_0_to_1_octave.set_value(0.0);
        drag_knob(&state, route_id, 50.0);
        assert_eq!(params.route_0_to_1_octave.read(), -1.0);

        params.route_0_to_1_octave.set_value(0.0);
        drag_knob(&state, route_id, -50.0);
        assert_eq!(params.route_0_to_1_octave.read(), 1.0);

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
        let id = P::Env0Op0Carrier;

        params.env0_op0_carrier.set_value(0.0);
        drag_knob(&state, id, -25.0);
        assert!((params.env0_op0_carrier.read() - 0.5).abs() < 1e-6);

        params.env0_op0_carrier.set_value(-0.75);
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
        let id = P::Route0To1Octave;
        params.route_0_to_1_octave.set_value(0.5);
        let context = egui::Context::default();
        let pos = render_knob(&context, &state, id, vec![]).center();

        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1_octave.read(), 0.5);
        for _ in 0..2 {
            render_knob(
                &context,
                &state,
                id,
                vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
            );
            render_knob(&context, &state, id, vec![pointer(pos, false)]);
        }
        assert_eq!(params.route_0_to_1_octave.read(), 0.0);
        assert_eq!(
            &*bridge.calls.lock().unwrap(),
            &[
                EditCall::Begin(id.into()),
                EditCall::Set(id.into(), 0.5),
                EditCall::End(id.into())
            ]
        );

        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowDown)]);
        assert!(params.route_0_to_1_octave.read().abs() < 1e-6);
        let calls = bridge.calls.lock().unwrap();
        assert_eq!(calls.len(), 9);
        assert_eq!(calls[3], EditCall::Begin(id.into()));
        assert_eq!(calls[5], EditCall::End(id.into()));
        assert_eq!(calls[6], EditCall::Begin(id.into()));
        assert_eq!(calls[8], EditCall::End(id.into()));
        drop(calls);
        params.route_0_to_1_octave.set_value(1.0);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1_octave.read(), 1.0);
        assert_eq!(bridge.calls.lock().unwrap().len(), 9);
    }

    #[test]
    fn mouse_selected_knob_keeps_arrow_focus_until_another_control_is_used() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let frame = |events| {
            let mut rects = Vec::new();
            let _output = context.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.vertical(|ui| {
                        let style = KnobStyle {
                            active_arc_color: egui::Color32::RED,
                            secondary_arc_color: egui::Color32::WHITE,
                            secondary_needle_color: egui::Color32::WHITE,
                            track_color: egui::Color32::GRAY,
                            text_color: egui::Color32::WHITE,
                            text_decimals: None,
                            secondary_position: None,
                        };
                        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, NORMAL_ARC_POSITION)];
                        for id in [P::Route0To1Octave, P::Route0To2Octave] {
                            rects.push(knob(ui, &state, id, &MATRIX_SCALE, &arcs, &style).rect);
                        }
                        rects.push(ui.button("Other control").rect);
                    });
                },
            );
            rects
        };
        let rects = frame(vec![]);
        let first = rects[0].center();
        frame(vec![egui::Event::PointerMoved(first), pointer(first, true)]);
        frame(vec![pointer(first, false)]);
        for _ in 0..3 {
            frame(vec![key(egui::Key::ArrowDown)]);
        }
        assert!((params.route_0_to_1_octave.read() + 0.03).abs() < 1e-6);
        assert_eq!(params.route_0_to_2_octave.read(), 0.0);
        frame(vec![key(egui::Key::ArrowDown), key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_1_octave.read() + 0.05).abs() < 1e-6);
        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() + 0.04).abs() < 1e-6);
        assert_eq!(params.route_0_to_2_octave.read(), 0.0);

        let second = rects[1].center();
        frame(vec![
            egui::Event::PointerMoved(second),
            pointer(second, true),
        ]);
        let end = second + egui::vec2(0.0, -10.0);
        frame(vec![egui::Event::PointerMoved(end)]);
        frame(vec![pointer(end, false)]);
        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() + 0.04).abs() < 1e-6);
        assert!((params.route_0_to_2_octave.read() - 0.21).abs() < 1e-6);

        let button = rects[2].center();
        frame(vec![
            egui::Event::PointerMoved(button),
            pointer(button, true),
        ]);
        frame(vec![pointer(button, false)]);
        frame(vec![key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_2_octave.read() - 0.21).abs() < 1e-6);

        frame(vec![
            egui::Event::PointerMoved(first),
            pointer(first, true),
            pointer(first, false),
        ]);
        frame(vec![key(egui::Key::ArrowDown)]);
        frame(vec![key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_1_octave.read() + 0.06).abs() < 1e-6);
        assert!((params.route_0_to_2_octave.read() - 0.21).abs() < 1e-6);

        frame(vec![key(egui::Key::Tab)]);
        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() + 0.06).abs() < 1e-6);
        assert!((params.route_0_to_2_octave.read() - 0.22).abs() < 1e-6);
    }

    #[test]
    fn shift_drag_is_ten_times_finer() {
        let (params, state, _) = test_context();
        let id = P::Route0To1Octave;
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
        assert!((params.route_0_to_1_octave.read() - 0.05).abs() < 1e-6);
    }

    #[test]
    fn discrete_values_snap_edits_but_preserve_off_grid_host_values() {
        let (params, state, _) = test_context();
        let id = P::Route0To1Octave;
        let step_scale = bipolar_step_scale(&[-1.0, -0.8, 0.0, 1.0]);
        let context = egui::Context::default();
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&step_scale),
                egui::RawInput {
                    events,
                    ..Default::default()
                },
            )
        };
        params.route_0_to_1_octave.set_value(-0.4);
        let pos = render(vec![]).center();
        assert!((params.route_0_to_1_octave.read() + 0.4).abs() < 1e-6);
        render(vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
        render(vec![pointer(pos, false)]);
        render(vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1_octave.read(), 0.0);
        render(vec![key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_1_octave.read() + 0.8).abs() < 1e-6);
        render(vec![pointer(pos, true)]);
        let end = pos + egui::vec2(0.0, -20.0);
        render(vec![egui::Event::PointerMoved(end)]);
        render(vec![pointer(end, false)]);
        assert_eq!(params.route_0_to_1_octave.read(), 0.0);
    }

    #[test]
    fn matrix_mapping_keeps_host_automation_continuous() {
        let (params, state, bridge) = test_context();
        assert_eq!(MATRIX_VALUES.len(), 201);
        assert_eq!(MATRIX_VALUES[0], -1.0);
        assert_eq!(MATRIX_VALUES[100], 0.0);
        assert_eq!(MATRIX_VALUES[200], 1.0);
        assert!(
            MATRIX_VALUES
                .windows(2)
                .all(|pair| (pair[1] - pair[0] - 0.01).abs() < 1e-12)
        );
        params.route_0_to_1_octave.set_value(-0.375);
        render_knob(
            &egui::Context::default(),
            &state,
            P::Route0To1Octave,
            vec![],
        );
        assert_eq!(params.route_0_to_1_octave.read(), -0.375);
        assert!(bridge.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn knob_uses_configured_colors_angles_and_origin() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let step_scale = bipolar_step_scale(&[-1.0, -0.8, 0.0, 1.0]);
        let style = KnobStyle {
            active_arc_color: egui::Color32::RED,
            secondary_arc_color: egui::Color32::WHITE,
            secondary_needle_color: egui::Color32::GREEN,
            track_color: egui::Color32::YELLOW,
            text_color: egui::Color32::WHITE,
            text_decimals: None,
            secondary_position: None,
        };
        let arcs = [KnobArc::new(-90.0, 90.0, 1.0 / 3.0, NORMAL_ARC_POSITION)];
        params.route_0_to_1_octave.set_value(-0.4);
        let output = context.run_ui(Default::default(), |ui| {
            knob(ui, &state, P::Route0To1Octave, &step_scale, &arcs, &style);
        });
        let shapes: Vec<_> = output.shapes.iter().map(|shape| &shape.shape).collect();
        assert!(
            !shapes
                .iter()
                .any(|shape| matches!(shape, egui::Shape::Circle(_)))
        );
        assert!(shapes.iter().any(|shape| matches!(shape, egui::Shape::Text(text) if text.galley.job.sections[0].format.color == style.text_color)));
        let path = |color| {
            shapes.iter().find_map(|shape| match shape {
                egui::Shape::Path(path) if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(c) if c == color) => Some(path),
                _ => None,
            }).expect("configured arc should be painted")
        };
        let track = path(style.track_color);
        let active = path(style.active_arc_color);
        let needle = shapes
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == style.active_arc_color =>
                {
                    Some(points)
                }
                _ => None,
            })
            .expect("configured needle should be painted");
        let center = needle[0];
        assert!((track.points[0].x - (center.x - 14.0)).abs() < 1e-4);
        assert!((track.points.last().unwrap().x - (center.x + 14.0)).abs() < 1e-4);
        assert!((active.points[0].x - (center.x - 7.0)).abs() < 1e-4);
        assert!((active.points.last().unwrap().x - center.x).abs() < 1e-4);
        assert!((needle[1].x - center.x).abs() < 1e-4);
        assert!(needle[1].y < center.y);
    }

    #[test]
    fn tune_knob_renders_normal_and_fractional_arcs() {
        let (params, state, _) = test_context();
        params.route_0_to_1_tune.set_value(12.25);
        let style = KnobStyle {
            active_arc_color: egui::Color32::RED,
            secondary_arc_color: egui::Color32::WHITE,
            secondary_needle_color: egui::Color32::WHITE,
            track_color: egui::Color32::GRAY,
            text_color: egui::Color32::WHITE,
            text_decimals: Some(2),
            secondary_position: None,
        };
        let arcs = [
            KnobArc::new(-150.0, 150.0, 0.5, NORMAL_ARC_POSITION),
            KnobArc::new(-150.0, 150.0, 0.5, FRACTIONAL_ARC_POSITION).with_geometry(2.0, 0.5),
        ];
        let output = egui::Context::default().run_ui(Default::default(), |ui| {
            knob(
                ui,
                &state,
                P::Route0To1Tune,
                &TUNE_AMOUNT_SCALE,
                &arcs,
                &style,
            );
        });
        let active_arcs = output
            .shapes
            .iter()
            .filter(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::Path(path)
                        if matches!(
                            path.stroke.color,
                            egui::epaint::ColorMode::Solid(color)
                                if color == style.active_arc_color
                        )
                )
            })
            .count();

        assert_eq!(active_arcs, 2);
        assert!(output.shapes.iter().any(|shape| {
            matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.job.text == "12.25 st"
            )
        }));
    }

    #[test]
    fn secondary_arc_and_needle_follow_the_frame_position_above_primary_geometry() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        params.route_0_to_1_octave.set_value(0.0);
        let mut style = KnobStyle {
            active_arc_color: egui::Color32::RED,
            secondary_arc_color: egui::Color32::BLUE,
            secondary_needle_color: egui::Color32::WHITE,
            track_color: egui::Color32::YELLOW,
            text_color: egui::Color32::WHITE,
            text_decimals: None,
            secondary_position: Some(0.75),
        };
        let step_scale = bipolar_step_scale(&[-1.0, 0.0, 1.0]);
        let arcs = [KnobArc::new(-90.0, 90.0, 0.5, NORMAL_ARC_POSITION)];
        let output = context.run_ui(Default::default(), |ui| {
            knob(ui, &state, P::Route0To1Octave, &step_scale, &arcs, &style);
        });

        let primary = output
            .shapes
            .iter()
            .position(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::LineSegment { stroke, .. }
                        if stroke.color == style.active_arc_color
                )
            })
            .expect("primary needle");
        let secondary = output
            .shapes
            .iter()
            .position(|shape| {
                matches!(
                    &shape.shape,
                    egui::Shape::LineSegment { stroke, .. }
                        if stroke.color == style.secondary_needle_color
                )
            })
            .expect("secondary needle");
        let primary_pointer = match &output.shapes[primary].shape {
            egui::Shape::LineSegment { points, .. } => points[1],
            _ => unreachable!(),
        };
        let center = match &output.shapes[primary].shape {
            egui::Shape::LineSegment { points, .. } => points[0],
            _ => unreachable!(),
        };
        let secondary_pointer = match &output.shapes[secondary].shape {
            egui::Shape::LineSegment { points, .. } => points[1],
            _ => unreachable!(),
        };
        let secondary_arc_start = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Path(path)
                    if matches!(
                        path.stroke.color,
                        egui::epaint::ColorMode::Solid(color)
                            if color == style.secondary_arc_color
                    ) =>
                {
                    Some(path.points[0])
                }
                _ => None,
            })
            .expect("secondary arc");
        let primary_direction = primary_pointer - center;
        let arc_direction = secondary_arc_start - center;
        assert!(
            (primary_direction.x * arc_direction.y - primary_direction.y * arc_direction.x).abs()
                < 1e-3
        );
        assert!(primary_direction.dot(arc_direction) > 0.0);
        assert!(secondary > primary);
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Path(path)
                if matches!(
                    path.stroke.color,
                    egui::epaint::ColorMode::Solid(color)
                        if color == style.secondary_arc_color
                )
        )));

        style.secondary_position = Some(0.25);
        let updated = context.run_ui(Default::default(), |ui| {
            knob(ui, &state, P::Route0To1Octave, &step_scale, &arcs, &style);
        });
        let updated_secondary_pointer = updated
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == style.secondary_needle_color =>
                {
                    Some(points[1])
                }
                _ => None,
            })
            .expect("updated secondary needle");
        assert!(secondary_pointer.x > primary_pointer.x);
        assert!(updated_secondary_pointer.x < primary_pointer.x);
    }

    #[test]
    fn custom_geometry_scales_real_knob_without_clipping_its_arcs() {
        use super::super::widgets::{KnobGeometry, knob_with_geometry};

        let (_, state, _) = test_context();
        let context = egui::Context::default();
        let style = KnobStyle {
            active_arc_color: egui::Color32::RED,
            secondary_arc_color: egui::Color32::WHITE,
            secondary_needle_color: egui::Color32::GREEN,
            track_color: egui::Color32::YELLOW,
            text_color: egui::Color32::WHITE,
            text_decimals: None,
            secondary_position: None,
        };
        let arcs = [KnobArc::new(-90.0, 90.0, 0.0, NORMAL_ARC_POSITION)];
        let geometry = KnobGeometry {
            radius: 25.0,
            arc_width: 8.0,
            needle_width: 4.0,
        };

        for scale in [1.0_f32, 2.0] {
            let mut rect = egui::Rect::NOTHING;
            let output = context.run_ui(Default::default(), |ui| {
                rect = knob_with_geometry(
                    ui,
                    &state,
                    P::Route0To1Octave,
                    &MATRIX_SCALE,
                    &arcs,
                    &style,
                    scale,
                    geometry,
                )
                .rect;
            });
            let needle = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == style.active_arc_color
                            && (stroke.width - geometry.needle_width * scale).abs() < 1e-4 =>
                    {
                        Some(points)
                    }
                    _ => None,
                })
                .expect("primary needle with scaled width");
            let center = needle[0];
            assert!((center.x - rect.center().x).abs() < 1e-4);
            let track = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Path(path)
                        if (path.stroke.width - geometry.arc_width * scale).abs() < 1e-4
                            && matches!(path.stroke.color, egui::epaint::ColorMode::Solid(color) if color == style.track_color) =>
                    {
                        Some(path)
                    }
                    _ => None,
                })
                .expect("knob track with scaled width");
            assert!(
                track
                    .points
                    .iter()
                    .all(|point| (point.distance(center) - geometry.radius * scale).abs() < 1e-3)
            );
            let outer_edge = (geometry.radius + geometry.arc_width) * scale;
            assert!(center.x - outer_edge >= rect.left());
            assert!(center.x + outer_edge <= rect.right());
            assert!(center.y - outer_edge >= rect.top());
            assert!(center.y + outer_edge <= rect.bottom());
        }
    }

    #[test]
    fn operator_knob_active_trace_uses_its_operator_color() {
        let (params, state, _) = test_context();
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
    fn matrix_300_degree_arc_starts_at_zero_and_follows_both_directions() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let style = KnobStyle {
            active_arc_color: egui::Color32::RED,
            secondary_arc_color: egui::Color32::WHITE,
            secondary_needle_color: egui::Color32::GREEN,
            track_color: egui::Color32::YELLOW,
            text_color: egui::Color32::WHITE,
            text_decimals: None,
            secondary_position: None,
        };
        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, NORMAL_ARC_POSITION)];
        for (value, direction) in [
            (-0.25, -1.0),
            (0.25, 1.0),
            (-1.0, -1.0),
            (0.0, 0.0),
            (1.0, 1.0),
        ] {
            params.route_0_to_1_octave.set_value(value);
            let output = context.run_ui(Default::default(), |ui| {
                knob(ui, &state, P::Route0To1Octave, &MATRIX_SCALE, &arcs, &style);
            });
            let needle = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if stroke.color == style.active_arc_color =>
                    {
                        Some(points)
                    }
                    _ => None,
                })
                .expect("needle should be painted");
            let center = needle[0];
            let radians = (value as f32 * 150.0 - 90.0).to_radians();
            assert!((needle[1].x - center.x - radians.cos() * 9.8).abs() < 1e-4);
            assert!((needle[1].y - center.y - radians.sin() * 9.8).abs() < 1e-4);
            if value != 0.0 {
                assert!((needle[1].x - center.x) * direction > 4.0);
            }
            let active = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Path(path) if matches!(path.stroke.color, egui::epaint::ColorMode::Solid(c) if c == style.active_arc_color) => Some(path),
                _ => None,
            });
            if value == 0.0 {
                assert!(active.is_none());
            } else {
                let active = active.expect("nonzero value should paint an active arc");
                assert!((active.points[0].x - center.x).abs() < 1e-4);
                assert!(active.points[0].y < center.y);
                assert!((active.points[1].x - center.x) * value.signum() as f32 > 0.0);
            }
        }
    }

    #[test]
    fn discrete_keyboard_steps_can_be_closer_than_continuous_drag_tolerance() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let id = P::Route0To1Octave;
        let step_scale = bipolar_step_scale(&[-1.0, 0.0, 0.000002, 1.0]);
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&step_scale),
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
        assert!(params.route_0_to_1_octave.read() > 0.000001);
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
        let step_scale = StepScale::new(
            &[0.0, 2.0, 10.0],
            ParamRange::Linear {
                min: 0.0,
                max: 10.0,
            },
        )
        .unwrap();
        let context = egui::Context::default();
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&step_scale),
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
                EditCall::Set(id, 0.2),
                EditCall::End(id)
            ]
        );
    }

    #[test]
    fn horizontal_arrows_move_focus_between_knobs_while_vertical_arrows_edit() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let frame = |events: Vec<egui::Event>| {
            let mut ids = Vec::new();
            let mut rects = Vec::new();
            let _output = context.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        let style = KnobStyle {
                            active_arc_color: egui::Color32::RED,
                            secondary_arc_color: egui::Color32::WHITE,
                            secondary_needle_color: egui::Color32::WHITE,
                            track_color: egui::Color32::GRAY,
                            text_color: egui::Color32::WHITE,
                            text_decimals: None,
                            secondary_position: None,
                        };
                        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, NORMAL_ARC_POSITION)];
                        for id in [P::Route0To1Octave, P::Route0To2Octave] {
                            let response = knob(ui, &state, id, &MATRIX_SCALE, &arcs, &style);
                            ids.push(response.id);
                            rects.push(response.rect);
                        }
                    });
                },
            );
            (ids, rects)
        };

        let (ids, rects) = frame(vec![]);
        let first = rects[0].center();
        frame(vec![egui::Event::PointerMoved(first), pointer(first, true)]);
        frame(vec![pointer(first, false)]);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        frame(vec![key(egui::Key::ArrowRight)]);
        assert!(!context.memory(|memory| memory.has_focus(ids[0])));
        assert!(context.memory(|memory| memory.has_focus(ids[1])));
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);
        assert_eq!(params.route_0_to_2_octave.read(), 0.0);

        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_2_octave.read() - 0.01).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[1])));

        frame(vec![key(egui::Key::ArrowLeft)]);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));
        assert!(!context.memory(|memory| memory.has_focus(ids[1])));
        assert!((params.route_0_to_2_octave.read() - 0.01).abs() < 1e-6);
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);

        frame(vec![key(egui::Key::ArrowDown)]);
        assert!(params.route_0_to_1_octave.read().abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        frame(vec![key(egui::Key::Tab)]);
        assert!(!context.memory(|memory| memory.has_focus(ids[0])));
    }

    #[test]
    fn non_primary_buttons_do_not_edit_or_start_gestures_on_knob() {
        let (params, state, bridge) = test_context();
        let context = egui::Context::default();
        let id = P::Route0To1Octave;
        params.route_0_to_1_octave.set_value(0.5);
        let pos = render_knob(&context, &state, id, vec![]).center();
        let button = |button, pos, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::default(),
        };

        for pointer_button in [egui::PointerButton::Secondary, egui::PointerButton::Middle] {
            let end = pos + egui::vec2(0.0, -25.0);
            render_knob(
                &context,
                &state,
                id,
                vec![
                    egui::Event::PointerMoved(pos),
                    button(pointer_button, pos, true),
                ],
            );
            render_knob(&context, &state, id, vec![egui::Event::PointerMoved(end)]);
            render_knob(
                &context,
                &state,
                id,
                vec![button(pointer_button, end, false)],
            );
            for _ in 0..2 {
                render_knob(
                    &context,
                    &state,
                    id,
                    vec![
                        egui::Event::PointerMoved(pos),
                        button(pointer_button, pos, true),
                    ],
                );
                render_knob(
                    &context,
                    &state,
                    id,
                    vec![button(pointer_button, pos, false)],
                );
            }
        }

        assert!((params.route_0_to_1_octave.read() - 0.5).abs() < 1e-6);
        assert!(bridge.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn unmounted_dragging_knob_closes_host_gesture_once() {
        let (_, state, bridge) = test_context();
        let context = egui::Context::default();
        let param_id = P::Route0To1Octave;
        let id: u32 = param_id.into();
        let start = render_knob(&context, &state, param_id, vec![]).center();
        render_knob(
            &context,
            &state,
            param_id,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        );
        let end = start + egui::vec2(0.0, -25.0);
        render_knob(
            &context,
            &state,
            param_id,
            vec![egui::Event::PointerMoved(end)],
        );
        {
            let calls = bridge.calls.lock().unwrap();
            assert!(calls.contains(&EditCall::Begin(id)));
            assert!(!calls.contains(&EditCall::End(id)));
        }

        for _ in 0..3 {
            let _output = context.run_ui(Default::default(), |_ui| {});
        }

        let calls = bridge.calls.lock().unwrap();
        assert_eq!(
            calls
                .iter()
                .filter(|call| **call == EditCall::Begin(id))
                .count(),
            1
        );
        assert_eq!(
            calls
                .iter()
                .filter(|call| **call == EditCall::End(id))
                .count(),
            1
        );
        assert_eq!(calls.last(), Some(&EditCall::End(id)));
    }

    #[test]
    fn modified_arrow_keys_do_not_step_value() {
        let (params, state, bridge) = test_context();
        let context = egui::Context::default();
        let id = P::Route0To1Octave;
        let pos = render_knob(&context, &state, id, vec![]).center();
        render_knob(
            &context,
            &state,
            id,
            vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
        );
        render_knob(&context, &state, id, vec![pointer(pos, false)]);

        let arrow_with = |modifiers| egui::Event::Key {
            key: egui::Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        render_knob(
            &context,
            &state,
            id,
            vec![arrow_with(egui::Modifiers {
                ctrl: true,
                ..Default::default()
            })],
        );
        render_knob(
            &context,
            &state,
            id,
            vec![arrow_with(egui::Modifiers {
                shift: true,
                ..Default::default()
            })],
        );
        assert!(params.route_0_to_1_octave.read().abs() < 1e-6);
        assert!(bridge.calls.lock().unwrap().is_empty());

        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);
    }

    #[test]
    fn multi_frame_subpixel_drags_accumulate_on_real_egui_input() {
        let (params, state, bridge) = test_context();
        let context = egui::Context::default();
        let id: P = P::OctaveUp0;
        params.octave_up_0.set_value(0.5);
        let render = |events| {
            render_with_input(
                &context,
                &state,
                id,
                Some(&UNIT_SCALE),
                egui::RawInput {
                    events,
                    ..Default::default()
                },
            )
        };
        let pos = render(vec![]).center();
        render(vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
        render(vec![egui::Event::PointerMoved(
            pos + egui::vec2(0.0, -25.0),
        )]);
        assert!((params.octave_up_0.read() - 0.75).abs() < 1e-6);

        for step in 1..=4 {
            let y = -25.0 - 0.3 * step as f32;
            render(vec![egui::Event::PointerMoved(pos + egui::vec2(0.0, y))]);
        }
        render(vec![pointer(pos + egui::vec2(0.0, -26.2), false)]);
        assert!((params.octave_up_0.read() - 0.76).abs() < 1e-6);
        assert_eq!(
            bridge.calls.lock().unwrap().last(),
            Some(&EditCall::End(id.into()))
        );
    }
}
