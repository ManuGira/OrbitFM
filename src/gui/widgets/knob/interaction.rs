use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use truce::core::editor::EditorBridge;
use truce::params::Params;
use truce::prelude::PluginContext;

use super::StepScale;

const DRAG_PIXELS_PER_FULL_TURN: f64 = 100.0;
const FINE_DRAG_FACTOR: f64 = 0.1;

/// Input events relevant to one knob on one frame, in plain data so the
/// state machine can be tested without egui or a plugin bridge.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KnobInput {
    pub drag_started: bool,
    pub dragged: bool,
    pub drag_stopped: bool,
    pub drag_delta_y: f64,
    pub shift: bool,
    pub double_clicked: bool,
    pub focused: bool,
    pub up_presses: usize,
    pub down_presses: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobCommand {
    BeginEdit,
    SetNormalized(f64),
    Automate(f64),
    EndEdit,
}

#[derive(Debug, PartialEq)]
pub struct InteractionOutcome {
    pub normalized: f64,
    pub commands: Vec<KnobCommand>,
}

/// Tracks a knob's open drag gesture and its unsnapped position accumulator.
#[derive(Debug, Default, Clone, Copy)]
pub struct KnobInteraction {
    active_drag: Option<f64>,
}

impl KnobInteraction {
    pub fn active_drag_position(&self) -> Option<f64> {
        self.active_drag
    }

    /// Ends an open gesture immediately, for example when its widget unmounts.
    pub fn cancel(&mut self) -> Option<KnobCommand> {
        self.active_drag.take().map(|_| KnobCommand::EndEdit)
    }

    pub fn update(
        &mut self,
        input: KnobInput,
        step_scale: &StepScale,
        current_normalized: f64,
        default_normalized: f64,
    ) -> InteractionOutcome {
        let mut normalized = current_normalized;
        let mut commands = Vec::new();

        if input.drag_started && self.active_drag.is_none() {
            self.active_drag = Some(step_scale.position_of_normalized(normalized));
            commands.push(KnobCommand::BeginEdit);
        }

        if input.dragged {
            if self.active_drag.is_none() {
                self.active_drag = Some(step_scale.position_of_normalized(normalized));
                commands.push(KnobCommand::BeginEdit);
            }
            if let Some(previous) = self.active_drag {
                let sensitivity = if input.shift { FINE_DRAG_FACTOR } else { 1.0 };
                let position = (previous
                    - input.drag_delta_y * sensitivity / DRAG_PIXELS_PER_FULL_TURN)
                    .clamp(0.0, 1.0);
                self.active_drag = Some(position);
                let next = step_scale.snap_to_normalized(position);
                if next != normalized {
                    normalized = next;
                    commands.push(KnobCommand::SetNormalized(next));
                }
            }
        }

        // Close whenever egui reports drag_stopped or stops reporting an active
        // primary drag, so begin_edit/end_edit always pair up.
        if (input.drag_stopped || !input.dragged)
            && let Some(command) = self.cancel()
        {
            commands.push(command);
        }

        if input.double_clicked && self.active_drag.is_none() {
            normalized = default_normalized;
            commands.push(KnobCommand::Automate(normalized));
        } else if input.focused
            && self.active_drag.is_none()
            && !input.dragged
            && ((input.up_presses > 0) != (input.down_presses > 0))
        {
            let next = step_scale.step_normalized(normalized, input.up_presses, input.down_presses);
            if next != normalized {
                normalized = next;
                commands.push(KnobCommand::Automate(next));
            }
        }

        InteractionOutcome {
            normalized,
            commands,
        }
    }
}

struct TrackedGesture {
    bridge: Arc<dyn EditorBridge>,
    param_id: u32,
    position: f64,
    last_pass: u64,
}

type GestureMap = Arc<Mutex<HashMap<egui::Id, TrackedGesture>>>;

/// Returns the context's open-gesture registry, installing one end-of-pass
/// sweeper that closes gestures whose widgets stopped being drawn.
fn gesture_tracker(context: &egui::Context) -> GestureMap {
    const KEY: &str = "orbit-fm:knob-open-gestures";
    let registry_key = egui::Id::new(KEY);
    if let Some(tracker) = context.data(|data| data.get_temp::<GestureMap>(registry_key)) {
        return tracker;
    }

    let tracker: GestureMap = Arc::new(Mutex::new(HashMap::new()));
    context.data_mut(|data| data.insert_temp(registry_key, Arc::clone(&tracker)));

    let installed_key = egui::Id::new((KEY, "sweeper-installed"));
    let already_installed = context
        .data(|data| data.get_temp::<bool>(installed_key))
        .unwrap_or(false);
    if !already_installed {
        context.data_mut(|data| data.insert_temp(installed_key, true));
        let sweeper_map = Arc::clone(&tracker);
        context.on_end_pass(
            "orbit-fm knob gesture cleanup",
            Arc::new(move |ui: &mut egui::Ui| {
                let pass = ui.ctx().cumulative_pass_nr();
                let expired = {
                    let mut map = sweeper_map.lock().unwrap();
                    let stale_ids: Vec<egui::Id> = map
                        .iter()
                        .filter(|(_, entry)| entry.last_pass != pass)
                        .map(|(id, _)| *id)
                        .collect();
                    stale_ids
                        .into_iter()
                        .filter_map(|id| map.remove(&id))
                        .collect::<Vec<_>>()
                };
                for entry in expired {
                    entry.bridge.end_edit(entry.param_id);
                }
            }),
        );
    }

    tracker
}

