use truce::core::editor::PluginContextReadF32;
use truce::params::Params;
use truce::prelude::PluginContext;

const KNOB_SIZE: egui::Vec2 = egui::vec2(38.0, 56.0);

/// Colors and clockwise angles in degrees, with zero degrees pointing right.
/// `center_index` selects the value where the active arc begins.
pub struct KnobStyle {
    pub active_arc_color: egui::Color32,
    pub needle_color: egui::Color32,
    pub background_color: egui::Color32,
    pub track_color: egui::Color32,
    pub text_color: egui::Color32,
    pub angle_min: f32,
    pub angle_max: f32,
    pub center_index: usize,
}

/// `values` contains strictly increasing plain parameter values spanning the
/// host range. User edits snap to them; host automation need not.
pub fn knob<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    values: &[f64],
    style: &KnobStyle,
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
    let steps = {
        let info = param_info();
        assert!(values.len() >= 2, "knob needs at least two discrete values");
        assert!(
            style.center_index < values.len(),
            "knob center index is out of range"
        );
        assert!(
            style.angle_min.is_finite()
                && style.angle_max.is_finite()
                && (style.angle_max - style.angle_min).is_finite()
                && style.angle_max > style.angle_min,
            "knob angles must be finite and increasing"
        );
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
    };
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
                .insert_temp(acc_id, knob_position(normalized, &steps))
        });
    }
    if response.dragged() {
        let previous: f32 = ui
            .memory(|memory| memory.data.get_temp(acc_id))
            .unwrap_or_else(|| knob_position(normalized, &steps));
        let sensitivity = if ui.input(|input| input.modifiers.shift) {
            0.1
        } else {
            1.0
        };
        let position = (previous - response.drag_delta().y * sensitivity / 100.0).clamp(0.0, 1.0);
        ui.memory_mut(|memory| memory.data.insert_temp(acc_id, position));
        let next = knob_value(position, &steps);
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
        let center = egui::pos2(rect.center().x, rect.top() + 17.0);
        let radius = 14.0;
        painter.circle(
            center,
            radius,
            style.background_color,
            if response.has_focus() {
                ui.visuals().widgets.active.fg_stroke
            } else {
                ui.visuals().widgets.inactive.fg_stroke
            },
        );
        let min_angle = style.angle_min.to_radians();
        let max_angle = style.angle_max.to_radians();
        let angle = min_angle + (max_angle - min_angle) * knob_position(normalized, &steps);
        let center_angle = min_angle
            + (max_angle - min_angle) * (style.center_index as f32 / (steps.len() - 1) as f32);
        paint_arc(
            &painter,
            center,
            radius,
            min_angle,
            max_angle,
            style.track_color,
        );
        paint_arc(
            &painter,
            center,
            radius,
            center_angle,
            angle,
            style.active_arc_color,
        );
        let pointer = center + egui::vec2(angle.cos(), angle.sin()) * radius * 0.7;
        painter.line_segment(
            [center, pointer],
            egui::Stroke::new(1.5_f32, style.needle_color),
        );
        painter.text(
            egui::pos2(rect.center().x, center.y + radius + 1.0),
            egui::Align2::CENTER_TOP,
            state.format_param(id),
            egui::FontId::proportional(9.0),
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

fn paint_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    start: f32,
    end: f32,
    color: egui::Color32,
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
    painter.add(egui::Shape::line(points, egui::Stroke::new(2.0_f32, color)));
}

#[cfg(test)]
mod tests {
    use super::{knob_position, knob_value};

    #[test]
    fn discrete_position_interpolates_off_grid_values_and_snaps_edits() {
        let steps = [0.0, 0.1, 0.5, 1.0];
        assert!((knob_position(0.3, &steps) - 0.5).abs() < 1e-6);
        assert_eq!(knob_value(0.36, &steps), 0.1);
    }
}
