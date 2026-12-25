use truce::params::ParamUnit;

use super::{KnobArc, KnobGeometry, KnobStyle, StepScale};

const BASE_FONT_SIZE: f32 = 9.0;
const MIN_OUTER_MARGIN: f32 = 3.0;
const TEXT_GAP: f32 = 2.0;
/// Space reserved below the text anchor for a 9 pt label and bottom margin.
const TEXT_HEIGHT_RESERVE: f32 = 19.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcStroke {
    pub center: egui::Pos2,
    pub radius: f32,
    /// Radians in egui's coordinate system (zero along +x, positive clockwise).
    pub start_angle: f32,
    pub end_angle: f32,
    pub color: egui::Color32,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineStroke {
    pub start: egui::Pos2,
    pub end: egui::Pos2,
    pub color: egui::Color32,
    pub width: f32,
}

/// One display arc's track and (when non-degenerate) active sweep.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcScene {
    pub track: ArcStroke,
    pub active: Option<ArcStroke>,
}

/// Complete list of primitives to paint for one frame, with no drawing side effects.
#[derive(Debug, Clone, PartialEq)]
pub struct KnobScene {
    pub arcs: Vec<ArcScene>,
    pub primary_needle: LineStroke,
    pub preview_arc: Option<ArcStroke>,
    pub preview_needle: Option<LineStroke>,
    pub text: String,
    pub text_pos: egui::Pos2,
    pub font_size: f32,
    pub text_color: egui::Color32,
}

#[derive(Debug, Clone)]
pub struct KnobLayout {
    pub size: egui::Vec2,
    pub scale: f32,
    pub center_y_offset: f32,
    pub radius: f32,
    pub arc_radii: Vec<f32>,
    pub text_offset_from_center: f32,
}

impl KnobLayout {
    pub fn new(geometry: KnobGeometry, arcs: &[KnobArc], scale: f32) -> Self {
        // Active arcs are twice the track width, so half their stroke reaches
        // exactly `arc_width * width_scale` from each arc's center line.
        let base_outer_extent = arcs
            .iter()
            .map(|arc| geometry.radius + arc.radius_offset + geometry.arc_width * arc.width_scale)
            .fold(geometry.radius + geometry.arc_width * 0.25, f32::max);
        let base_padding = geometry.arc_width.max(MIN_OUTER_MARGIN);
        let base_center_y_offset = base_outer_extent + base_padding;
        let base_size = egui::vec2(
            2.0 * base_center_y_offset,
            base_center_y_offset + base_outer_extent + TEXT_GAP + TEXT_HEIGHT_RESERVE,
        );
        Self {
            size: base_size * scale,
            scale,
            center_y_offset: base_center_y_offset * scale,
            radius: geometry.radius * scale,
            arc_radii: arcs
                .iter()
                .map(|arc| (geometry.radius + arc.radius_offset) * scale)
                .collect(),
            text_offset_from_center: (base_outer_extent + TEXT_GAP) * scale,
        }
    }
}

pub struct SceneInput<'a> {
    pub rect: egui::Rect,
    pub layout: &'a KnobLayout,
    pub geometry: KnobGeometry,
    pub arcs: &'a [KnobArc],
    pub style: &'a KnobStyle,
    pub preview_position: Option<f64>,
    pub step_scale: &'a StepScale,
    pub normalized: f64,
    pub plain: f64,
    pub text: String,
}

