mod param_info;
mod scale;

pub use param_info::cached_param_info;
pub use scale::StepScale;

use truce::params::Params;
use truce::prelude::PluginContext;

const KNOB_SIZE: egui::Vec2 = egui::vec2(38.0, 56.0);

/// Colors and clockwise angles in degrees, with zero degrees pointing up.
/// `secondary_position` is an optional absolute normalized host position.
pub struct KnobStyle {
    pub active_arc_color: egui::Color32,
    pub secondary_arc_color: egui::Color32,
    pub secondary_needle_color: egui::Color32,
    pub track_color: egui::Color32,
    pub text_color: egui::Color32,
    pub text_decimals: Option<usize>,
    pub secondary_position: Option<f32>,
}

/// A concentric display arc. `map_position` receives the normal visual
/// position and the current plain parameter value, and returns a 0..=1 position.
#[derive(Clone, Copy)]
pub struct KnobArc {
    pub angle_min: f32,
    pub angle_max: f32,
    pub origin: f32,
    pub map_position: fn(f32, f64) -> f32,
    pub radius_offset: f32,
    pub width_scale: f32,
}

impl KnobArc {
    pub const fn new(
        angle_min: f32,
        angle_max: f32,
        origin: f32,
        map_position: fn(f32, f64) -> f32,
    ) -> Self {
        Self {
            angle_min,
            angle_max,
            origin,
            map_position,
            radius_offset: 0.0,
            width_scale: 1.0,
        }
    }

    pub const fn with_geometry(mut self, radius_offset: f32, width_scale: f32) -> Self {
        self.radius_offset = radius_offset;
        self.width_scale = width_scale;
        self
    }
}

pub const NORMAL_ARC_POSITION: fn(f32, f64) -> f32 = |position, _plain| position;
pub const FRACTIONAL_ARC_POSITION: fn(f32, f64) -> f32 =
    |_position, plain| ((plain + 0.5).rem_euclid(1.0) - 0.5 + 0.5) as f32;

/// Radius before scaling and stroke widths in egui points.
#[derive(Clone, Copy)]
pub struct KnobGeometry {
    pub radius: f32,
    pub arc_width: f32,
    pub needle_width: f32,
}

impl Default for KnobGeometry {
    fn default() -> Self {
        Self {
            radius: 14.0,
            arc_width: 2.0,
            needle_width: 3.0,
        }
    }
}

/// `step_scale` defines the snap grid for user edits; host automation may
/// remain off-grid.
pub fn knob<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
) -> egui::Response {
    knob_scaled(ui, state, id, step_scale, arcs, style, 1.0)
}

/// Same as [`knob`], drawn at `scale` times the default size.
pub fn knob_scaled<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
    scale: f32,
) -> egui::Response {
    knob_with_geometry(
        ui,
        state,
        id,
        step_scale,
        arcs,
        style,
        scale,
        KnobGeometry::default(),
    )
}

