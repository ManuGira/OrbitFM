#[cfg(test)]
pub(super) mod tests {
    use std::sync::{Arc, Mutex};

    use truce::params::{ParamRange, Params};
    use truce::prelude::*;

    use super::super::{
        Ctx, MATRIX_SCALE, TUNE_AMOUNT_SCALE, UNIT_SCALE,
        test_support::{EditCall, TestBridge, test_context},
        widgets::{ArcMapping, Knob, KnobArc, KnobGeometry, KnobStyle, StepScale, ValueFormat},
    };
    use crate::plugin::OrbitFmParamsParamId as P;

    fn test_style() -> KnobStyle {
        KnobStyle {
            active_arc_color: egui::Color32::RED,
            preview_arc_color: egui::Color32::WHITE,
            preview_needle_color: egui::Color32::WHITE,
            track_color: egui::Color32::GRAY,
            text_color: egui::Color32::WHITE,
            value_format: ValueFormat::Host,
        }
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
        step_scale: Option<&StepScale>,
        input: egui::RawInput,
    ) -> egui::Rect {
        let id = id.into();
        let mut rect = None;
        let _output = context.run_ui(input, |ui| {
            let step_scale = step_scale.unwrap_or(&MATRIX_SCALE);
            let arcs = [KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized)];
            rect = Some(
                ui.add(Knob::new(state, id, step_scale, &arcs).style(test_style()))
                    .rect,
            );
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

    fn needle_points(output: &egui::FullOutput, color: egui::Color32) -> [egui::Pos2; 2] {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == color => {
                    Some(*points)
                }
                _ => None,
            })
            .expect("needle with configured color should be painted")
    }