pub fn build_scene(input: SceneInput<'_>) -> Result<KnobScene, &'static str> {
    let SceneInput {
        rect,
        layout,
        geometry,
        arcs,
        style,
        preview_position,
        step_scale,
        normalized,
        plain,
        text,
    } = input;
    let center = egui::pos2(rect.center().x, rect.top() + layout.center_y_offset);
    let radius = layout.radius;
    let scale = layout.scale;
    let normal_position = step_scale.position_of_normalized(normalized);

    let mut arc_scenes = Vec::with_capacity(arcs.len());
    let mut primary_angle = 0.0_f32;
    for (index, (arc, &arc_radius)) in arcs.iter().zip(&layout.arc_radii).enumerate() {
        let min_angle = angle_from_top(arc.angle_min);
        let max_angle = angle_from_top(arc.angle_max);
        let mapped = arc.mapping.map(normal_position as f32, plain);
        if !mapped.is_finite() {
            return Err("knob arc mapping must be finite");
        }
        let mapped = mapped.clamp(0.0, 1.0);
        let angle = min_angle + (max_angle - min_angle) * mapped;
        let center_angle = min_angle + (max_angle - min_angle) * arc.origin;
        if index == 0 {
            primary_angle = angle;
        }
        let active = non_degenerate_arc(
            center,
            arc_radius,
            center_angle,
            angle,
            style.active_arc_color,
            geometry.arc_width * 2.0 * arc.width_scale * scale,
        );
        arc_scenes.push(ArcScene {
            track: ArcStroke {
                center,
                radius: arc_radius,
                start_angle: min_angle,
                end_angle: max_angle,
                color: style.track_color,
                width: geometry.arc_width * arc.width_scale * scale,
            },
            active,
        });
    }

    let primary_needle = needle(
        center,
        primary_angle,
        radius * 0.7,
        geometry.needle_width * scale,
        style.active_arc_color,
    );

    let (preview_arc, preview_needle) = match preview_position {
        Some(position) => {
            let primary_arc = arcs[0];
            let min_angle = angle_from_top(primary_arc.angle_min);
            let max_angle = angle_from_top(primary_arc.angle_max);
            let preview_grid_position = step_scale.position_of_normalized(position) as f32;
            let preview_angle = min_angle + (max_angle - min_angle) * preview_grid_position;
            (
                non_degenerate_arc(
                    center,
                    radius,
                    primary_angle,
                    preview_angle,
                    style.preview_arc_color,
                    geometry.arc_width * 0.5 * scale,
                ),
                Some(needle(
                    center,
                    preview_angle,
                    radius * 0.62,
                    geometry.needle_width / 3.0 * scale,
                    style.preview_needle_color,
                )),
            )
        }
        None => (None, None),
    };

    Ok(KnobScene {
        arcs: arc_scenes,
        primary_needle,
        preview_arc,
        preview_needle,
        text,
        text_pos: egui::pos2(rect.center().x, center.y + layout.text_offset_from_center),
        font_size: BASE_FONT_SIZE * layout.scale,
        text_color: style.text_color,
    })
}

pub fn format_plain_with_decimals(decimals: usize, plain: f64, unit: ParamUnit) -> String {
    match unit {
        ParamUnit::Percent => format!("{plain:.decimals$}%"),
        ParamUnit::None | ParamUnit::Pan => format!("{plain:.decimals$}"),
        _ => format!("{plain:.decimals$} {}", unit.as_str()),
    }
}

fn needle(
    center: egui::Pos2,
    angle: f32,
    length: f32,
    width: f32,
    color: egui::Color32,
) -> LineStroke {
    LineStroke {
        start: center,
        end: center + egui::vec2(angle.cos(), angle.sin()) * length,
        color,
        width,
    }
}

fn non_degenerate_arc(
    center: egui::Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    color: egui::Color32,
    width: f32,
) -> Option<ArcStroke> {
    if (end_angle - start_angle).abs() < f32::EPSILON {
        None
    } else {
        Some(ArcStroke {
            center,
            radius,
            start_angle,
            end_angle,
            color,
            width,
        })
    }
}

pub fn paint_scene(painter: &egui::Painter, scene: &KnobScene) {
    for arc in &scene.arcs {
        paint_arc(painter, &arc.track);
        if let Some(active) = &arc.active {
            paint_arc(painter, active);
        }
    }
    paint_line(painter, &scene.primary_needle);
    if let Some(preview_arc) = &scene.preview_arc {
        paint_arc(painter, preview_arc);
    }
    if let Some(preview_needle) = &scene.preview_needle {
        paint_line(painter, preview_needle);
    }
    painter.text(
        scene.text_pos,
        egui::Align2::CENTER_TOP,
        &scene.text,
        egui::FontId::proportional(scene.font_size),
        scene.text_color,
    );
}

fn paint_line(painter: &egui::Painter, line: &LineStroke) {
    painter.line_segment(
        [line.start, line.end],
        egui::Stroke::new(line.width, line.color),
    );
}

fn paint_arc(painter: &egui::Painter, arc: &ArcStroke) {
    let sweep = arc.end_angle - arc.start_angle;
    if sweep.abs() < f32::EPSILON {
        return;
    }
    // Overlapping turns cannot add visible coverage beyond one complete circle.
    let sweep = sweep.clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
    let segments = ((sweep.abs() / std::f32::consts::TAU * 64.0).ceil() as usize).max(2);
    let points = (0..=segments)
        .map(|index| {
            let angle = arc.start_angle + sweep * index as f32 / segments as f32;
            arc.center + egui::vec2(angle.cos(), angle.sin()) * arc.radius
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        egui::Stroke::new(arc.width, arc.color),
    ));
}

pub fn angle_from_top(degrees: f32) -> f32 {
    degrees.to_radians() - std::f32::consts::FRAC_PI_2
}

#[cfg(test)]
mod tests {
    use truce::params::{ParamRange, ParamUnit};

    use super::*;
    use crate::gui::widgets::{ArcMapping, ValueFormat};

    fn style() -> KnobStyle {
        KnobStyle {
            active_arc_color: egui::Color32::RED,
            preview_arc_color: egui::Color32::BLUE,
            preview_needle_color: egui::Color32::GREEN,
            track_color: egui::Color32::YELLOW,
            text_color: egui::Color32::WHITE,
            value_format: ValueFormat::Host,
        }
    }

    fn bipolar_scale() -> StepScale {
        StepScale::new(
            &[-1.0, -0.5, 0.0, 0.5, 1.0],
            ParamRange::Linear {
                min: -1.0,
                max: 1.0,
            },
        )
        .unwrap()
    }

    fn build_for(
        value_plain: f64,
        style: &KnobStyle,
        arcs: &[KnobArc],
        scale: f32,
        geometry: KnobGeometry,
        preview_position: Option<f64>,
    ) -> KnobScene {
        let layout = KnobLayout::new(geometry, arcs, scale);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, layout.size);
        let step_scale = bipolar_scale();
        let range = ParamRange::Linear {
            min: -1.0,
            max: 1.0,
        };
        build_scene(SceneInput {
            rect,
            layout: &layout,
            geometry,
            arcs,
            style,
            preview_position,
            step_scale: &step_scale,
            normalized: range.normalize(value_plain),
            plain: value_plain,
            text: "value".to_owned(),
        })
        .unwrap()
    }

    #[test]
    fn default_layout_matches_base_rect_and_center() {
        let geometry = KnobGeometry::default();
        let arcs = [KnobArc::new(-135.0, 135.0, 0.5, ArcMapping::Normalized)];
        let layout = KnobLayout::new(geometry, &arcs, 1.0);
        assert_eq!(layout.size, egui::vec2(38.0, 56.0));
        assert_eq!(layout.center_y_offset, 19.0);
        assert_eq!(layout.text_offset_from_center, 18.0);
        assert_eq!(layout.arc_radii, vec![14.0]);
    }

    fn assert_arc_unclipped(stroke: &ArcStroke, rect: egui::Rect) {
        let half = stroke.width * 0.5;
        for step in 0..=64 {
            let t = step as f32 / 64.0;
            let angle = stroke.start_angle + (stroke.end_angle - stroke.start_angle) * t;
            let point = stroke.center + egui::vec2(angle.cos(), angle.sin()) * stroke.radius;
            assert!(
                point.x - half >= rect.left() - 1e-3
                    && point.x + half <= rect.right() + 1e-3
                    && point.y - half >= rect.top() - 1e-3
                    && point.y + half <= rect.bottom() + 1e-3,
                "arc point {point:?} with half width {half} escapes rect {rect:?}"
            );
        }
    }

    fn assert_line_unclipped(line: &LineStroke, rect: egui::Rect) {
        let half = line.width * 0.5;
        for point in [line.start, line.end] {
            assert!(
                point.x - half >= rect.left() - 1e-3
                    && point.x + half <= rect.right() + 1e-3
                    && point.y - half >= rect.top() - 1e-3
                    && point.y + half <= rect.bottom() + 1e-3,
                "line point {point:?} with half width {half} escapes rect {rect:?}"
            );
        }
    }

    #[test]
    fn strokes_and_positions_scale_proportionally() {
        let arcs = [
            KnobArc::new(-135.0, 135.0, 0.0, ArcMapping::Normalized),
            KnobArc::new(-135.0, 135.0, 0.5, ArcMapping::FractionalPlain).with_geometry(-4.0, 0.5),
        ];
        let geometry = KnobGeometry {
            radius: 18.0,
            arc_width: 3.0,
            needle_width: 4.0,
        };
        let base = build_for(0.3, &style(), &arcs, 1.0, geometry, Some(0.75));

        for scale in [0.5_f32, 0.7, 2.0, 3.0] {
            let scaled = build_for(0.3, &style(), &arcs, scale, geometry, Some(0.75));
            assert!((scaled.font_size - base.font_size * scale).abs() < 1e-4);
            for (base_arc, scaled_arc) in base.arcs.iter().zip(&scaled.arcs) {
                assert!((scaled_arc.track.width - base_arc.track.width * scale).abs() < 1e-4);
                assert!((scaled_arc.track.radius - base_arc.track.radius * scale).abs() < 1e-4);
                let b_active = base_arc.active.unwrap();
                let s_active = scaled_arc.active.unwrap();
                assert!((s_active.width - b_active.width * scale).abs() < 1e-4);
                assert!((s_active.radius - b_active.radius * scale).abs() < 1e-4);
            }

            let b_needle = base.primary_needle;
            let s_needle = scaled.primary_needle;
            assert!((s_needle.width - b_needle.width * scale).abs() < 1e-4);
            let b_vec = b_needle.end - b_needle.start;
            let s_vec = s_needle.end - s_needle.start;
            assert!((s_vec.x - b_vec.x * scale).abs() < 1e-4);
            assert!((s_vec.y - b_vec.y * scale).abs() < 1e-4);

            let b_preview_arc = base.preview_arc.unwrap();
            let s_preview_arc = scaled.preview_arc.unwrap();
            assert!((s_preview_arc.width - b_preview_arc.width * scale).abs() < 1e-4);
            assert!((s_preview_arc.radius - b_preview_arc.radius * scale).abs() < 1e-4);
            let b_preview_needle = base.preview_needle.unwrap();
            let s_preview_needle = scaled.preview_needle.unwrap();
            assert!((s_preview_needle.width - b_preview_needle.width * scale).abs() < 1e-4);
            let b_pv = b_preview_needle.end - b_preview_needle.start;
            let s_pv = s_preview_needle.end - s_preview_needle.start;
            assert!((s_pv.x - b_pv.x * scale).abs() < 1e-4);
            assert!((s_pv.y - b_pv.y * scale).abs() < 1e-4);
        }
    }

    #[test]
    fn layout_keeps_strokes_unclipped_and_text_below_arcs() {
        let arcs = [
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized),
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::FractionalPlain).with_geometry(-4.0, 0.5),
        ];
        let geometry = KnobGeometry {
            radius: 25.0,
            arc_width: 8.0,
            needle_width: 4.0,
        };

        for scale in [0.5_f32, 0.7, 1.0, 3.0] {
            for value in [-0.6_f64, 0.6] {
                let scene = build_for(value, &style(), &arcs, scale, geometry, Some(0.8));
                let layout = KnobLayout::new(geometry, &arcs, scale);
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, layout.size);
                for arc in &scene.arcs {
                    assert_arc_unclipped(&arc.track, rect);
                    if let Some(active) = &arc.active {
                        assert_arc_unclipped(active, rect);
                    }
                }
                assert_line_unclipped(&scene.primary_needle, rect);
                if let Some(preview_arc) = &scene.preview_arc {
                    assert_arc_unclipped(preview_arc, rect);
                }
                if let Some(preview_needle) = &scene.preview_needle {
                    assert_line_unclipped(preview_needle, rect);
                }
                let mut bottommost_stroke = f32::NEG_INFINITY;
                for arc in &scene.arcs {
                    for stroke in std::iter::once(&arc.track).chain(arc.active.iter()) {
                        bottommost_stroke = bottommost_stroke
                            .max(stroke.center.y + stroke.radius + stroke.width * 0.5);
                    }
                }
                assert!(scene.text_pos.y > bottommost_stroke);
                assert!(scene.text_pos.y < rect.bottom());
            }
        }
    }

    #[test]
    fn arc_sweeps_run_from_origin_in_both_directions_and_vanish_at_origin() {
        let arcs = [KnobArc::new(-90.0, 90.0, 0.5, ArcMapping::Normalized)];
        let center_angle = angle_from_top(0.0);

        let zero = build_for(0.0, &style(), &arcs, 1.0, KnobGeometry::default(), None);
        assert!(zero.arcs[0].active.is_none());
        assert!((zero.primary_needle.end.x - zero.primary_needle.start.x).abs() < 1e-4);

        let positive = build_for(0.5, &style(), &arcs, 1.0, KnobGeometry::default(), None);
        let active = positive.arcs[0].active.unwrap();
        assert!((active.start_angle - center_angle).abs() < 1e-5);
        assert!(active.end_angle > active.start_angle);
        assert_eq!(active.width, 4.0);
        assert_eq!(positive.arcs[0].track.width, 2.0);

        let negative = build_for(-0.5, &style(), &arcs, 1.0, KnobGeometry::default(), None);
        let active = negative.arcs[0].active.unwrap();
        assert!((active.start_angle - center_angle).abs() < 1e-5);
        assert!(active.end_angle < active.start_angle);
    }

    #[test]
    fn secondary_arc_config_uses_its_own_mapping_radius_and_width() {
        let arcs = [
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::Normalized),
            KnobArc::new(-150.0, 150.0, 0.5, ArcMapping::FractionalPlain).with_geometry(2.0, 0.5),
        ];
        let geometry = KnobGeometry::default();
        let layout = KnobLayout::new(geometry, &arcs, 1.0);
        let values: Vec<f64> = (-128..=128).map(f64::from).collect();
        let scale = StepScale::new(
            &values,
            ParamRange::Linear {
                min: -128.0,
                max: 128.0,
            },
        )
        .unwrap();
        let scene = build_scene(SceneInput {
            rect: egui::Rect::from_min_size(egui::Pos2::ZERO, layout.size),
            layout: &layout,
            geometry,
            arcs: &arcs,
            style: &style(),
            preview_position: None,
            step_scale: &scale,
            normalized: 0.5,
            plain: 0.25,
            text: format_plain_with_decimals(2, 0.25, ParamUnit::Semitones),
        })
        .unwrap();
        assert_eq!(scene.arcs.len(), 2);
        assert_eq!(scene.arcs[1].track.radius, 16.0);
        assert_eq!(scene.arcs[1].track.width, 1.0);
        let second_active = scene.arcs[1].active.unwrap();
        let expected_end = angle_from_top(-150.0) + 300_f32.to_radians() * 0.75;
        assert!((second_active.end_angle - expected_end).abs() < 1e-5);
        assert_eq!(scene.text, "0.25 st");
    }

    #[test]
    fn preview_overlay_draws_between_primary_and_preview_positions() {
        let arcs = [KnobArc::new(-90.0, 90.0, 0.5, ArcMapping::Normalized)];
        let scene = build_for(
            0.0,
            &style(),
            &arcs,
            1.0,
            KnobGeometry::default(),
            Some(0.75),
        );
        let preview_arc = scene.preview_arc.expect("preview arc");
        let preview_needle = scene.preview_needle.expect("preview needle");
        assert!((preview_arc.width - 1.0).abs() < 1e-6);
        assert!((preview_needle.width - 1.0).abs() < 1e-6);
        assert!(preview_needle.end.x > preview_needle.start.x);
    }

    #[test]
    fn scene_rejects_non_finite_fractional_input() {
        let arcs = [KnobArc::new(-90.0, 90.0, 0.5, ArcMapping::FractionalPlain)];
        let layout = KnobLayout::new(KnobGeometry::default(), &arcs, 1.0);
        let result = build_scene(SceneInput {
            rect: egui::Rect::from_min_size(egui::Pos2::ZERO, layout.size),
            layout: &layout,
            geometry: KnobGeometry::default(),
            arcs: &arcs,
            style: &style(),
            preview_position: None,
            step_scale: &bipolar_scale(),
            normalized: 0.5,
            plain: f64::NAN,
            text: String::new(),
        });
        assert!(result.is_err());
    }

    #[test]
    fn custom_decimals_format_attaches_percent_without_space() {
        assert_eq!(
            format_plain_with_decimals(2, 12.25, ParamUnit::Semitones),
            "12.25 st"
        );
        assert_eq!(
            format_plain_with_decimals(1, 50.0, ParamUnit::Percent),
            "50.0%"
        );
        assert_eq!(format_plain_with_decimals(1, 0.5, ParamUnit::None), "0.5");
    }
}
