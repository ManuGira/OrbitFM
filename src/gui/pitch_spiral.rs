use std::sync::OnceLock;

use super::theme;
use crate::spiral::SPIRAL_MAX_RADIUS;
use crate::visualization::{
    DISPLAY_PITCH_MAX, DISPLAY_PITCH_MIN, PitchDisplayRange, PitchSnapshot, PitchSnapshotFrame,
    SpiralPoint, classify_pitch, pitch_to_spiral,
};

static SPIRAL_COORDINATES: OnceLock<Vec<SpiralPoint>> = OnceLock::new();

#[derive(Clone, Copy)]
struct OperatorVisibility {
    visible: [bool; 4],
}

impl Default for OperatorVisibility {
    fn default() -> Self {
        Self { visible: [true; 4] }
    }
}

fn visibility_id() -> egui::Id {
    egui::Id::new("orbitfm.pitch-spiral.operator-visibility")
}

fn spiral_points(center: egui::Pos2, scale: f32) -> Vec<egui::Pos2> {
    SPIRAL_COORDINATES
        .get_or_init(|| {
            (0..=1_016)
                .map(|step| {
                    let pitch = DISPLAY_PITCH_MIN + step as f32 * 0.25;
                    pitch_to_spiral(pitch, 0.0).expect("spiral pitch must be in range")
                })
                .collect()
        })
        .iter()
        .filter_map(|point| {
            let point = egui::pos2(center.x + point.x * scale, center.y - point.y * scale);
            (point.x.is_finite() && point.y.is_finite()).then_some(point)
        })
        .collect()
}

pub(super) fn cached_frame(ui: &egui::Ui, snapshot: &PitchSnapshot) -> PitchSnapshotFrame {
    let id = egui::Id::new("orbitfm.pitch-spiral.snapshot");
    let latest = snapshot.read_latest();
    ui.ctx().data_mut(|data| {
        if let Some(frame) = latest {
            data.insert_temp(id, frame);
            frame
        } else {
            data.get_temp::<PitchSnapshotFrame>(id).unwrap_or_default()
        }
    })
}

fn screen_point(center: egui::Pos2, scale: f32, pitch: f32, octave_up: f32) -> Option<egui::Pos2> {
    let point = pitch_to_spiral(pitch, octave_up)?;
    let point = egui::pos2(center.x + point.x * scale, center.y - point.y * scale);
    (point.x.is_finite() && point.y.is_finite()).then_some(point)
}