fn take_plain_key(input: &mut egui::InputState, key: egui::Key) -> usize {
    let mut count = 0;
    input.events.retain(|event| {
        let matches = matches!(
            event,
            egui::Event::Key {
                key: event_key,
                pressed: true,
                modifiers,
                ..
            } if *event_key == key && modifiers.is_none()
        );
        count += usize::from(matches);
        !matches
    });
    count
}

fn apply_focus(ui: &mut egui::Ui, response: &egui::Response) {
    if !response.has_focus()
        && (response.clicked_by(egui::PointerButton::Primary)
            || (response.is_pointer_button_down_on()
                && ui.input(|input| input.pointer.button_down(egui::PointerButton::Primary))))
    {
        response.request_focus();
    }
    if response.has_focus() {
        let plain_vertical_arrow = ui.input(|input| {
            !input.modifiers.any()
                && (input.key_pressed(egui::Key::ArrowUp)
                    || input.key_pressed(egui::Key::ArrowDown))
        });
        ui.memory_mut(|memory| {
            // egui can queue vertical focus navigation before a newly focused widget
            // installs its filter. Horizontal arrows are left alone so egui moves
            // focus to neighboring controls.
            if plain_vertical_arrow {
                memory.move_focus(egui::FocusDirection::None);
            }
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
    }
}

fn sample_input(ui: &mut egui::Ui, response: &egui::Response) -> KnobInput {
    let dragged = response.dragged_by(egui::PointerButton::Primary);
    let focused = response.has_focus();
    let (up_presses, down_presses) = if focused && !dragged {
        ui.input_mut(|input| {
            (
                take_plain_key(input, egui::Key::ArrowUp),
                take_plain_key(input, egui::Key::ArrowDown),
            )
        })
    } else {
        (0, 0)
    };
    let drag_delta_y = if dragged {
        f64::from(response.drag_delta().y)
    } else {
        0.0
    };

    KnobInput {
        drag_started: response.drag_started_by(egui::PointerButton::Primary),
        dragged,
        drag_stopped: response.drag_stopped(),
        drag_delta_y,
        shift: ui.input(|input| input.modifiers.shift),
        double_clicked: response.double_clicked_by(egui::PointerButton::Primary),
        focused,
        up_presses,
        down_presses,
    }
}

fn apply_commands<P: Params + ?Sized>(state: &PluginContext<P>, id: u32, commands: &[KnobCommand]) {
    for command in commands {
        match command {
            KnobCommand::BeginEdit => state.begin_edit(id),
            KnobCommand::SetNormalized(value) => state.set_param(id, *value),
            KnobCommand::Automate(value) => state.automate(id, *value),
            KnobCommand::EndEdit => state.end_edit(id),
        }
    }
}

/// Runs focus handling and one frame of knob interaction, returning the
/// normalized value to display after applying host edits.
pub fn handle_interaction<P: Params + ?Sized>(
    ui: &mut egui::Ui,
    state: &PluginContext<P>,
    id: u32,
    response: &egui::Response,
    step_scale: &StepScale,
    default_normalized: f64,
) -> f64 {
    apply_focus(ui, response);
    let input = sample_input(ui, response);
    let current_normalized = state.bridge().get_param(id);

    let tracker = gesture_tracker(ui.ctx());
    let pass = ui.ctx().cumulative_pass_nr();
    let previous_drag = {
        let map = tracker.lock().unwrap();
        map.get(&response.id).map(|entry| entry.position)
    };
    let mut interaction = KnobInteraction {
        active_drag: previous_drag,
    };
    let outcome = interaction.update(input, step_scale, current_normalized, default_normalized);
    {
        let mut map = tracker.lock().unwrap();
        if let Some(position) = interaction.active_drag_position() {
            map.insert(
                response.id,
                TrackedGesture {
                    bridge: state.bridge().clone(),
                    param_id: id,
                    position,
                    last_pass: pass,
                },
            );
        } else {
            map.remove(&response.id);
        }
    }

    apply_commands(state, id, &outcome.commands);
    outcome.normalized
}

#[cfg(test)]
mod tests {
    use super::*;
    use truce::params::ParamRange;

    fn unit_scale() -> StepScale {
        let values: Vec<f64> = (0..=100).map(|i| f64::from(i) / 100.0).collect();
        StepScale::new(&values, ParamRange::Linear { min: 0.0, max: 1.0 }).unwrap()
    }

    #[test]
    fn drag_accumulates_subpixel_motion_and_pairs_begin_set_end_once() {
        let scale = unit_scale();
        let mut interaction = KnobInteraction::default();

        let start = interaction.update(
            KnobInput {
                drag_started: true,
                dragged: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        assert_eq!(start.commands, vec![KnobCommand::BeginEdit]);
        assert_eq!(start.normalized, 0.5);

        // A single -0.3 px move (-0.003 position) rounds back to 0.5 on its own,
        // but two moves in a row cross into the next 0.01 step.
        let first = interaction.update(
            KnobInput {
                dragged: true,
                drag_delta_y: -0.3,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        assert!(first.commands.is_empty());

        let second = interaction.update(
            KnobInput {
                dragged: true,
                drag_delta_y: -0.3,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        assert_eq!(second.commands.len(), 1);
        assert!((second.normalized - 0.51).abs() < 1e-12);

        let stop = interaction.update(
            KnobInput {
                drag_stopped: true,
                ..Default::default()
            },
            &scale,
            second.normalized,
            0.5,
        );
        assert_eq!(stop.commands, vec![KnobCommand::EndEdit]);
        assert_eq!(interaction.active_drag_position(), None);

        let after = interaction.update(
            KnobInput {
                drag_stopped: true,
                ..Default::default()
            },
            &scale,
            second.normalized,
            0.5,
        );
        assert!(after.commands.is_empty());
    }

    #[test]
    fn shift_drag_is_ten_times_finer() {
        let scale = unit_scale();
        let mut normal = KnobInteraction::default();
        normal.update(
            KnobInput {
                drag_started: true,
                dragged: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        let normal_out = normal.update(
            KnobInput {
                dragged: true,
                drag_delta_y: -10.0,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );

        let mut fine = KnobInteraction::default();
        fine.update(
            KnobInput {
                drag_started: true,
                dragged: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        let fine_out = fine.update(
            KnobInput {
                dragged: true,
                drag_delta_y: -10.0,
                shift: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        assert!((normal_out.normalized - 0.6).abs() < 1e-12);
        assert!((fine_out.normalized - 0.51).abs() < 1e-12);
    }

    #[test]
    fn gesture_closes_when_dragging_stops_or_is_cancelled() {
        let scale = unit_scale();
        let mut interaction = KnobInteraction::default();
        interaction.update(
            KnobInput {
                drag_started: true,
                dragged: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        let lost_drag = interaction.update(KnobInput::default(), &scale, 0.5, 0.5);
        assert_eq!(lost_drag.commands, vec![KnobCommand::EndEdit]);

        interaction.update(
            KnobInput {
                drag_started: true,
                dragged: true,
                ..Default::default()
            },
            &scale,
            0.5,
            0.5,
        );
        assert_eq!(interaction.cancel(), Some(KnobCommand::EndEdit));
        assert_eq!(interaction.cancel(), None);
    }

    #[test]
    fn keyboard_and_double_click_rules_are_pure_and_focus_gated() {
        let scale = unit_scale();
        let mut interaction = KnobInteraction::default();

        let unfocused = interaction.update(
            KnobInput {
                up_presses: 1,
                ..Default::default()
            },
            &scale,
            0.5,
            0.2,
        );
        assert_eq!(unfocused.normalized, 0.5);
        assert!(unfocused.commands.is_empty());

        let mixed = interaction.update(
            KnobInput {
                focused: true,
                up_presses: 2,
                down_presses: 1,
                ..Default::default()
            },
            &scale,
            0.5,
            0.2,
        );
        assert!(mixed.commands.is_empty());

        let plain = interaction.update(
            KnobInput {
                focused: true,
                up_presses: 1,
                ..Default::default()
            },
            &scale,
            0.5,
            0.2,
        );
        assert_eq!(plain.commands, vec![KnobCommand::Automate(0.51)]);

        let reset = interaction.update(
            KnobInput {
                focused: true,
                double_clicked: true,
                up_presses: 1,
                ..Default::default()
            },
            &scale,
            0.5,
            0.2,
        );
        assert_eq!(reset.normalized, 0.2);
        assert_eq!(reset.commands, vec![KnobCommand::Automate(0.2)]);
    }

    #[test]
    fn passive_host_changes_are_never_overwritten() {
        let scale = unit_scale();
        let mut interaction = KnobInteraction::default();
        let outcome = interaction.update(KnobInput::default(), &scale, 0.4321, 0.5);
        assert_eq!(outcome.normalized, 0.4321);
        assert!(outcome.commands.is_empty());
    }
}