    fn paths_with_color(
        output: &egui::FullOutput,
        color: egui::Color32,
    ) -> Vec<&egui::epaint::PathShape> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Path(path)
                    if matches!(
                        path.stroke.color,
                        egui::epaint::ColorMode::Solid(c) if c == color
                    ) =>
                {
                    Some(path)
                }
                _ => None,
            })
            .collect()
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
        render_knob(
            &context,
            state,
            id,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        );
        let end = start + egui::vec2(0.0, delta_y);
        render_knob(&context, state, id, vec![egui::Event::PointerMoved(end)]);
        render_knob(&context, state, id, vec![pointer(end, false)]);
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
        {
            let calls = bridge.calls.lock().unwrap();
            let tail = &calls[3..];
            assert_eq!(tail.len(), 6);
            for (chunk, expected_plain) in tail.as_chunks::<3>().0.iter().zip([0.01, 0.0]) {
                let [
                    EditCall::Begin(begin_id),
                    EditCall::Set(_, normalized),
                    EditCall::End(end_id),
                ] = chunk
                else {
                    panic!("expected Begin/Set/End automate gesture");
                };
                assert_eq!(*begin_id, u32::from(id));
                assert!((*normalized - (expected_plain + 1.0) / 2.0).abs() < 1e-12);
                assert_eq!(*end_id, u32::from(id));
            }
        }
        let calls_before = bridge.calls.lock().unwrap().len();
        params.route_0_to_1_octave.set_value(1.0);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert_eq!(params.route_0_to_1_octave.read(), 1.0);
        assert_eq!(bridge.calls.lock().unwrap().len(), calls_before);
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
                        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized)];
                        for id in [P::Route0To1Octave, P::Route0To2Octave] {
                            rects.push(
                                ui.add(
                                    Knob::new(&state, id, &MATRIX_SCALE, &arcs).style(test_style()),
                                )
                                .rect,
                            );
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
    fn off_grid_host_automation_is_preserved_without_bridge_writes() {
        let (params, state, bridge) = test_context();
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
            track_color: egui::Color32::YELLOW,
            ..test_style()
        };
        let arcs = [KnobArc::new(-90.0, 90.0, 1.0 / 3.0, ArcMapping::Normalized)];
        params.route_0_to_1_octave.set_value(-0.4);
        let output = context.run_ui(Default::default(), |ui| {
            ui.add(Knob::new(&state, P::Route0To1Octave, &step_scale, &arcs).style(style));
        });
        assert!(
            !output
                .shapes
                .iter()
                .any(|shape| matches!(shape.shape, egui::Shape::Circle(_)))
        );
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.job.sections[0].format.color == style.text_color
        )));
        let track = paths_with_color(&output, style.track_color)[0];
        let active = paths_with_color(&output, style.active_arc_color)[0];
        let needle = needle_points(&output, style.active_arc_color);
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
            value_format: ValueFormat::Decimals(2),
            ..test_style()
        };
        let arcs = [
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized),
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::FractionalPlain).with_geometry(2.0, 0.5),
        ];
        let output = egui::Context::default().run_ui(Default::default(), |ui| {
            ui.add(Knob::new(&state, P::Route0To1Tune, &TUNE_AMOUNT_SCALE, &arcs).style(style));
        });
        assert_eq!(paths_with_color(&output, style.active_arc_color).len(), 2);
        assert!(output.shapes.iter().any(|shape| {
            matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.job.text == "12.25 st"
            )
        }));
    }

    #[test]
    fn preview_arc_and_needle_track_preview_position_and_primary_angle() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        params.route_0_to_1_octave.set_value(0.0);
        let style = KnobStyle {
            preview_arc_color: egui::Color32::BLUE,
            track_color: egui::Color32::YELLOW,
            ..test_style()
        };
        let step_scale = bipolar_step_scale(&[-1.0, 0.0, 1.0]);
        let arcs = [KnobArc::new(-90.0, 90.0, 0.5, ArcMapping::Normalized)];
        let output = context.run_ui(Default::default(), |ui| {
            ui.add(
                Knob::new(&state, P::Route0To1Octave, &step_scale, &arcs)
                    .style(style)
                    .preview_position(Some(0.75)),
            );
        });

        let primary = needle_points(&output, style.active_arc_color);
        let preview = needle_points(&output, style.preview_needle_color);
        let preview_arc_start = paths_with_color(&output, style.preview_arc_color)[0].points[0];
        let primary_direction = primary[1] - primary[0];
        let arc_direction = preview_arc_start - primary[0];
        assert!(
            (primary_direction.x * arc_direction.y - primary_direction.y * arc_direction.x).abs()
                < 1e-3
        );
        assert!(primary_direction.dot(arc_direction) > 0.0);
        assert!(preview[1].x > primary[1].x);

        let updated = context.run_ui(Default::default(), |ui| {
            ui.add(
                Knob::new(&state, P::Route0To1Octave, &step_scale, &arcs)
                    .style(style)
                    .preview_position(Some(0.25)),
            );
        });
        let updated_preview = needle_points(&updated, style.preview_needle_color);
        assert!(preview[1].x > primary[1].x);
        assert!(updated_preview[1].x < primary[1].x);
    }

    #[test]
    fn custom_geometry_scales_real_knob_without_clipping_its_arcs() {
        let (_, state, _) = test_context();
        let context = egui::Context::default();
        let style = KnobStyle {
            track_color: egui::Color32::YELLOW,
            ..test_style()
        };
        let arcs = [KnobArc::new(-90.0, 90.0, 0.0, ArcMapping::Normalized)];
        let geometry = KnobGeometry {
            radius: 25.0,
            arc_width: 8.0,
            needle_width: 4.0,
        };

        for scale in [1.0_f32, 2.0] {
            let mut rect = egui::Rect::NOTHING;
            let output = context.run_ui(Default::default(), |ui| {
                rect = ui
                    .add(
                        Knob::new(&state, P::Route0To1Octave, &MATRIX_SCALE, &arcs)
                            .style(style)
                            .scale(scale)
                            .geometry(geometry),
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
    fn matrix_300_degree_arc_starts_at_zero_and_follows_both_directions() {
        let (params, state, _) = test_context();
        let context = egui::Context::default();
        let style = KnobStyle {
            track_color: egui::Color32::YELLOW,
            ..test_style()
        };
        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized)];
        for (value, direction) in [
            (-0.25, -1.0),
            (0.25, 1.0),
            (-1.0, -1.0),
            (0.0, 0.0),
            (1.0, 1.0),
        ] {
            params.route_0_to_1_octave.set_value(value);
            let output = context.run_ui(Default::default(), |ui| {
                ui.add(Knob::new(&state, P::Route0To1Octave, &MATRIX_SCALE, &arcs).style(style));
            });
            let needle = needle_points(&output, style.active_arc_color);
            let center = needle[0];
            let radians = (value as f32 * 150.0 - 90.0).to_radians();
            assert!((needle[1].x - center.x - radians.cos() * 9.8).abs() < 1e-4);
            assert!((needle[1].y - center.y - radians.sin() * 9.8).abs() < 1e-4);
            if value != 0.0 {
                assert!((needle[1].x - center.x) * direction > 4.0);
            }
            let active = paths_with_color(&output, style.active_arc_color);
            if value == 0.0 {
                assert!(active.is_empty());
            } else {
                assert_eq!(active.len(), 1);
                assert!((active[0].points[0].x - center.x).abs() < 1e-4);
                assert!(active[0].points[0].y < center.y);
                assert!((active[0].points[1].x - center.x) * value.signum() as f32 > 0.0);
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
    fn horizontal_arrows_jump_ten_steps_and_keep_focus_until_tab() {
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
                        let arcs = [KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized)];
                        for id in [P::Route0To1Octave, P::Route0To2Octave] {
                            let response = ui.add(
                                Knob::new(&state, id, &MATRIX_SCALE, &arcs).style(test_style()),
                            );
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

        // On a -1..=1 scale with 0.01 steps, one Right press equals ten Up presses (0.1 plain).
        frame(vec![key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_1_octave.read() - 0.1).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));
        assert!(!context.memory(|memory| memory.has_focus(ids[1])));
        assert_eq!(params.route_0_to_2_octave.read(), 0.0);

        frame(vec![key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_1_octave.read() - 0.2).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        // Two Right events in one frame (key repeat) jump twenty unit steps (0.2 plain).
        frame(vec![key(egui::Key::ArrowRight), key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_1_octave.read() - 0.4).abs() < 1e-6);

        frame(vec![key(egui::Key::ArrowLeft)]);
        assert!((params.route_0_to_1_octave.read() - 0.3).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        // Up and Down still step by one unit step.
        frame(vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() - 0.31).abs() < 1e-6);
        frame(vec![key(egui::Key::ArrowDown)]);
        assert!((params.route_0_to_1_octave.read() - 0.3).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));
        assert_eq!(params.route_0_to_2_octave.read(), 0.0);

        // Jumps clamp at the host grid endpoints without moving focus.
        params.route_0_to_1_octave.set_value(0.95);
        frame(vec![key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_1_octave.read() - 1.0).abs() < 1e-6);
        params.route_0_to_1_octave.set_value(-0.95);
        frame(vec![key(egui::Key::ArrowLeft)]);
        assert!((params.route_0_to_1_octave.read() + 1.0).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));

        // Tab moves focus to the next knob; Left/Right then adjust that knob instead.
        frame(vec![key(egui::Key::Tab)]);
        assert!(!context.memory(|memory| memory.has_focus(ids[0])));
        assert!(context.memory(|memory| memory.has_focus(ids[1])));
        frame(vec![key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_2_octave.read() - 0.1).abs() < 1e-6);
        assert!((params.route_0_to_1_octave.read() + 1.0).abs() < 1e-6);
        assert!(context.memory(|memory| memory.has_focus(ids[1])));

        // Clicking another knob and pressing Left in the very same frame keeps
        // focus on the clicked knob and applies the 10-step Left jump.
        params.route_0_to_1_octave.set_value(0.5);
        frame(vec![
            egui::Event::PointerMoved(first),
            pointer(first, true),
            key(egui::Key::ArrowLeft),
        ]);
        assert!(context.memory(|memory| memory.has_focus(ids[0])));
        assert!(!context.memory(|memory| memory.has_focus(ids[1])));
        assert!((params.route_0_to_1_octave.read() - 0.4).abs() < 1e-6);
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
    fn modified_arrow_keys_do_not_step_value_or_move_focus() {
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

        for key in [
            egui::Key::ArrowUp,
            egui::Key::ArrowDown,
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
        ] {
            for modifiers in [
                egui::Modifiers {
                    ctrl: true,
                    ..Default::default()
                },
                egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
                egui::Modifiers {
                    alt: true,
                    ..Default::default()
                },
            ] {
                render_knob(
                    &context,
                    &state,
                    id,
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                );
            }
        }
        assert!(params.route_0_to_1_octave.read().abs() < 1e-6);
        assert!(bridge.calls.lock().unwrap().is_empty());

        // Plain arrow keys still step the knob, proving focus stayed put.
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowUp)]);
        assert!((params.route_0_to_1_octave.read() - 0.01).abs() < 1e-6);
        render_knob(&context, &state, id, vec![key(egui::Key::ArrowRight)]);
        assert!((params.route_0_to_1_octave.read() - 0.11).abs() < 1e-6);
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