pub(super) fn show(ui: &mut egui::Ui, frame: &PitchSnapshotFrame) {
    ui.group(|ui| {
        ui.label(egui::RichText::new("Live Operator Pitch Spiral").heading());
        ui.label("Only the most recent note is shown; its pitch remains after release.");
        let mut visibility = ui
            .ctx()
            .data_mut(|data| data.get_temp::<OperatorVisibility>(visibility_id()))
            .unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            for (operator, color) in theme::OPERATOR_COLORS.iter().copied().enumerate() {
                ui.checkbox(
                    &mut visibility.visible[operator],
                    egui::RichText::new(format!("Op {operator}")).color(color),
                );
            }
        });
        ui.ctx()
            .data_mut(|data| data.insert_temp(visibility_id(), visibility));

        let side = ui.available_width().clamp(220.0, 360.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);

        let center = rect.center();
        let maximum_radius = SPIRAL_MAX_RADIUS;
        let scale = rect.width().min(rect.height()) * 0.43 / maximum_radius;
        painter.add(egui::Shape::line(
            spiral_points(center, scale),
            egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
        ));
        let chart_radius = maximum_radius * scale;
        painter.circle_stroke(
            center,
            chart_radius,
            egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
        painter.line_segment(
            [center - egui::vec2(4.0, 0.0), center + egui::vec2(4.0, 0.0)],
            egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
        );
        painter.line_segment(
            [center - egui::vec2(0.0, 4.0), center + egui::vec2(0.0, 4.0)],
            egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()),
        );

        let mut off_scale = Vec::new();
        if let Some(voice) = frame.displayed_voice {
            for operator in (0..theme::OPERATOR_COLORS.len()).rev() {
                let color = theme::OPERATOR_COLORS[operator];
                if !visibility.visible[operator] {
                    continue;
                }
                let pitch = frame.result_pitches[voice][operator];
                let octave_up = frame.octave_ups[operator];
                if let Some(point) = screen_point(
                    center,
                    scale,
                    frame.base_pitches[operator],
                    frame.base_octave_ups[operator],
                ) {
                    painter.circle_stroke(point, 5.2, egui::Stroke::new(1.2_f32, color));
                }
                match classify_pitch(pitch) {
                    PitchDisplayRange::InRange => {
                        if let Some(point) = screen_point(center, scale, pitch, octave_up) {
                            painter.circle_filled(point, 3.2, color);
                            painter.circle_stroke(
                                point,
                                4.4,
                                egui::Stroke::new(0.8_f32, ui.visuals().extreme_bg_color),
                            );
                        }
                    }
                    PitchDisplayRange::Below | PitchDisplayRange::Above => {
                        let boundary = if classify_pitch(pitch) == PitchDisplayRange::Below {
                            DISPLAY_PITCH_MIN
                        } else {
                            DISPLAY_PITCH_MAX
                        };
                        if let Some(point) = screen_point(center, scale, boundary, octave_up) {
                            let radius = 4.0;
                            painter.line_segment(
                                [
                                    point - egui::vec2(radius, radius),
                                    point + egui::vec2(radius, radius),
                                ],
                                egui::Stroke::new(1.6_f32, color),
                            );
                            painter.line_segment(
                                [
                                    point + egui::vec2(-radius, radius),
                                    point + egui::vec2(radius, -radius),
                                ],
                                egui::Stroke::new(1.6_f32, color),
                            );
                        }
                        off_scale.push((voice, operator, pitch, classify_pitch(pitch)));
                    }
                    PitchDisplayRange::NonFinite => {
                        off_scale.push((voice, operator, pitch, PitchDisplayRange::NonFinite));
                    }
                }
            }
        }

        ui.label(format!(
            "Displayed range: {DISPLAY_PITCH_MIN:.0}..={DISPLAY_PITCH_MAX:.0} st"
        ));
        match frame.displayed_voice {
            Some(voice) if frame.active_voices[voice] => {
                ui.label(format!("Most recent voice: {}", voice + 1));
            }
            Some(voice) => {
                ui.label(format!(
                    "Most recent voice: {} (ended; pitch held)",
                    voice + 1
                ));
            }
            None => {
                ui.label("No voice received.");
            }
        }
        for (voice, operator, pitch, range) in off_scale {
            let description = match range {
                PitchDisplayRange::Below => "below -64 st",
                PitchDisplayRange::Above => "above +190 st",
                PitchDisplayRange::NonFinite => "non-finite result_pitch",
                PitchDisplayRange::InRange => continue,
            };
            ui.colored_label(
                theme::OPERATOR_COLORS[operator],
                format!(
                    "Voice {} · Op {operator}: {pitch:.2} st ({description})",
                    voice + 1
                ),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::theme;
    use super::{
        OperatorVisibility, cached_frame, screen_point, show, spiral_points, visibility_id,
    };
    use crate::visualization::{PitchSnapshot, PitchSnapshotFrame};

    fn render(context: &egui::Context, snapshot: &PitchSnapshot, time: f64) -> egui::FullOutput {
        context.run_ui(
            egui::RawInput {
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let frame = cached_frame(ui, snapshot);
                show(ui, &frame);
            },
        )
    }

    fn operator_point(output: &egui::FullOutput) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle) if circle.fill == theme::OPERATOR_COLORS[0] => {
                    Some(circle.center)
                }
                _ => None,
            })
            .expect("first operator point should be rendered")
    }

    fn operator_base_point(output: &egui::FullOutput) -> egui::Pos2 {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Circle(circle)
                    if circle.fill == egui::Color32::TRANSPARENT
                        && circle.stroke.color == theme::OPERATOR_COLORS[0] =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .expect("first operator base point should be rendered")
    }

    fn operator_markers(output: &egui::FullOutput, color: egui::Color32) -> usize {
        output
            .shapes
            .iter()
            .filter(|clipped| {
                matches!(
                    &clipped.shape,
                    egui::Shape::Circle(circle)
                        if circle.fill == color
                            || (circle.fill == egui::Color32::TRANSPARENT
                                && circle.stroke.color == color)
                )
            })
            .count()
    }

    #[test]
    fn cached_spiral_matches_uncached_geometry_at_different_sizes() {
        for (center, scale) in [
            (egui::pos2(100.0, 100.0), 0.4),
            (egui::pos2(240.0, 180.0), 0.8),
        ] {
            let expected: Vec<_> = (0..=1_016)
                .filter_map(|step| {
                    let pitch = crate::visualization::DISPLAY_PITCH_MIN + step as f32 * 0.25;
                    screen_point(center, scale, pitch, 0.0)
                })
                .collect();
            assert_eq!(spiral_points(center, scale), expected);
        }
    }

    #[test]
    fn renders_latest_pitch_without_pointer_input() {
        let context = egui::Context::default();
        let snapshot = PitchSnapshot::default();

        for frame in 0..4 {
            render(&context, &snapshot, frame as f64 * 0.1);
        }

        let mut frame = PitchSnapshotFrame {
            displayed_voice: Some(0),
            ..PitchSnapshotFrame::default()
        };
        frame.active_voices[0] = true;
        frame.result_pitches[0] = [60.0; 4];
        snapshot.publish(&frame);
        let first = render(&context, &snapshot, 0.4);
        frame.result_pitches[0] = [72.0; 4];
        snapshot.publish(&frame);
        let second = render(&context, &snapshot, 0.5);
        assert_ne!(operator_point(&first), operator_point(&second));
    }

    #[test]
    fn renders_a_static_operator_outline_and_moving_filled_point() {
        let context = egui::Context::default();
        let snapshot = PitchSnapshot::default();
        let mut frame = PitchSnapshotFrame {
            displayed_voice: Some(0),
            base_pitches: [60.0; 4],
            ..PitchSnapshotFrame::default()
        };
        frame.active_voices[0] = true;
        frame.result_pitches[0] = [60.0; 4];
        snapshot.publish(&frame);
        let first = render(&context, &snapshot, 0.0);

        frame.result_pitches[0][0] = 72.0;
        snapshot.publish(&frame);
        let second = render(&context, &snapshot, 0.1);

        assert_eq!(operator_base_point(&first), operator_base_point(&second));
        assert_ne!(operator_point(&first), operator_point(&second));
        assert_eq!(operator_base_point(&first), operator_point(&first));
    }

    #[test]
    fn operator_checkboxes_control_both_spiral_markers() {
        let context = egui::Context::default();
        let snapshot = PitchSnapshot::default();
        let mut frame = PitchSnapshotFrame {
            displayed_voice: Some(0),
            base_pitches: [60.0; 4],
            ..PitchSnapshotFrame::default()
        };
        frame.active_voices[0] = true;
        frame.result_pitches[0] = [72.0; 4];
        snapshot.publish(&frame);
        context.data_mut(|data| {
            data.insert_temp(
                visibility_id(),
                OperatorVisibility {
                    visible: [false, true, true, true],
                },
            );
        });

        let output = render(&context, &snapshot, 0.0);

        assert_eq!(operator_markers(&output, theme::OPERATOR_COLORS[0]), 0);
        assert!(operator_markers(&output, theme::OPERATOR_COLORS[1]) >= 2);
        for operator in 0..4 {
            assert!(output.shapes.iter().any(|clipped| {
                matches!(
                    &clipped.shape,
                    egui::Shape::Text(text)
                        if text.galley.job.text == format!("Op {operator}")
                )
            }));
        }
    }

    #[test]
    fn operators_render_with_red_above_yellow_green_and_cyan() {
        let context = egui::Context::default();
        let snapshot = PitchSnapshot::default();
        let mut frame = PitchSnapshotFrame {
            displayed_voice: Some(0),
            base_pitches: [60.0; 4],
            ..PitchSnapshotFrame::default()
        };
        frame.active_voices[0] = true;
        frame.result_pitches[0] = [60.0; 4];
        snapshot.publish(&frame);

        let output = render(&context, &snapshot, 0.0);
        let positions: Vec<_> = theme::OPERATOR_COLORS
            .iter()
            .map(|color| {
                output
                    .shapes
                    .iter()
                    .position(|clipped| {
                        matches!(
                            &clipped.shape,
                            egui::Shape::Circle(circle) if circle.fill == *color
                        )
                    })
                    .expect("operator live marker")
            })
            .collect();

        assert!(positions[0] > positions[1]);
        assert!(positions[1] > positions[2]);
        assert!(positions[2] > positions[3]);
    }
}
