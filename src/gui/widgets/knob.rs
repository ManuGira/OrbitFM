use truce::core::editor::PluginContextReadF32;
use truce::params::Params;
use truce::prelude::PluginContext;

const KNOB_SIZE: egui::Vec2 = egui::vec2(38.0, 56.0);

/// `values`, when supplied, contains strictly increasing plain parameter values
/// spanning the host range. User edits snap to them; host automation need not.
pub fn knob<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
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
    let acc_id = ui.make_persistent_id(("knob:acc", id));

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
mod tests {
    use super::{knob_position, knob_value};

    #[test]
    fn discrete_position_interpolates_off_grid_values_and_snaps_edits() {
        let steps = [0.0, 0.1, 0.5, 1.0];
        assert!((knob_position(0.3, Some(&steps)) - 0.5).abs() < 1e-6);
        assert_eq!(knob_value(0.36, Some(&steps)), 0.1);
    }
}
