use std::sync::Arc;

use truce::core::editor::PluginContextReadF32;
use truce::params::{ParamRange, Params};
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

struct CachedValues {
    plain: Vec<f64>,
    range: ParamRange,
    normalized: Vec<f32>,
}

impl CachedValues {
    fn new(values: &[f64], range: ParamRange) -> Self {
        assert!(values.len() >= 2, "knob needs at least two discrete values");
        assert!(
            values.iter().all(|value| value.is_finite())
                && values.windows(2).all(|pair| pair[0] < pair[1]),
            "knob values must be finite and strictly increasing"
        );
        let normalized: Vec<f32> = values
            .iter()
            .map(|&value| range.normalize(value) as f32)
            .collect();
        assert!(
            normalized[0] == 0.0
                && normalized[normalized.len() - 1] == 1.0
                && values[0] == range.denormalize(0.0)
                && values[values.len() - 1] == range.denormalize(1.0)
                && values.iter().all(|&plain| {
                    (range.denormalize(range.normalize(plain)) - plain).abs()
                        <= 1e-9 * plain.abs().max(1.0)
                })
                && normalized.windows(2).all(|pair| pair[0] < pair[1]),
            "knob values must span the parameter range in normalized order"
        );
        Self {
            plain: values.to_vec(),
            range,
            normalized,
        }
    }

    fn matches(&self, values: &[f64], range: &ParamRange) -> bool {
        self.plain == values && same_range(&self.range, range)
    }
}

fn same_range(left: &ParamRange, right: &ParamRange) -> bool {
    match (left, right) {
        (
            ParamRange::Linear {
                min: left_min,
                max: left_max,
            },
            ParamRange::Linear {
                min: right_min,
                max: right_max,
            },
        )
        | (
            ParamRange::Logarithmic {
                min: left_min,
                max: left_max,
            },
            ParamRange::Logarithmic {
                min: right_min,
                max: right_max,
            },
        ) => left_min == right_min && left_max == right_max,
        (
            ParamRange::Skewed {
                min: left_min,
                max: left_max,
                factor: left_factor,
            },
            ParamRange::Skewed {
                min: right_min,
                max: right_max,
                factor: right_factor,
            },
        ) => left_min == right_min && left_max == right_max && left_factor == right_factor,
        (
            ParamRange::SymmetricalSkewed {
                min: left_min,
                max: left_max,
                factor: left_factor,
                center: left_center,
            },
            ParamRange::SymmetricalSkewed {
                min: right_min,
                max: right_max,
                factor: right_factor,
                center: right_center,
            },
        ) => {
            left_min == right_min
                && left_max == right_max
                && left_factor == right_factor
                && left_center == right_center
        }
        (
            ParamRange::Discrete {
                min: left_min,
                max: left_max,
            },
            ParamRange::Discrete {
                min: right_min,
                max: right_max,
            },
        ) => left_min == right_min && left_max == right_max,
        (ParamRange::Enum { count: left }, ParamRange::Enum { count: right }) => left == right,
        (ParamRange::Reversed(left), ParamRange::Reversed(right)) => same_range(left, right),
        _ => false,
    }
}

fn cached_values(
    context: &egui::Context,
    id: egui::Id,
    values: &[f64],
    range: ParamRange,
) -> Arc<CachedValues> {
    let cached = context.data(|data| data.get_temp::<Arc<CachedValues>>(id));
    match cached {
        Some(cached) if cached.matches(values, &range) => cached,
        _ => {
            let cached = Arc::new(CachedValues::new(values, range));
            context.data_mut(|data| data.insert_temp(id, Arc::clone(&cached)));
            cached
        }
    }
}

/// `values` contains strictly increasing plain parameter values spanning the
/// host range. User edits snap to them; host automation need not.
pub fn knob<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    values: &[f64],
    arcs: &[KnobArc],
    style: &KnobStyle,
) -> egui::Response {
    knob_scaled(ui, state, id, values, arcs, style, 1.0)
}