/// Draw the same knob with adjustable geometry.
pub fn knob_with_geometry<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    step_scale: &StepScale,
    arcs: &[KnobArc],
    style: &KnobStyle,
    scale: f32,
    geometry: KnobGeometry,
) -> egui::Response {
    let id: u32 = id.into();
    assert!(
        scale.is_finite()
            && scale > 0.0
            && geometry.radius.is_finite()
            && geometry.radius > 0.0
            && geometry.arc_width.is_finite()
            && geometry.arc_width > 0.0
            && geometry.needle_width.is_finite()
            && geometry.needle_width > 0.0,
        "knob scale and geometry must be finite and positive"
    );
    assert!(!arcs.is_empty(), "knob needs at least one display arc");
    for arc in arcs {
        assert!(
            arc.angle_min.is_finite()
                && arc.angle_max.is_finite()
                && (arc.angle_max - arc.angle_min).is_finite()
                && arc.angle_max > arc.angle_min
                && arc.origin.is_finite()
                && (0.0..=1.0).contains(&arc.origin)
                && arc.radius_offset.is_finite()
                && arc.width_scale.is_finite()
                && arc.width_scale > 0.0,
            "knob arc angles, origin, and geometry must be valid"
        );
    }
    let outer_padding = arcs
        .iter()
        .map(|arc| arc.radius_offset + geometry.arc_width * arc.width_scale)
        .fold(0.0_f32, f32::max);
    let padding = geometry.arc_width.max(3.0).max(outer_padding);
    let size = KNOB_SIZE
        + egui::vec2(
            2.0 * (geometry.radius - 14.0) + 2.0 * (padding - 3.0),
            2.0 * (geometry.radius - 14.0) + 2.0 * (padding - 3.0),
        );
    let (rect, response) = ui.allocate_exact_size(size * scale, egui::Sense::click_and_drag());
    let param_info = || {
        cached_param_info(ui.ctx(), state.params().as_ref(), id).expect("knob parameter must exist")
    };
    assert!(
        style
            .secondary_position
            .is_none_or(|position| position.is_finite()),
        "secondary knob position must be finite"
    );
    let range = param_info().range;
    // The editor bridge uses normalized values; Truce maps signed plain ranges.
    let mut normalized = state.bridge().get_param(id);
    let acc_id = response.id.with("knob:drag");

    if !response.has_focus()
        && (response.clicked()
            || (response.is_pointer_button_down_on()
                && ui.input(|input| input.pointer.button_down(egui::PointerButton::Primary))))
    {
        response.request_focus();
    }
    if response.has_focus() {
        let arrow_pressed = ui.input(|input| {
            !input.key_pressed(egui::Key::Tab)
                && [
                    egui::Key::ArrowUp,
                    egui::Key::ArrowDown,
                    egui::Key::ArrowLeft,
                    egui::Key::ArrowRight,
                ]
                .into_iter()
                .any(|key| input.key_pressed(key))
        });
        ui.memory_mut(|memory| {
            // egui can queue navigation before a newly focused widget installs its filter.
            if arrow_pressed {
                memory.move_focus(egui::FocusDirection::None);
            }
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
    }
    if response.drag_started() {
        state.begin_edit(id);
        ui.memory_mut(|memory| {
            memory
                .data
                .insert_temp(acc_id, step_scale.position_of_normalized(normalized))
        });
    }
    if response.dragged() {
        let previous: f64 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or_else(|| step_scale.position_of_normalized(normalized));
        let sensitivity: f64 = if ui.input(|input| input.modifiers.shift) {
            0.1
        } else {
            1.0
        };
        let position =
            (previous - f64::from(response.drag_delta().y) * sensitivity / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, position));
        let next = step_scale.snap_to_normalized(position);
        if next != normalized {
            normalized = next;
            state.set_param(id, next);
        }
    }

    if response.drag_stopped() {
        state.end_edit(id);
        ui.memory_mut(|memory| memory.data.remove_temp::<f64>(acc_id));
    }

    if response.double_clicked() {
        let info = param_info();
        normalized = info.range.normalize(info.default_plain);
        state.automate(id, normalized);
    } else if response.has_focus() && !response.dragged() {
        let (up, down) = ui.input_mut(|input| {
            let modifiers = input.modifiers;
            (
                input.count_and_consume_key(modifiers, egui::Key::ArrowUp),
                input.count_and_consume_key(modifiers, egui::Key::ArrowDown),
            )
        });
        if (up > 0) != (down > 0) {
            let next = step_scale.step_normalized(normalized, up, down);
            if next != normalized {
                normalized = next;
                state.automate(id, next);
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let center = egui::pos2(
            rect.center().x,
            rect.top() + (geometry.radius + padding) * scale,
        );
        let radius = geometry.radius * scale;
        let normal_position = step_scale.position_of_normalized(normalized);
        let plain = range.denormalize(normalized);
        let mut primary_angle = 0.0;
        for (index, arc) in arcs.iter().enumerate() {
            let arc_radius = radius + arc.radius_offset * scale;
            assert!(
                arc_radius > geometry.arc_width * scale,
                "too many knob arcs for the configured radius"
            );
            let min_angle = angle_from_top(arc.angle_min);
            let max_angle = angle_from_top(arc.angle_max);
            let mapped = (arc.map_position)(normal_position as f32, plain);
            assert!(mapped.is_finite(), "knob arc mapping must be finite");
            let mapped = mapped.clamp(0.0, 1.0);
            let angle = min_angle + (max_angle - min_angle) * mapped;
            let center_angle = min_angle + (max_angle - min_angle) * arc.origin;
            paint_arc(
                &painter,
                center,
                arc_radius,
                min_angle,
                max_angle,
                style.track_color,
                geometry.arc_width * arc.width_scale,
            );
            paint_arc(
                &painter,
                center,
                arc_radius,
                center_angle,
                angle,
                style.active_arc_color,
                geometry.arc_width * 2.0 * arc.width_scale,
            );
            if index == 0 {
                primary_angle = angle;
            }
        }
        let angle = primary_angle;
        let pointer = center + egui::vec2(angle.cos(), angle.sin()) * radius * 0.7;
        painter.line_segment(
            [center, pointer],
            egui::Stroke::new(geometry.needle_width, style.active_arc_color),
        );
        if let Some(position) = style.secondary_position {
            let primary_arc = arcs[0];
            let min_angle = angle_from_top(primary_arc.angle_min);
            let max_angle = angle_from_top(primary_arc.angle_max);
            let secondary_angle = min_angle
                + (max_angle - min_angle)
                    * step_scale.position_of_normalized(f64::from(position)) as f32;
            paint_arc(
                &painter,
                center,
                radius,
                angle,
                secondary_angle,
                style.secondary_arc_color,
                geometry.arc_width * 0.5,
            );
            let secondary_pointer =
                center + egui::vec2(secondary_angle.cos(), secondary_angle.sin()) * radius * 0.62;
            painter.line_segment(
                [center, secondary_pointer],
                egui::Stroke::new(geometry.needle_width / 3.0, style.secondary_needle_color),
            );
        }
        let text = style.text_decimals.map_or_else(
            || state.format_param(id),
            |decimals| {
                let info = param_info();
                let unit = info.unit.as_str();
                let separator = if unit.is_empty() { "" } else { " " };
                format!(
                    "{:.*}{}{}",
                    decimals,
                    state.bridge().get_param_plain(id),
                    separator,
                    unit
                )
            },
        );
        let display_radius = arcs
            .iter()
            .map(|arc| radius + arc.radius_offset * scale)
            .fold(radius, f32::max);
        painter.text(
            egui::pos2(rect.center().x, center.y + display_radius + scale),
            egui::Align2::CENTER_TOP,
            text,
            egui::FontId::proportional(9.0 * scale),
            style.text_color,
        );
    }

    response
}

fn angle_from_top(degrees: f32) -> f32 {
    degrees.to_radians() - std::f32::consts::FRAC_PI_2
}

fn paint_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    start: f32,
    end: f32,
    color: egui::Color32,
    width: f32,
) {
    let sweep = end - start;
    if sweep.abs() < f32::EPSILON {
        return;
    }
    // Overlapping turns cannot add visible coverage beyond one complete circle.
    let sweep = sweep.clamp(-std::f32::consts::TAU, std::f32::consts::TAU);
    let segments = ((sweep.abs() / std::f32::consts::TAU * 64.0).ceil() as usize).max(2);
    let points = (0..=segments)
        .map(|index| {
            let angle = start + sweep * index as f32 / segments as f32;
            center + egui::vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(egui::Shape::line(points, egui::Stroke::new(width, color)));
}

#[cfg(test)]
mod tests {
    use super::{FRACTIONAL_ARC_POSITION, NORMAL_ARC_POSITION};

    #[test]
    fn arc_position_mappers_support_normal_and_fractional_turns() {
        assert_eq!(NORMAL_ARC_POSITION(0.25, -63.75), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.25), 0.75);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, -0.25), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.0), 0.5);
    }
}