/// Same as [`knob`], drawn at `scale` times the default size.
pub fn knob_scaled<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    values: &[f64],
    arcs: &[KnobArc],
    style: &KnobStyle,
    scale: f32,
) -> egui::Response {
    knob_with_geometry(
        ui,
        state,
        id,
        values,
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
    values: &[f64],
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
        state
            .params()
            .param_infos()
            .into_iter()
            .find(|info| info.id == id)
            .expect("knob parameter must exist")
    };
    assert!(
        style
            .secondary_position
            .is_none_or(|position| position.is_finite()),
        "secondary knob position must be finite"
    );
    let cached = cached_values(
        ui.ctx(),
        response.id.with("knob:values"),
        values,
        param_info().range,
    );
    let steps = &cached.normalized;
    // The editor bridge uses normalized values; Truce maps signed plain ranges.
    let mut normalized = state.get_param(id);
    let acc_id = ui.make_persistent_id(("knob:acc", id));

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
                .insert_temp(acc_id, knob_position(normalized, steps))
        });
    }
    if response.dragged() {
        let previous: f32 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or_else(|| knob_position(normalized, steps));
        let sensitivity = if ui.input(|input| input.modifiers.shift) {
            0.1
        } else {
            1.0
        };
        let position = (previous - response.drag_delta().y * sensitivity / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, position));
        let next = knob_value(position, steps);
        if next != normalized {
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
                input.count_and_consume_key(modifiers, egui::Key::ArrowUp),
                input.count_and_consume_key(modifiers, egui::Key::ArrowDown),
            )
        });
        if (up > 0) != (down > 0) {
            let index = if up > 0 {
                steps
                    .partition_point(|&step| step <= normalized)
                    .saturating_add(up - 1)
                    .min(steps.len() - 1)
            } else {
                steps
                    .partition_point(|&step| step < normalized)
                    .saturating_sub(down)
            };
            let next = steps[index];
            if next != normalized {
                normalized = next;
                state.automate(id, f64::from(next));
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
        let normal_position = knob_position(normalized, steps);
        let plain = cached.range.denormalize(f64::from(normalized));
        let mut primary_angle = 0.0;
        for (index, arc) in arcs.iter().enumerate() {
            let arc_radius = radius + arc.radius_offset * scale;
            assert!(
                arc_radius > geometry.arc_width * scale,
                "too many knob arcs for the configured radius"
            );
            let min_angle = angle_from_top(arc.angle_min);
            let max_angle = angle_from_top(arc.angle_max);
            let mapped = (arc.map_position)(normal_position, plain);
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
            let secondary_angle =
                min_angle + (max_angle - min_angle) * knob_position(position, steps);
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
                    state.get_param_plain(id),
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

fn knob_position(value: f32, steps: &[f32]) -> f32 {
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

fn knob_value(position: f32, steps: &[f32]) -> f32 {
    steps[(position * (steps.len() - 1) as f32).round() as usize]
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
    use std::sync::Arc;

    use truce::params::ParamRange;

    use super::{
        FRACTIONAL_ARC_POSITION, NORMAL_ARC_POSITION, cached_values, knob_position, knob_value,
    };

    #[test]
    fn discrete_position_interpolates_off_grid_values_and_snaps_edits() {
        let steps = [0.0, 0.1, 0.5, 1.0];
        assert!((knob_position(0.3, &steps) - 0.5).abs() < 1e-6);
        assert_eq!(knob_value(0.36, &steps), 0.1);
    }

    #[test]
    fn arc_position_mappers_support_normal_and_fractional_turns() {
        assert_eq!(NORMAL_ARC_POSITION(0.25, -63.75), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.25), 0.75);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, -0.25), 0.25);
        assert_eq!(FRACTIONAL_ARC_POSITION(0.25, 0.0), 0.5);
    }

    #[test]
    fn mapping_cache_reuses_unchanged_values_and_refreshes_when_inputs_change() {
        let context = egui::Context::default();
        let id = egui::Id::new("knob mapping");
        let linear = ParamRange::Linear {
            min: -1.0,
            max: 1.0,
        };
        let first = cached_values(&context, id, &[-1.0, 0.0, 1.0], linear);
        let reused = cached_values(&context, id, &[-1.0, 0.0, 1.0], linear);
        assert!(Arc::ptr_eq(&first, &reused));
        let changed = cached_values(&context, id, &[-1.0, 0.5, 1.0], linear);
        assert!(!Arc::ptr_eq(&first, &changed));
        assert_eq!(changed.normalized, [0.0, 0.75, 1.0]);
        let skewed = cached_values(
            &context,
            id,
            &[-1.0, 0.5, 1.0],
            ParamRange::Skewed {
                min: -1.0,
                max: 1.0,
                factor: 2.0,
            },
        );
        assert!(!Arc::ptr_eq(&changed, &skewed));
        assert_eq!(skewed.normalized, [0.0, 0.5625, 1.0]);
    }
}
