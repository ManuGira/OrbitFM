use truce::prelude::{AudioConfig, EventBody};

use crate::dsp::{
    crossfade::{XY_BLEND_XF_THRESHOLD, crossfade_length_samples, hann_weight},
    destination::DestinationId,
    envelope::{EnvParamError, EnvelopeState},
    envelope_config::{ENVELOPE_COUNT, EnvelopeConfig},
    generator::{Generator, OperatorGenerator, PitchedOperatorGenerator},
    operator_pitch::{
        OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchState, PitchConfigError, PitchReference,
    },
    operator_routing::{
        MAX_MODULATOR_AMPLITUDE, MIN_MODULATOR_AMPLITUDE, OperatorRoutingError,
        OperatorRoutingMatrix, modulator_signal,
    },
    operator_signal::{carrier_signal, sum_carriers},
    pitch::pitch_to_frequency,
};
use crate::operator_coordinates::CoordinateMode;
use crate::visualization::{PitchSnapshot, PitchSnapshotFrame};

#[cfg(debug_assertions)]
mod debug_sequencer;

const NOTE_FADE_SECONDS: f32 = 0.005;
const VOICE_CAPACITY: usize = 16;
const DEFAULT_OCTAVE_UPS: [f32; OPERATOR_COUNT] = [0.0; OPERATOR_COUNT];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Note {
    group: u8,
    channel: u8,
    pitch: u8,
}

const PITCH_MODULATED_FLAG: u8 = 1 << 0;
#[cfg(debug_assertions)]
const SEQUENCER_VOICE_FLAG: u8 = 1 << 1;

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    generators: [Generator; OPERATOR_COUNT],
    operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
    base_operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
    effective_octave_ups: [f32; OPERATOR_COUNT],
    coordinate_modulations: [(f32, f32); OPERATOR_COUNT],
    modulator_modulations: [f32; OPERATOR_COUNT],
    // Bit flags for pitch_modulated and the debug-only sequencer voice marker.
    pitch_flags: u8,
    // Previous sounding sample rendered operator i in X/Y mode.
    xy_sounding_mask: u8,
    // X/Y operators whose block-boundary pitch config still needs resolving.
    xy_pitch_pending_mask: u8,
    xf_remaining: [u8; OPERATOR_COUNT],
    xf_outgoing: [Generator; OPERATOR_COUNT],
    xf_old_b: [f32; OPERATOR_COUNT],
    previous_modulator_signals: [f32; OPERATOR_COUNT],
    raw_signals: [f32; OPERATOR_COUNT],
    note: Option<Note>,
    held: bool,
    velocity_gain: f32,
    // Fade-in applied only when a sounding voice is stolen.
    fade_gain: f32,
    envelopes: [EnvelopeState; ENVELOPE_COUNT],
}

struct VoiceSettings<'a> {
    fade_step: f32,
    sample_rate_hz: f32,
    modulator_amplitudes: [f32; OPERATOR_COUNT],
    octave_ups: [f32; OPERATOR_COUNT],
    routing_matrix: &'a OperatorRoutingMatrix,
    envelope_config: &'a EnvelopeConfig,
    used_envelopes: [bool; ENVELOPE_COUNT],
    pitch_config: &'a OperatorPitchConfig,
    reference_order: &'a [usize; OPERATOR_COUNT],
    has_tune_assignments: bool,
    xf_total: u32,
}

impl Voice {
    #[cfg(test)]
    fn phase(&self, operator: usize) -> f32 {
        assert!(operator < OPERATOR_COUNT, "operator index out of range");
        self.generators[operator].phase()
    }

    fn start(
        &mut self,
        note: Note,
        velocity: u8,
        sample_rate_hz: f32,
        operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
        octave_ups: [f32; OPERATOR_COUNT],
    ) {
        for generator in &mut self.generators {
            generator.reset(sample_rate_hz);
        }
        self.previous_modulator_signals = [0.0; OPERATOR_COUNT];
        self.set_operator_pitches(operator_pitches);
        self.effective_octave_ups = octave_ups;
        self.coordinate_modulations = [(0.0, 0.0); OPERATOR_COUNT];
        self.modulator_modulations = [0.0; OPERATOR_COUNT];
        self.pitch_flags = 0;
        self.xy_sounding_mask = 0;
        self.xy_pitch_pending_mask = 0;
        self.xf_remaining = [0; OPERATOR_COUNT];
        self.fade_gain = if self.note.is_some() { 0.0 } else { 1.0 };
        self.note = Some(note);
        self.held = true;
        self.velocity_gain = f32::from(velocity) / 127.0;
        for envelope in &mut self.envelopes {
            envelope.note_on();
        }
    }

    fn set_operator_pitches(&mut self, mut operator_pitches: [OperatorPitchState; OPERATOR_COUNT]) {
        for (generator, pitch) in self.generators.iter_mut().zip(operator_pitches.iter_mut()) {
            let frequency_hz = pitch.frequency_hz;
            set_generator_frequency(generator, pitch, frequency_hz);
        }
        self.operator_pitches = operator_pitches;
        self.base_operator_pitches = operator_pitches;
    }

    /// Applies a block-boundary pitch configuration. Tune/Octave operators take
    /// the new resolved state immediately; X/Y operators defer overwriting
    /// their last sounding state until the next sample so the seam handoff can
    /// compare consecutive sounding pitches and octave blends.
    fn set_block_config_pitches(
        &mut self,
        mut operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
        xy_changed_mask: u8,
        modes: &[CoordinateMode; OPERATOR_COUNT],
    ) {
        for (index, mode) in modes.iter().copied().enumerate() {
            if mode == CoordinateMode::Xy {
                let bit = 1u8 << index;
                let resolved = operator_pitches[index];
                let previous_base = self.base_operator_pitches[index];
                let resolved_changed = resolved.base_pitch.to_bits()
                    != previous_base.base_pitch.to_bits()
                    || resolved.octave_up.to_bits() != previous_base.octave_up.to_bits();
                if (xy_changed_mask & bit) != 0 || resolved_changed {
                    self.xy_pitch_pending_mask |= bit;
                }
            }
        }
        self.base_operator_pitches = operator_pitches;
        for (index, mode) in modes.iter().copied().enumerate() {
            let bit = 1u8 << index;
            if mode == CoordinateMode::Xy {
                continue;
            }
            self.xy_pitch_pending_mask &= !bit;
            let frequency_hz = operator_pitches[index].frequency_hz;
            set_generator_frequency(
                &mut self.generators[index],
                &mut operator_pitches[index],
                frequency_hz,
            );
            self.operator_pitches[index] = operator_pitches[index];
        }
    }

    fn release(&mut self, used_envelopes: &[bool; ENVELOPE_COUNT]) {
        self.held = false;
        for envelope in &mut self.envelopes {
            envelope.note_off();
        }
        self.retire_if_finished(used_envelopes);
    }

    // A released voice ends once every envelope an operator currently uses has finished.
    fn retire_if_finished(&mut self, used_envelopes: &[bool; ENVELOPE_COUNT]) {
        if self.held {
            return;
        }
        let finished = (0..ENVELOPE_COUNT)
            .all(|index| !used_envelopes[index] || self.envelopes[index].is_released());
        if finished {
            self.note = None;
            self.previous_modulator_signals = [0.0; OPERATOR_COUNT];
            self.xy_sounding_mask = 0;
            self.xy_pitch_pending_mask = 0;
            self.xf_remaining = [0; OPERATOR_COUNT];
        }
    }

    fn next_sample(&mut self, settings: &VoiceSettings<'_>) -> f32 {
        let Some(note) = self.note else { return 0.0 };
        self.fade_gain = (self.fade_gain + settings.fade_step).min(1.0);

        // Each envelope advances once per sample however many operators use it.
        let mut envelope_outputs = [0.0; ENVELOPE_COUNT];
        for ((envelope, param), output) in self
            .envelopes
            .iter_mut()
            .zip(&settings.envelope_config.params)
            .zip(&mut envelope_outputs)
        {
            envelope.advance(param, settings.sample_rate_hz);
            *output = envelope.output();
        }
        let previous_modulator_signals = self.previous_modulator_signals;
        let pitch_dests: [Option<[DestinationId; 2]>; OPERATOR_COUNT] =
            std::array::from_fn(|index| {
                let mode = settings.pitch_config.operators[index].coordinate_mode;
                self.generators[index].kind().pitch_destinations(mode)
            });
        let modulations: [(f32, f32); OPERATOR_COUNT] =
            std::array::from_fn(|index| match pitch_dests[index] {
                Some([first, second]) => (
                    source_modulation_sum(
                        settings.routing_matrix,
                        settings.envelope_config,
                        &previous_modulator_signals,
                        &envelope_outputs,
                        index,
                        first,
                    ),
                    source_modulation_sum(
                        settings.routing_matrix,
                        settings.envelope_config,
                        &previous_modulator_signals,
                        &envelope_outputs,
                        index,
                        second,
                    ),
                ),
                None => (0.0, 0.0),
            });
        let prev_result_pitches = self.operator_pitches.map(|pitch| pitch.result_pitch);
        let prev_octave_ups = self.operator_pitches.map(|pitch| pitch.octave_up);
        let prev_xy_mask = self.xy_sounding_mask;
        // Recompute once after removing the last coordinate assignment, then reuse static pitches.
        if settings.has_tune_assignments
            || (self.pitch_flags & PITCH_MODULATED_FLAG) != 0
            || self.xy_pitch_pending_mask != 0
        {
            let first_modulation = modulations.map(|(first, _)| first);
            let second_modulation = modulations.map(|(_, second)| second);
            // The host pitch_config graph is shared by pitched operators, keeping Operator
            // references dependency-ordered. Unpitched membership rules belong to that kind's
            // ROADMAP §12 contract; only pitched kinds receive graph states.
            if let Ok(pitches) = settings.pitch_config.resolve_modulated_with_order(
                f32::from(note.pitch),
                first_modulation,
                second_modulation,
                &self.base_operator_pitches,
                settings.reference_order,
            ) {
                let mut pitch_slots = [false; OPERATOR_COUNT];
                for (index, slot) in pitch_slots.iter_mut().enumerate() {
                    *slot = pitch_dests[index].is_some();
                }
                if pitch_slots == [true; OPERATOR_COUNT] {
                    self.operator_pitches = pitches;
                } else {
                    apply_pitched_graph_states(&mut self.operator_pitches, pitches, &pitch_slots);
                }
                self.xy_pitch_pending_mask = 0;
            }
            if settings.has_tune_assignments {
                self.pitch_flags |= PITCH_MODULATED_FLAG;
            } else {
                self.pitch_flags &= !PITCH_MODULATED_FLAG;
            }
        }
        let current_xy_mask = (0..OPERATOR_COUNT).fold(0u8, |mask, index| {
            let mode = settings.pitch_config.operators[index].coordinate_mode;
            if mode == CoordinateMode::Xy && pitch_dests[index].is_some() {
                mask | (1u8 << index)
            } else {
                mask
            }
        });
        let mut carrier_signals = [0.0; OPERATOR_COUNT];
        let mut current_modulator_signals = [0.0; OPERATOR_COUNT];
        for index in 0..OPERATOR_COUNT {
            let mode = settings.pitch_config.operators[index].coordinate_mode;
            // This whole-generator snapshot is the old waveform at the exact
            // pre-sample phase/frequency; it must precede drive and seam remap.
            let pre_drive_generator = self.generators[index];
            let raw_signal = match self.generators[index] {
                Generator::Sine(_) => {
                    let result_pitch = self.operator_pitches[index].result_pitch;
                    self.coordinate_modulations[index] = modulations[index];
                    match &mut self.generators[index] {
                        Generator::Sine(sine) => {
                            drive_pitched(sine, &mut self.operator_pitches[index], result_pitch)
                        }
                        #[cfg(test)]
                        Generator::Pulse(_) => unreachable!(),
                    }
                    let octave_up = match mode {
                        CoordinateMode::TuneOctave => DestinationId::Octave
                            .metadata()
                            .processing
                            .apply_scalar(Some(settings.octave_ups[index]), modulations[index].1),
                        CoordinateMode::Xy => self.operator_pitches[index].octave_up,
                    };
                    self.effective_octave_ups[index] = octave_up;
                    let was_xy = (prev_xy_mask & (1u8 << index)) != 0;
                    let is_xy = mode == CoordinateMode::Xy;
                    if is_xy && was_xy {
                        let delta_pitch = result_pitch - prev_result_pitches[index];
                        let delta_blend = octave_up - prev_octave_ups[index];
                        if delta_pitch.abs() > 6.0 && delta_pitch * delta_blend < 0.0 {
                            let turn_delta = (delta_pitch / 12.0).round() as i32;
                            if turn_delta != 0 {
                                self.generators[index].remap_phase_for_turns(turn_delta);
                            }
                        }
                    }
                    let y_new = self.generators[index].next_blended_sample(octave_up);
                    let was_xy = (prev_xy_mask & (1u8 << index)) != 0;
                    if mode != CoordinateMode::Xy || !was_xy {
                        self.xf_remaining[index] = 0;
                        y_new
                    } else {
                        let delta_blend = octave_up - prev_octave_ups[index];
                        if self.xf_remaining[index] == 0
                            && delta_blend.abs() > XY_BLEND_XF_THRESHOLD
                        {
                            self.xf_outgoing[index] = pre_drive_generator;
                            self.xf_old_b[index] = prev_octave_ups[index];
                            self.xf_remaining[index] = settings.xf_total as u8;
                        }
                        if self.xf_remaining[index] > 0 {
                            let step = settings.xf_total - u32::from(self.xf_remaining[index]) + 1;
                            let weight = hann_weight(step, settings.xf_total);
                            // The outgoing copy advances from the old state and
                            // old blend; the main oscillator always advances at
                            // the immediate target pitch/blend. Later jumps do
                            // not restart or replace an active outgoing fade.
                            let y_old =
                                self.xf_outgoing[index].next_blended_sample(self.xf_old_b[index]);
                            let mixed = (1.0 - weight) * y_old + weight * y_new;
                            self.xf_remaining[index] -= 1;
                            mixed
                        } else {
                            y_new
                        }
                    }
                }
                #[cfg(test)]
                Generator::Pulse(_) => {
                    let result_pitch = self.operator_pitches[index].result_pitch;
                    self.coordinate_modulations[index] = modulations[index];
                    if let Generator::Pulse(pulse) = &mut self.generators[index] {
                        drive_pitched(pulse, &mut self.operator_pitches[index], result_pitch);
                    }
                    self.effective_octave_ups[index] = 0.0;
                    self.xf_remaining[index] = 0;
                    let pulse_width_sum = source_modulation_sum(
                        settings.routing_matrix,
                        settings.envelope_config,
                        &previous_modulator_signals,
                        &envelope_outputs,
                        index,
                        DestinationId::PulseWidth,
                    );
                    let duty = DestinationId::PulseWidth
                        .metadata()
                        .processing
                        .apply_scalar(None, pulse_width_sum);
                    match &mut self.generators[index] {
                        Generator::Pulse(pulse) => pulse.set_duty(duty),
                        Generator::Sine(_) => unreachable!(),
                    }
                    self.generators[index].next_sample()
                }
            };
            self.raw_signals[index] = raw_signal;
            let carrier_sum = settings.envelope_config.envelope_sum(
                &envelope_outputs,
                index,
                DestinationId::Carrier,
            );
            let modulator_sum = settings.envelope_config.envelope_sum(
                &envelope_outputs,
                index,
                DestinationId::Modulator,
            );
            let carrier_level = DestinationId::Carrier
                .metadata()
                .processing
                .apply_scalar(None, carrier_sum);
            let modulator_level = DestinationId::Modulator
                .metadata()
                .processing
                .apply_scalar(Some(settings.modulator_amplitudes[index]), modulator_sum);
            carrier_signals[index] = carrier_signal(raw_signal, carrier_level);
            current_modulator_signals[index] = modulator_signal(raw_signal, modulator_level);
            self.modulator_modulations[index] =
                modulator_level - settings.modulator_amplitudes[index];
        }
        self.previous_modulator_signals = current_modulator_signals;
        self.xy_sounding_mask = current_xy_mask;
        let sample = sum_carriers(&carrier_signals) * self.velocity_gain * self.fade_gain;
        self.retire_if_finished(&settings.used_envelopes);
        sample
    }
}

fn envelope_usage_mask(config: &EnvelopeConfig) -> [bool; ENVELOPE_COUNT] {
    std::array::from_fn(|envelope| config.uses_envelope(envelope))
}

#[inline]
fn apply_pitched_graph_states(
    target: &mut [OperatorPitchState; OPERATOR_COUNT],
    resolved: [OperatorPitchState; OPERATOR_COUNT],
    pitch_slots: &[bool; OPERATOR_COUNT],
) {
    for (index, pitch) in resolved.into_iter().enumerate() {
        if pitch_slots[index] {
            target[index] = pitch;
        }
    }
}

#[inline(always)]
fn source_modulation_sum(
    routing: &OperatorRoutingMatrix,
    envelopes: &EnvelopeConfig,
    previous: &[f32; OPERATOR_COUNT],
    envelope_outputs: &[f32; ENVELOPE_COUNT],
    operator: usize,
    destination: DestinationId,
) -> f32 {
    routing.route_sum(previous, operator, destination)
        + envelopes.envelope_sum(envelope_outputs, operator, destination)
}

#[inline]
fn drive_pitched<G: PitchedOperatorGenerator>(
    generator: &mut G,
    pitch: &mut OperatorPitchState,
    result_pitch: f32,
) {
    generator.set_frequency(pitch_to_frequency(result_pitch));
    pitch.frequency_hz = generator.frequency_hz();
}

fn set_generator_frequency(
    generator: &mut Generator,
    pitch: &mut OperatorPitchState,
    frequency_hz: f32,
) {
    match generator {
        Generator::Sine(sine) => {
            sine.set_frequency(frequency_hz);
            pitch.frequency_hz = sine.frequency_hz();
        }
        #[cfg(test)]
        Generator::Pulse(pulse) => {
            pulse.set_frequency(frequency_hz);
            pitch.frequency_hz = pulse.frequency_hz();
        }
    }
}

#[derive(Debug)]
pub struct SynthEngine {
    voices: [Voice; VOICE_CAPACITY],
    pitch_config: OperatorPitchConfig,
    pitch_controls: OperatorPitchConfig,
    settings_generation: u64,
    reference_order: [usize; OPERATOR_COUNT],
    has_tune_assignments: bool,
    has_tune_routes: bool,
    envelope_config: EnvelopeConfig,
    modulator_amplitudes: [f32; OPERATOR_COUNT],
    octave_ups: [f32; OPERATOR_COUNT],
    routing_matrix: OperatorRoutingMatrix,
    used_envelopes: [bool; ENVELOPE_COUNT],
    // Voice indices in allocation order, oldest first.
    order: [usize; VOICE_CAPACITY],
    last_started_voice: Option<usize>,
    note_generation: u64,
    sample_rate_hz: f32,
    fade_step: f32,
    xf_total: u32,
    #[cfg(debug_assertions)]
    debug_sequencer: debug_sequencer::DebugSequencer,
}

impl Default for SynthEngine {
    fn default() -> Self {
        let envelope_config = EnvelopeConfig::default();
        let used_envelopes = envelope_usage_mask(&envelope_config);
        Self {
            voices: [Voice::default(); VOICE_CAPACITY],
            pitch_config: OperatorPitchConfig::default(),
            pitch_controls: OperatorPitchConfig::default(),
            settings_generation: 0,
            reference_order: std::array::from_fn(|index| index),
            has_tune_assignments: false,
            has_tune_routes: false,
            envelope_config,
            used_envelopes,
            modulator_amplitudes: [0.0; OPERATOR_COUNT],
            octave_ups: DEFAULT_OCTAVE_UPS,
            routing_matrix: OperatorRoutingMatrix::default(),
            order: std::array::from_fn(|index| index),
            last_started_voice: None,
            note_generation: 0,
            sample_rate_hz: 44_100.0,
            fade_step: 1.0 / (44_100.0 * NOTE_FADE_SECONDS),
            xf_total: crossfade_length_samples(44_100.0),
            #[cfg(debug_assertions)]
            debug_sequencer: debug_sequencer::DebugSequencer::default(),
        }
    }
}

impl SynthEngine {
    /// Raw oscillator outputs of the most recently started voice from the last
    /// sample, or silence when that voice has ended.
    pub(crate) fn scope_raw_signals(&self) -> [f32; OPERATOR_COUNT] {
        self.last_started_voice
            .map(|index| &self.voices[index])
            .filter(|voice| voice.note.is_some())
            .map_or([0.0; OPERATOR_COUNT], |voice| voice.raw_signals)
    }
    pub(crate) fn publish_pitch_snapshot(&self, snapshot: &PitchSnapshot) {
        let mut frame = PitchSnapshotFrame {
            displayed_voice: self.last_started_voice,
            note_generation: self.note_generation,
            effective_references: std::array::from_fn(|operator| {
                match self.pitch_config.operators[operator].reference {
                    PitchReference::MidiNote => 0,
                    PitchReference::Constant60 => 1,
                    PitchReference::Operator(source) => 2 + source as u32,
                    PitchReference::Center => 6,
                }
            }),
            control_references: std::array::from_fn(|operator| {
                match self.pitch_controls.operators[operator].reference {
                    PitchReference::MidiNote => 0,
                    PitchReference::Constant60 => 1,
                    PitchReference::Operator(source) => 2 + source as u32,
                    PitchReference::Center => 6,
                }
            }),
            coordinate_modes: std::array::from_fn(|operator| {
                match self.pitch_controls.operators[operator].coordinate_mode {
                    crate::operator_coordinates::CoordinateMode::TuneOctave => 0,
                    crate::operator_coordinates::CoordinateMode::Xy => 1,
                }
            }),
            settings_generation: self.settings_generation,
            ..PitchSnapshotFrame::default()
        };
        for (index, voice) in self.voices.iter().enumerate() {
            if voice.note.is_some() {
                frame.active_voices[index] = true;
                for (operator, pitch) in voice.operator_pitches.iter().enumerate() {
                    frame.result_pitches[index][operator] = pitch.result_pitch;
                }
            }
        }
        if let Some(index) = self.last_started_voice {
            frame.octave_ups = self.voices[index].effective_octave_ups;
            frame.base_pitches = self.voices[index]
                .base_operator_pitches
                .map(|pitch| pitch.base_pitch);
            frame.base_octave_ups = std::array::from_fn(|operator| {
                match self.pitch_config.operators[operator].coordinate_mode {
                    crate::operator_coordinates::CoordinateMode::TuneOctave => {
                        self.octave_ups[operator]
                    }
                    crate::operator_coordinates::CoordinateMode::Xy => {
                        self.voices[index].base_operator_pitches[operator].octave_up
                    }
                }
            });
            frame.first_coordinate_modulations = self.voices[index]
                .coordinate_modulations
                .map(|(first, _)| first);
            frame.second_coordinate_modulations = self.voices[index]
                .coordinate_modulations
                .map(|(_, second)| second);
            frame.modulator_modulations = self.voices[index].modulator_modulations;
            for (operator, pitch) in self.voices[index].operator_pitches.iter().enumerate() {
                frame.result_pitches[index][operator] = pitch.result_pitch;
            }
        }
        snapshot.publish(&frame);
    }

    /// Selects one generator kind for this operator across the preallocated voice pool.
    #[cfg(test)]
    pub(crate) fn set_generator(&mut self, operator: usize, generator: Generator) {
        assert!(operator < OPERATOR_COUNT, "operator index out of range");
        for voice in &mut self.voices {
            voice.generators[operator] = generator;
        }
    }

    pub fn reset(&mut self, config: &AudioConfig) {
        self.sample_rate_hz = (config.sample_rate as f32).max(1.0);
        self.xf_total = crossfade_length_samples(self.sample_rate_hz);
        self.voices = [Voice::default(); VOICE_CAPACITY];
        self.pitch_config = OperatorPitchConfig::default();
        self.pitch_controls = OperatorPitchConfig::default();
        self.settings_generation = 0;
        self.reference_order = std::array::from_fn(|index| index);
        self.has_tune_assignments = false;
        self.has_tune_routes = false;
        self.envelope_config = EnvelopeConfig::default();
        self.used_envelopes = envelope_usage_mask(&self.envelope_config);
        self.modulator_amplitudes = [0.0; OPERATOR_COUNT];
        self.octave_ups = DEFAULT_OCTAVE_UPS;
        self.routing_matrix = OperatorRoutingMatrix::default();
        self.order = std::array::from_fn(|index| index);
        self.last_started_voice = None;
        self.note_generation = 0;
        self.fade_step = 1.0 / (self.sample_rate_hz * NOTE_FADE_SECONDS);
        #[cfg(debug_assertions)]
        {
            self.debug_sequencer = debug_sequencer::DebugSequencer::default();
        }
    }

    pub fn handle_event(&mut self, event: &EventBody) {
        self.handle_event_from(event, false);
    }

    #[cfg(debug_assertions)]
    pub(crate) fn advance_debug_sequencer(&mut self, enabled: bool) {
        for event in self
            .debug_sequencer
            .next(enabled, self.sample_rate_hz)
            .into_iter()
            .flatten()
        {
            self.handle_event_from(&event, true);
        }
    }

    fn handle_event_from(&mut self, event: &EventBody, sequencer: bool) {
        #[cfg(not(debug_assertions))]
        let _ = sequencer;
        match *event {
            EventBody::NoteOn {
                group,
                channel,
                note,
                velocity,
            } if velocity > 0 => {
                self.note_generation = self.note_generation.wrapping_add(1);
                let index = self
                    .voices
                    .iter()
                    .position(|voice| voice.note.is_none())
                    .unwrap_or_else(|| {
                        self.order
                            .iter()
                            .copied()
                            .find(|&index| !self.voices[index].held)
                            .unwrap_or(self.order[0])
                    });
                let position = self.order.iter().position(|&i| i == index).unwrap();
                self.order[position..].rotate_left(1);
                let note = Note {
                    group,
                    channel,
                    pitch: note,
                };
                if let Ok(operator_pitches) = self.pitch_config.resolve(f32::from(note.pitch)) {
                    self.voices[index].start(
                        note,
                        velocity,
                        self.sample_rate_hz,
                        operator_pitches,
                        self.octave_ups,
                    );
                    #[cfg(debug_assertions)]
                    {
                        if sequencer {
                            self.voices[index].pitch_flags |= SEQUENCER_VOICE_FLAG;
                        } else {
                            self.voices[index].pitch_flags &= !SEQUENCER_VOICE_FLAG;
                        }
                    }
                    self.last_started_voice = Some(index);
                }
            }
            EventBody::NoteOn {
                group,
                channel,
                note,
                velocity: 0,
            }
            | EventBody::NoteOff {
                group,
                channel,
                note,
                ..
            } => {
                let note = Note {
                    group,
                    channel,
                    pitch: note,
                };
                if let Some(index) = self.order.iter().copied().find(|&index| {
                    self.voices[index].held && self.voices[index].note == Some(note) && {
                        #[cfg(debug_assertions)]
                        {
                            (self.voices[index].pitch_flags & SEQUENCER_VOICE_FLAG != 0)
                                == sequencer
                        }
                        #[cfg(not(debug_assertions))]
                        {
                            true
                        }
                    }
                }) {
                    self.voices[index].release(&self.used_envelopes);
                }
            }
            _ => {}
        }
    }

    pub fn next_sample(&mut self) -> f32 {
        let settings = VoiceSettings {
            fade_step: self.fade_step,
            sample_rate_hz: self.sample_rate_hz,
            modulator_amplitudes: self.modulator_amplitudes,
            octave_ups: self.octave_ups,
            routing_matrix: &self.routing_matrix,
            envelope_config: &self.envelope_config,
            used_envelopes: self.used_envelopes,
            pitch_config: &self.pitch_config,
            reference_order: &self.reference_order,
            has_tune_assignments: self.has_tune_assignments || self.has_tune_routes,
            xf_total: self.xf_total,
        };
        self.voices
            .iter_mut()
            .map(|voice| voice.next_sample(&settings))
            .sum()
    }

    /// Replaces envelope settings and assignments. Callers apply this at a
    /// block boundary; running envelopes continue without retriggering.
    pub fn set_envelope_config(&mut self, config: EnvelopeConfig) -> Result<(), EnvParamError> {
        config.validate()?;
        let used_envelopes = envelope_usage_mask(&config);
        let has_pitch = config.has_pitch_modulation();
        self.used_envelopes = used_envelopes;
        self.has_tune_assignments = has_pitch;
        self.envelope_config = config;
        Ok(())
    }

    pub fn set_modulator_amplitudes(
        &mut self,
        modulator_amplitudes: [f32; OPERATOR_COUNT],
    ) -> Result<(), ModulatorAmplitudeError> {
        for (operator, amplitude) in modulator_amplitudes.iter().copied().enumerate() {
            if !amplitude.is_finite() {
                return Err(ModulatorAmplitudeError::NonFinite { operator });
            }
            if !(MIN_MODULATOR_AMPLITUDE..=MAX_MODULATOR_AMPLITUDE).contains(&amplitude) {
                return Err(ModulatorAmplitudeError::OutOfRange { operator });
            }
        }

        self.modulator_amplitudes = modulator_amplitudes;
        Ok(())
    }

    /// Replaces the per-operator double-oscillator blend at a block boundary.
    pub fn set_octave_ups(
        &mut self,
        octave_ups: [f32; OPERATOR_COUNT],
    ) -> Result<(), OctaveUpError> {
        for (operator, octave_up) in octave_ups.iter().copied().enumerate() {
            if !octave_up.is_finite() {
                return Err(OctaveUpError::NonFinite { operator });
            }
            if !(0.0..=1.0).contains(&octave_up) {
                return Err(OctaveUpError::OutOfRange { operator });
            }
        }

        self.octave_ups = octave_ups;
        Ok(())
    }

    pub fn set_routing_matrix(
        &mut self,
        routing_matrix: OperatorRoutingMatrix,
    ) -> Result<(), OperatorRoutingError> {
        routing_matrix.validate()?;
        self.has_tune_routes = routing_matrix.has_pitch_modulation();
        self.routing_matrix = routing_matrix;
        Ok(())
    }

    pub fn set_pitch_config(
        &mut self,
        pitch_config: OperatorPitchConfig,
    ) -> Result<(), PitchConfigError> {
        if pitch_config == self.pitch_controls {
            return Ok(());
        }

        pitch_config.validate()?;
        let mut effective_config = pitch_config;
        for (index, setting) in effective_config.operators.iter_mut().enumerate() {
            let previous_control = self.pitch_controls.operators[index];
            let previous_reference = self.pitch_config.operators[index].reference;
            let mode_changed = setting.coordinate_mode != previous_control.coordinate_mode;
            setting.reference = if setting.coordinate_mode
                == crate::operator_coordinates::CoordinateMode::Xy
                && setting.reference == PitchReference::Constant60
            {
                PitchReference::Center
            } else if setting.reference != previous_control.reference {
                setting.reference
            } else if mode_changed {
                match (setting.coordinate_mode, previous_reference) {
                    (
                        crate::operator_coordinates::CoordinateMode::Xy,
                        PitchReference::Constant60,
                    ) => PitchReference::Center,
                    (
                        crate::operator_coordinates::CoordinateMode::TuneOctave,
                        PitchReference::Center,
                    ) => PitchReference::Constant60,
                    (_, reference) => reference,
                }
            } else {
                previous_reference
            };
        }

        let reference_order = effective_config.reference_order()?;
        for midi_pitch in u8::MIN..=u8::MAX {
            effective_config.resolve(f32::from(midi_pitch))?;
        }

        let mut resolved_pitches = [None; VOICE_CAPACITY];
        for (index, voice) in self.voices.iter().enumerate() {
            if let Some(note) = voice.note {
                resolved_pitches[index] = Some(effective_config.resolve(f32::from(note.pitch))?);
            }
        }
        let modes: [CoordinateMode; OPERATOR_COUNT] =
            std::array::from_fn(|index| effective_config.operators[index].coordinate_mode);
        let xy_changed_mask = (0..OPERATOR_COUNT).fold(0u8, |mask, index| {
            let old = self.pitch_config.operators[index];
            let new = effective_config.operators[index];
            let touches_xy = old.coordinate_mode == CoordinateMode::Xy
                || new.coordinate_mode == CoordinateMode::Xy;
            if touches_xy && old != new {
                mask | (1u8 << index)
            } else {
                mask
            }
        });

        self.pitch_config = effective_config;
        self.pitch_controls = pitch_config;
        self.settings_generation = self.settings_generation.wrapping_add(1);
        self.reference_order = reference_order;
        for (voice, operator_pitches) in self.voices.iter_mut().zip(resolved_pitches) {
            if let Some(operator_pitches) = operator_pitches {
                voice.set_block_config_pitches(operator_pitches, xy_changed_mask, &modes);
            }
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModulatorAmplitudeError {
    NonFinite { operator: usize },
    OutOfRange { operator: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OctaveUpError {
    NonFinite { operator: usize },
    OutOfRange { operator: usize },
}

#[cfg(test)]
mod tests {
    use super::{
        AudioConfig, ENVELOPE_COUNT, EnvelopeConfig, EventBody, ModulatorAmplitudeError, Note,
        OPERATOR_COUNT, OctaveUpError, OperatorPitchConfig, OperatorPitchState,
        OperatorRoutingError, OperatorRoutingMatrix, PitchConfigError, SynthEngine, VOICE_CAPACITY,
        Voice, VoiceSettings, apply_pitched_graph_states,
    };
    use crate::dsp::crossfade::XY_BLEND_XF_THRESHOLD;
    use crate::dsp::crossfade::{crossfade_length_samples, hann_weight};
    use crate::dsp::destination::DestinationId;
    use crate::dsp::envelope::EnvParam;
    use crate::dsp::generator::{Generator, PitchedOperatorGenerator, PulseGenerator};
    use crate::dsp::operator_kind::OperatorKind;
    use crate::dsp::operator_pitch::PitchReference;
    use crate::dsp::oscillator::SineOscillator;
    use crate::dsp::pitch::pitch_to_frequency;
    use crate::operator_coordinates::CoordinateMode;
    use crate::visualization::{PitchSnapshot, PitchSnapshotFrame};

    fn set_generator_pitch(generator: &mut Generator, frequency_hz: f32) {
        match generator {
            Generator::Sine(sine) => sine.set_frequency(frequency_hz),
            #[cfg(test)]
            Generator::Pulse(pulse) => pulse.set_frequency(frequency_hz),
        }
    }

    #[test]
    fn non_pitch_kinds_do_not_receive_graph_pitch_states() {
        let sentinel: [OperatorPitchState; OPERATOR_COUNT] =
            std::array::from_fn(|index| OperatorPitchState {
                base_pitch: index as f32 + 10.0,
                result_pitch: index as f32 + 20.0,
                frequency_hz: index as f32 + 30.0,
                octave_up: index as f32 / 10.0,
            });
        let resolved: [OperatorPitchState; OPERATOR_COUNT] =
            std::array::from_fn(|index| OperatorPitchState {
                base_pitch: index as f32 + 100.0,
                result_pitch: index as f32 + 200.0,
                frequency_hz: index as f32 + 300.0,
                octave_up: index as f32 / 5.0,
            });
        let mut target = sentinel;
        let pitch_slots = [true, true, false, true];
        apply_pitched_graph_states(&mut target, resolved, &pitch_slots);

        assert_eq!(target[0], resolved[0]);
        assert_eq!(target[1], resolved[1]);
        assert_eq!(target[2], sentinel[2]);
        assert_eq!(target[3], resolved[3]);
        assert_eq!(
            OperatorKind::Sine.pitch_destinations(CoordinateMode::TuneOctave),
            Some([DestinationId::Tune, DestinationId::Octave])
        );
        assert_eq!(
            OperatorKind::Sine.pitch_destinations(CoordinateMode::Xy),
            Some([DestinationId::X, DestinationId::Y])
        );
    }

    fn note_on(group: u8, channel: u8, note: u8, velocity: u8) -> EventBody {
        EventBody::NoteOn {
            group,
            channel,
            note,
            velocity,
        }
    }

    fn note_off(group: u8, channel: u8, note: u8) -> EventBody {
        EventBody::NoteOff {
            group,
            channel,
            note,
            velocity: 0,
        }
    }

    fn constant_envelope_config(release_s: f32) -> EnvelopeConfig {
        let param = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s,
        };
        let mut config = EnvelopeConfig::default();
        config.params = [param; ENVELOPE_COUNT];
        config
    }

    fn audible_engine(release_s: f32) -> SynthEngine {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(constant_envelope_config(release_s))
            .unwrap();
        engine
    }

    #[test]
    fn pulse_generator_receives_pitch_and_pulse_width_destinations_through_the_voice() {
        fn render_pulse(pulse_width_amount: f32) -> (f32, bool) {
            let mut engine = audible_engine(0.005);
            engine.set_generator(2, Generator::Pulse(PulseGenerator::default()));
            let mut envelopes = constant_envelope_config(0.005);
            envelopes.set_amount(0, 2, DestinationId::Carrier, 1.0);
            envelopes.set_amount(0, 2, DestinationId::PulseWidth, pulse_width_amount);
            engine.set_envelope_config(envelopes).unwrap();
            engine
                .set_modulator_amplitudes([1.0, 0.0, 0.0, 0.0])
                .unwrap();
            let mut routing = OperatorRoutingMatrix::default();
            routing.set_amount(0, 2, DestinationId::PulseWidth, 0.25);
            routing.set_amount(0, 2, DestinationId::Tune, 12.0);
            engine.set_routing_matrix(routing).unwrap();
            engine.handle_event(&note_on(0, 0, 69, 127));

            let mut high_samples = 0;
            let mut pitch_was_modulated = false;
            for _ in 0..4_096 {
                engine.next_sample();
                let raw = engine.scope_raw_signals()[2];
                assert!(raw == -1.0 || raw == 1.0, "pulse raw sample {raw}");
                high_samples += usize::from(raw == 1.0);
                pitch_was_modulated |= engine.voices[0].operator_pitches[2].result_pitch != 69.0;
            }
            (high_samples as f32 / 4_096.0, pitch_was_modulated)
        }

        let (low_duty_fraction, pitch_was_modulated) = render_pulse(0.25);
        let (high_duty_fraction, _) = render_pulse(0.75);
        assert!(
            pitch_was_modulated,
            "Tune route must change Pulse frequency"
        );
        assert!(
            high_duty_fraction > low_duty_fraction + 0.3,
            "duty fractions {low_duty_fraction} and {high_duty_fraction}"
        );

        let mut with_pulse_width_route = audible_engine(0.005);
        let mut without_pulse_width_route = audible_engine(0.005);
        let mut route = OperatorRoutingMatrix::default();
        route.set_amount(0, 0, DestinationId::PulseWidth, 1.0);
        with_pulse_width_route.set_routing_matrix(route).unwrap();
        for engine in [&mut with_pulse_width_route, &mut without_pulse_width_route] {
            engine.handle_event(&note_on(0, 0, 69, 127));
        }
        for _ in 0..512 {
            assert_eq!(
                with_pulse_width_route.next_sample(),
                without_pulse_width_route.next_sample()
            );
        }
    }

    #[test]
    fn pulse_width_amounts_clamp_duty_to_zero_and_one() {
        for (amount, expected) in [(-1.0, -1.0), (1.0, 1.0)] {
            let mut engine = audible_engine(0.005);
            engine.set_generator(2, Generator::Pulse(PulseGenerator::default()));
            let mut envelopes = constant_envelope_config(0.005);
            envelopes.set_amount(0, 2, DestinationId::Carrier, 1.0);
            envelopes.set_amount(0, 2, DestinationId::PulseWidth, amount);
            envelopes.set_amount(1, 2, DestinationId::PulseWidth, amount);
            engine.set_envelope_config(envelopes).unwrap();
            engine.handle_event(&note_on(0, 0, 69, 127));
            for _ in 0..256 {
                engine.next_sample();
                assert_eq!(engine.scope_raw_signals()[2], expected);
            }
        }
    }

    #[test]
    fn generator_lifecycle_and_one_sample_feedback_hold_for_pulse() {
        let mut feedback = audible_engine(0.005);
        feedback.set_generator(2, Generator::Pulse(PulseGenerator::default()));
        let mut envelopes = constant_envelope_config(0.005);
        envelopes.set_amount(0, 2, DestinationId::Carrier, 1.0);
        envelopes.set_amount(0, 2, DestinationId::PulseWidth, 0.5);
        feedback.set_envelope_config(envelopes).unwrap();
        feedback
            .set_modulator_amplitudes([0.0, 0.0, 1.0, 0.0])
            .unwrap();
        let mut self_route = OperatorRoutingMatrix::default();
        self_route.set_amount(2, 2, DestinationId::Tune, 12.0);
        feedback.set_routing_matrix(self_route).unwrap();
        feedback.handle_event(&note_on(0, 0, 69, 127));
        feedback.next_sample();
        assert_eq!(feedback.scope_raw_signals()[2], 1.0);
        assert_eq!(feedback.voices[0].operator_pitches[2].result_pitch, 69.0);
        let phase_before_config = feedback.voices[0].phase(2);
        assert_ne!(phase_before_config, 0.0);

        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[2].tune_pitch = 1.0;
        feedback.set_pitch_config(pitch).unwrap();
        assert_eq!(feedback.voices[0].phase(2), phase_before_config);
        feedback.next_sample();
        assert_eq!(feedback.voices[0].operator_pitches[2].result_pitch, 82.0);

        let mut stealing = audible_engine(0.005);
        stealing.set_generator(2, Generator::Pulse(PulseGenerator::default()));
        let mut steal_envelopes = constant_envelope_config(0.005);
        steal_envelopes.set_amount(0, 2, DestinationId::Carrier, 1.0);
        steal_envelopes.set_amount(0, 2, DestinationId::PulseWidth, 0.5);
        stealing.set_envelope_config(steal_envelopes).unwrap();
        for note in 0..VOICE_CAPACITY as u8 {
            stealing.handle_event(&note_on(0, 0, note + 40, 127));
        }
        for _ in 0..32 {
            stealing.next_sample();
        }
        let victim = stealing.order[0];
        assert_ne!(stealing.voices[victim].phase(2), 0.0);
        stealing.handle_event(&note_on(0, 0, 100, 127));
        assert_eq!(stealing.voices[victim].phase(2), 0.0);

        stealing.reset(&AudioConfig::new(48_000.0, 64));
        assert!(
            stealing
                .voices
                .iter()
                .all(|voice| matches!(voice.generators[2], Generator::Sine(_)))
        );
        assert_eq!(stealing.pitch_config, OperatorPitchConfig::default());
        assert_eq!(stealing.envelope_config, EnvelopeConfig::default());
        assert_eq!(stealing.routing_matrix, OperatorRoutingMatrix::default());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn sequencer_and_host_note_offs_release_only_their_own_voices() {
        let mut engine = audible_engine(0.1);
        engine.advance_debug_sequencer(true);
        engine.handle_event(&note_on(0, 0, 60, 127));
        for _ in 0..10 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 60));
        assert!(engine.voices[0].held);
        assert!(!engine.voices[1].held);

        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.advance_debug_sequencer(false);
        assert!(!engine.voices[0].held);
        assert!(engine.voices[2].held);
        engine.advance_debug_sequencer(true);
        assert_eq!(engine.voices[3].note.unwrap().pitch, 60);
        engine.reset(&AudioConfig::new(8_000.0, 64));
        engine.advance_debug_sequencer(true);
        assert_eq!(engine.voices[0].note.unwrap().pitch, 60);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn sequencer_renders_without_realtime_allocations() {
        let mut engine = audible_engine(0.1);
        truce_test::assert_realtime_clean(|| {
            let _guard = truce::core::rt::RtSection::enter();
            for _ in 0..22_051 {
                engine.advance_debug_sequencer(true);
                engine.next_sample();
            }
            engine.advance_debug_sequencer(false);
            engine.next_sample();
        });
    }

    #[test]
    fn midi_notes_set_the_oscillator_frequency() {
        for (note, frequency_hz) in [(57, 220.0), (69, 440.0), (81, 880.0)] {
            let mut engine = audible_engine(0.005);
            engine.handle_event(&note_on(0, 0, note, 127));

            assert_eq!(engine.next_sample(), 0.0);
            let expected = (std::f32::consts::TAU * frequency_hz / engine.sample_rate_hz).sin();
            assert!((engine.next_sample() - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn overlapping_notes_sum_and_release_independently() {
        let mut both = audible_engine(0.005);
        let mut first = audible_engine(0.005);
        let mut second = audible_engine(0.005);
        for engine in [&mut both, &mut first] {
            engine.handle_event(&note_on(0, 0, 60, 127));
        }
        for engine in [&mut both, &mut second] {
            engine.handle_event(&note_on(0, 0, 67, 80));
        }
        for _ in 0..500 {
            assert!((both.next_sample() - first.next_sample() - second.next_sample()).abs() < 1e-6);
        }
        both.handle_event(&note_off(0, 0, 60));
        first.handle_event(&note_off(0, 0, 60));
        for _ in 0..500 {
            assert!((both.next_sample() - first.next_sample() - second.next_sample()).abs() < 1e-6);
        }
        assert!(both.voices[0].note.is_none());
        assert!(both.voices[1].held);
    }

    #[test]
    fn repeated_notes_release_oldest_matching_group_and_channel() {
        let mut engine = audible_engine(0.005);
        for (group, channel) in [(0, 0), (1, 0), (0, 1), (0, 0)] {
            engine.handle_event(&note_on(group, channel, 60, 127));
        }
        engine.next_sample();
        engine.handle_event(&note_off(2, 0, 60));
        assert!(engine.voices.iter().take(4).all(|voice| voice.held));
        engine.handle_event(&note_on(0, 0, 60, 0));
        assert!(!engine.voices[0].held);
        assert!(engine.voices[1..4].iter().all(|voice| voice.held));
        engine.handle_event(&note_off(0, 0, 60));
        assert!(!engine.voices[3].held);
        engine.handle_event(&note_off(1, 0, 60));
        assert!(!engine.voices[1].held);
        assert!(engine.voices[2].held);
    }

    #[test]
    fn steals_oldest_release_tail_before_oldest_held_voice() {
        let mut engine = audible_engine(0.005);
        for note in 0..VOICE_CAPACITY as u8 {
            engine.handle_event(&note_on(0, 0, note, 127));
        }
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 5));
        engine.handle_event(&note_off(0, 0, 3));
        engine.voices[3].previous_modulator_signals = [1.0; 4];
        engine.handle_event(&note_on(0, 0, 100, 127));
        assert_eq!(
            engine.voices[3].note,
            Some(Note {
                group: 0,
                channel: 0,
                pitch: 100
            })
        );
        assert_eq!(engine.voices[3].fade_gain, 0.0);
        assert_eq!(engine.voices[3].phase(0), 0.0);
        assert_eq!(engine.voices[3].previous_modulator_signals, [0.0; 4]);
        engine.handle_event(&note_on(0, 0, 101, 127));
        assert_eq!(engine.voices[5].note.unwrap().pitch, 101);
        engine.handle_event(&note_on(0, 0, 102, 127));
        assert_eq!(engine.voices[0].note.unwrap().pitch, 102);
        engine.handle_event(&note_off(0, 0, 0));
        assert!(engine.voices[0].held);
    }

    #[test]
    fn idle_slots_are_reused_before_audible_release_tails() {
        let mut engine = audible_engine(0.005);
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 61, 127));
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 60));
        engine.handle_event(&note_on(0, 0, 62, 127));
        assert_eq!(engine.voices[0].note.unwrap().pitch, 60);
        assert!(!engine.voices[0].held);
        assert_eq!(engine.voices[2].note.unwrap().pitch, 62);
        for _ in 0..1000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
        engine.handle_event(&note_on(0, 0, 63, 127));
        assert_eq!(engine.voices[0].note.unwrap().pitch, 63);
    }

    #[test]
    fn reset_clears_all_voices_and_updates_sample_rate() {
        let mut engine = SynthEngine::default();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.voices[0].previous_modulator_signals = [1.0; 4];
        engine.set_octave_ups([1.0; 4]).unwrap();
        engine.reset(&AudioConfig::new(8_000.0, 64));
        assert_eq!(engine.next_sample(), 0.0);
        assert_eq!(engine.octave_ups, [0.0; 4]);
        assert!(engine.voices.iter().all(|voice| voice.note.is_none()));
        assert!(
            engine
                .voices
                .iter()
                .all(|voice| voice.previous_modulator_signals == [0.0; 4])
        );
        engine
            .set_envelope_config(constant_envelope_config(0.005))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 127, 127));
        for _ in 0..1_000 {
            assert!(engine.next_sample().is_finite());
        }
        engine.reset(&AudioConfig::new(48_000.0, 128));
        engine
            .set_envelope_config(constant_envelope_config(0.005))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        assert_eq!(engine.next_sample(), 0.0);
        let expected = (std::f32::consts::TAU * 440.0 / 48_000.0).sin();
        assert!((engine.next_sample() - expected).abs() < 1e-6);
    }

    #[test]
    fn overlapping_voices_keep_independent_operator_pitch_state() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = 2.5;
        config.operators[1].reference = PitchReference::Constant60;
        config.operators[1].tune_pitch = -1.25;
        config.operators[2].coordinate_mode = crate::operator_coordinates::CoordinateMode::Xy;
        config.operators[2].xy_positions = [(100.0 + 266.0) / 532.0, (266.0) / 532.0];
        let mut engine = audible_engine(0.005);
        engine.set_pitch_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 72, 127));

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 62.5);
        assert_eq!(engine.voices[1].operator_pitches[0].base_pitch, 74.5);
        assert_eq!(engine.voices[0].operator_pitches[1].base_pitch, 58.75);
        assert_eq!(engine.voices[1].operator_pitches[1].base_pitch, 58.75);
        for (voice, midi) in [(0, 60.0), (1, 72.0)] {
            let expected = crate::operator_coordinates::CoordinateMode::Xy
                .resolve(config.operators[2].xy_positions, [0.0; 2], midi)
                .unwrap()
                .pitch;
            assert_eq!(
                engine.voices[voice].operator_pitches[2].base_pitch,
                expected
            );
        }
        assert!(
            engine.voices[0].operator_pitches[0]
                .frequency_hz
                .is_finite()
        );
        assert!(
            engine.voices[1].operator_pitches[0]
                .frequency_hz
                .is_finite()
        );
    }

    #[test]
    fn scope_raw_signals_follow_latest_voice_and_ignore_levels() {
        let mut engine = audible_engine(0.001);
        assert_eq!(engine.scope_raw_signals(), [0.0; OPERATOR_COUNT]);
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 67, 127));
        for _ in 0..20 {
            engine.next_sample();
        }
        let raw = engine.scope_raw_signals();
        assert_eq!(raw, engine.voices[1].raw_signals);
        assert!(raw.iter().any(|signal| *signal != 0.0));
        assert!(raw.iter().all(|signal| signal.abs() <= 1.0));
    }

    #[test]
    fn pitch_snapshots_follow_modulation_voice_lifecycle_and_reset() {
        let mut engine = audible_engine(0.001);
        let mut config = constant_envelope_config(0.001);
        config.set_amount(0, 0, DestinationId::Modulator, 0.5);
        engine.set_envelope_config(config).unwrap();
        engine
            .set_modulator_amplitudes([1.0, 0.0, 0.0, 0.0])
            .unwrap();
        let mut routes = OperatorRoutingMatrix::default();
        routes.set_amount(0, 0, DestinationId::Tune, 0.5);
        engine.set_routing_matrix(routes).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 67, 127));
        for _ in 0..20 {
            engine.next_sample();
        }

        let snapshot = PitchSnapshot::default();
        engine.publish_pitch_snapshot(&snapshot);
        let frame = snapshot.read_latest().unwrap();
        assert!(frame.active_voices[0]);
        assert!(frame.active_voices[1]);
        assert_eq!(frame.displayed_voice, Some(1));
        assert_eq!(frame.note_generation, 2);
        assert_eq!(
            frame.first_coordinate_modulations[0],
            engine.voices[1].coordinate_modulations[0].0
        );
        assert_eq!(
            frame.base_pitches[0],
            engine.voices[1].base_operator_pitches[0].base_pitch
        );
        assert_eq!(frame.modulator_modulations[0], 0.5);
        assert_eq!(
            frame.result_pitches[0][0],
            engine.voices[0].operator_pitches[0].result_pitch
        );
        assert!(frame.result_pitches[0][0] > 60.0);

        engine.handle_event(&note_off(0, 0, 67));
        engine.publish_pitch_snapshot(&snapshot);
        assert!(snapshot.read_latest().unwrap().active_voices[0]);
        for _ in 0..64 {
            engine.next_sample();
        }
        engine.publish_pitch_snapshot(&snapshot);
        let frame = snapshot.read_latest().unwrap();
        assert!(frame.active_voices[0]);
        assert!(!frame.active_voices[1]);
        assert_eq!(frame.displayed_voice, Some(1));
        assert_eq!(
            frame.result_pitches[1][0],
            engine.voices[1].operator_pitches[0].result_pitch
        );
        assert_ne!(frame.result_pitches[1], [0.0; OPERATOR_COUNT]);

        engine.handle_event(&note_off(0, 0, 60));
        for _ in 0..64 {
            engine.next_sample();
        }
        engine.publish_pitch_snapshot(&snapshot);
        let frame = snapshot.read_latest().unwrap();
        assert!(!frame.active_voices[0]);
        assert_eq!(frame.displayed_voice, Some(1));
        assert_eq!(
            frame.result_pitches[1][0],
            engine.voices[1].operator_pitches[0].result_pitch
        );

        let mut full_engine = SynthEngine::default();
        for note in 0..VOICE_CAPACITY as u8 {
            full_engine.handle_event(&note_on(0, 0, note, 127));
        }
        full_engine.handle_event(&note_on(0, 0, 100, 127));
        full_engine.publish_pitch_snapshot(&snapshot);
        let stolen_frame = snapshot.read_latest().unwrap();
        assert!(stolen_frame.active_voices.into_iter().all(|active| active));
        assert_eq!(stolen_frame.displayed_voice, Some(0));
        assert_eq!(stolen_frame.note_generation, VOICE_CAPACITY as u64 + 1);
        assert!(
            stolen_frame
                .result_pitches
                .iter()
                .any(|pitches| pitches[0] == 100.0)
        );

        full_engine.reset(&AudioConfig::new(48_000.0, 64));
        full_engine.publish_pitch_snapshot(&snapshot);
        assert_eq!(snapshot.read_latest(), Some(PitchSnapshotFrame::default()));
    }

    #[test]
    fn invalid_pitch_configuration_preserves_the_previous_configuration_and_voice_state() {
        let mut engine = SynthEngine::default();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let previous_pitch = engine.voices[0].operator_pitches;
        let previous_config = engine.pitch_config;

        let mut invalid_config = OperatorPitchConfig::default();
        invalid_config.operators[2].reference = PitchReference::Operator(8);

        assert_eq!(
            engine.set_pitch_config(invalid_config),
            Err(PitchConfigError::OperatorOutOfRange { operator: 8 })
        );
        assert_eq!(engine.pitch_config, previous_config);
        assert_eq!(engine.voices[0].operator_pitches, previous_pitch);

        let mut cyclic_config = previous_config;
        cyclic_config.operators[0].reference = PitchReference::Operator(1);
        cyclic_config.operators[1].reference = PitchReference::Operator(0);
        assert_eq!(
            engine.set_pitch_config(cyclic_config),
            Err(PitchConfigError::CyclicReference { operator: 0 })
        );
        assert_eq!(engine.pitch_config, previous_config);
        assert_eq!(engine.voices[0].operator_pitches, previous_pitch);

        let mut overflow = OperatorPitchConfig::default();
        overflow.operators[0].tune_pitch = f32::MAX;
        overflow.operators[1].reference = PitchReference::Operator(0);
        overflow.operators[1].tune_pitch = f32::MAX;
        let mut idle_engine = SynthEngine::default();
        assert_eq!(
            idle_engine.set_pitch_config(overflow),
            Err(PitchConfigError::NonFiniteBasePitch { operator: 1 })
        );
        assert_eq!(idle_engine.pitch_config, OperatorPitchConfig::default());
        assert_eq!(
            engine.set_pitch_config(overflow),
            Err(PitchConfigError::NonFiniteBasePitch { operator: 1 })
        );
        assert_eq!(engine.pitch_config, previous_config);
        assert_eq!(engine.voices[0].operator_pitches, previous_pitch);
    }

    #[test]
    fn coordinate_mode_transitions_references_only_on_mode_changes() {
        use crate::operator_coordinates::CoordinateMode;

        let mut engine = SynthEngine::default();
        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Constant60;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Constant60
        );

        config.operators[0].coordinate_mode = CoordinateMode::Xy;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Center
        );
        assert_eq!(
            engine.pitch_controls.operators[0].reference,
            PitchReference::Constant60
        );

        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Center
        );
        config.operators[0].coordinate_mode = CoordinateMode::TuneOctave;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Constant60
        );

        config.operators[0].reference = PitchReference::Center;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Center
        );

        config.operators[0].reference = PitchReference::Operator(1);
        engine.set_pitch_config(config).unwrap();
        config.operators[0].coordinate_mode = CoordinateMode::Xy;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Operator(1)
        );
    }

    #[test]
    fn xy_rejects_unmappable_static_references_atomically() {
        use crate::operator_coordinates::{CoordinateError, CoordinateMode};

        let mut engine = SynthEngine::default();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let previous_config = engine.pitch_config;
        let previous_pitch = engine.voices[0].operator_pitches;

        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Center;
        config.operators[0].tune_pitch = -5.0;
        config.operators[1].reference = PitchReference::Operator(0);
        config.operators[1].coordinate_mode = CoordinateMode::Xy;
        assert_eq!(
            engine.set_pitch_config(config),
            Err(PitchConfigError::InvalidCoordinates {
                operator: 1,
                error: CoordinateError::UnmappableReference,
            })
        );
        assert_eq!(engine.pitch_config, previous_config);
        assert_eq!(engine.voices[0].operator_pitches, previous_pitch);
    }

    #[test]
    fn xy_operator_reference_uses_knob_pitch_per_voice_not_source_envelope_tune() {
        use crate::operator_coordinates::CoordinateMode;

        let mut engine = SynthEngine::default();
        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[1].reference = PitchReference::Operator(0);
        pitch.operators[1].coordinate_mode = CoordinateMode::Xy;
        pitch.operators[1].xy_positions = [0.5 + 10.0 / 532.0, 0.5];
        engine.set_pitch_config(pitch).unwrap();
        let mut config = constant_envelope_config(0.01);
        config.set_amount(0, 0, DestinationId::Tune, 32.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 72, 127));
        engine.next_sample();
        for (voice, midi) in [(0, 60.0), (1, 72.0)] {
            let pitches = engine.voices[voice].operator_pitches;
            assert_eq!(pitches[0].base_pitch, midi);
            assert!((pitches[0].result_pitch - (midi + 32.0)).abs() < 1e-3);
            // Op 1's reference is op 0's empty-circle pitch (midi), not midi + 32.
            let reference = crate::spiral::pitch_to_point(midi, 0.0).unwrap();
            let point =
                crate::spiral::pitch_to_point(pitches[1].result_pitch, pitches[1].octave_up)
                    .unwrap();
            assert!((point.x - reference.x - 10.0).abs() < 1e-3);
            assert!((point.y - reference.y).abs() < 1e-3);
            assert_eq!(
                engine.voices[voice].effective_octave_ups[1],
                pitches[1].octave_up
            );
            assert_eq!(
                engine.voices[voice].base_operator_pitches[0].base_pitch,
                pitches[0].base_pitch
            );
        }
    }

    #[test]
    fn voice_holds_last_resolved_pitches_when_modulated_resolution_fails() {
        use crate::operator_coordinates::CoordinateMode;

        let mut engine = audible_engine(0.01);
        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[1].reference = PitchReference::Operator(0);
        pitch.operators[1].coordinate_mode = CoordinateMode::Xy;
        engine.set_pitch_config(pitch).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        for _ in 0..32 {
            engine.next_sample();
        }
        let held = engine.voices[0].operator_pitches;

        // Bypass host range validation to simulate a non-finite runtime input;
        // resolve_modulated_with_order must fail and keep last resolved pitches.
        let mut routes = OperatorRoutingMatrix::default();
        routes.set_amount(0, 1, DestinationId::X, f32::INFINITY);
        engine.routing_matrix = routes;
        engine.has_tune_routes = true;

        assert!(engine.next_sample().is_finite());
        assert_eq!(engine.voices[0].operator_pitches, held);
    }

    #[test]
    fn route_and_envelope_amounts_follow_the_destination_operators_mode() {
        use crate::operator_coordinates::CoordinateMode;

        let mut engine = audible_engine(0.005);
        let mut envelopes = constant_envelope_config(0.005);
        envelopes.set_amount(0, 1, DestinationId::Tune, 5.0);
        envelopes.set_amount(0, 2, DestinationId::Octave, 0.25);
        envelopes.set_amount(0, 1, DestinationId::X, 20.0);
        envelopes.set_amount(0, 2, DestinationId::Y, -30.0);
        engine.set_envelope_config(envelopes).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 1, DestinationId::Tune, 12.0);
        routing.set_amount(0, 2, DestinationId::Octave, 0.5);
        routing.set_amount(0, 1, DestinationId::X, 10.0);
        routing.set_amount(0, 2, DestinationId::Y, 15.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        let mut pitch = OperatorPitchConfig::default();
        let step = |engine: &mut SynthEngine, pitch: OperatorPitchConfig| {
            engine.set_pitch_config(pitch).unwrap();
            engine.voices[0].previous_modulator_signals[0] = 1.0;
            engine.next_sample();
            engine.voices[0]
        };

        let voice = step(&mut engine, pitch);
        assert_eq!(voice.operator_pitches[1].result_pitch, 69.0 + 12.0 + 5.0);
        assert_eq!(voice.effective_octave_ups[2], 0.5 + 0.25);

        pitch.operators[1].coordinate_mode = CoordinateMode::Xy;
        pitch.operators[2].coordinate_mode = CoordinateMode::Xy;
        let voice = step(&mut engine, pitch);
        let xy = CoordinateMode::Xy;
        let expected_x = xy.resolve([0.5; 2], [10.0 + 20.0, 0.0], 69.0).unwrap();
        let expected_y = xy.resolve([0.5; 2], [0.0, 15.0 - 30.0], 69.0).unwrap();
        assert_eq!(voice.operator_pitches[1].result_pitch, expected_x.pitch);
        assert_eq!(voice.effective_octave_ups[1], expected_x.octave_up);
        assert_eq!(voice.operator_pitches[2].result_pitch, expected_y.pitch);
        assert_eq!(voice.effective_octave_ups[2], expected_y.octave_up);

        pitch.operators[1].coordinate_mode = CoordinateMode::TuneOctave;
        let voice = step(&mut engine, pitch);
        assert_eq!(voice.operator_pitches[1].result_pitch, 69.0 + 12.0 + 5.0);
    }

    #[test]
    fn initial_xy_constant_reference_uses_the_spiral_center() {
        use crate::operator_coordinates::CoordinateMode;

        let mut engine = SynthEngine::default();
        let mut config = OperatorPitchConfig::default();
        config.operators[0].coordinate_mode = CoordinateMode::Xy;
        config.operators[0].reference = PitchReference::Constant60;
        engine.set_pitch_config(config).unwrap();
        assert_eq!(
            engine.pitch_config.operators[0].reference,
            PitchReference::Center
        );
    }

    #[test]
    fn accepted_pitch_configuration_updates_active_voices_from_their_own_notes() {
        let mut engine = SynthEngine::default();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 72, 127));
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = 0.5;

        engine.set_pitch_config(config).unwrap();

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 60.5);
        assert_eq!(engine.voices[1].operator_pitches[0].base_pitch, 72.5);
        for _ in 0..256 {
            assert!(engine.next_sample().is_finite());
        }
    }

    #[test]
    fn pitch_and_carrier_updates_preserve_active_voice_phase_and_routing_history() {
        let mut engine = audible_engine(0.005);
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.voices[0].previous_modulator_signals = [1.0, -2.0, 3.0, -4.0];
        let phases: [f32; OPERATOR_COUNT] =
            std::array::from_fn(|index| engine.voices[0].phase(index));
        let history = engine.voices[0].previous_modulator_signals;

        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Constant60;
        config.operators[0].tune_pitch = 4.0;
        engine.set_pitch_config(config).unwrap();
        let mut envelopes = engine.envelope_config;
        envelopes.set_amount(0, 0, DestinationId::Carrier, 0.75);
        envelopes.set_amount(1, 0, DestinationId::Carrier, 0.5);
        engine.set_envelope_config(envelopes).unwrap();

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 64.0);
        assert_eq!(
            std::array::from_fn(|index| engine.voices[0].phase(index)),
            phases
        );
        assert_eq!(engine.voices[0].previous_modulator_signals, history);
        assert_eq!(
            [
                engine.envelope_config.amount(0, 0, DestinationId::Carrier),
                engine.envelope_config.amount(1, 0, DestinationId::Carrier),
                engine.envelope_config.amount(2, 0, DestinationId::Carrier),
                engine.envelope_config.amount(3, 0, DestinationId::Carrier),
            ],
            [0.75, 0.5, 0.0, 0.0]
        );
    }

    #[test]
    fn routing_uses_source_destination_orientation_and_sums_incoming_signals() {
        let mut engine = audible_engine(0.005);
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 1, DestinationId::Tune, 0.5);
        routing.set_amount(0, 2, DestinationId::Tune, 0.5);
        routing.set_amount(1, 2, DestinationId::Tune, 0.25);
        engine.set_routing_matrix(routing).unwrap();
        engine.voices[0].previous_modulator_signals = [6.0, -4.0, 0.0, 0.0];

        engine.next_sample();

        let pitches = engine.voices[0].operator_pitches;
        assert_eq!(pitches[0].result_pitch, 69.0);
        assert_eq!(pitches[1].result_pitch, 72.0);
        assert_eq!(pitches[2].result_pitch, 71.0);
    }

    #[test]
    fn invalid_routing_and_modulator_amplitudes_preserve_valid_controls() {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(constant_envelope_config(0.005))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 1, DestinationId::Tune, 0.5);
        engine.set_routing_matrix(routing).unwrap();
        engine
            .set_modulator_amplitudes([0.0, 0.5, -1.0, 1.0])
            .unwrap();
        let previous_routing = engine.routing_matrix;
        let previous_amplitudes = engine.modulator_amplitudes;

        routing.set_amount(3, 2, DestinationId::Tune, f32::INFINITY);
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::NonFinite {
                source: 3,
                destination: 2
            })
        );
        routing.set_amount(3, 2, DestinationId::Tune, 128.01);
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::OutOfRange {
                source: 3,
                destination: 2
            })
        );
        routing = previous_routing;
        routing.set_amount(0, 1, DestinationId::Tune, -128.0);
        routing.set_amount(1, 3, DestinationId::Octave, 1.01);
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::OutOfRange {
                source: 1,
                destination: 3
            })
        );
        assert_eq!(engine.routing_matrix, previous_routing);
        routing.set_amount(1, 3, DestinationId::Octave, f32::NAN);
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::NonFinite {
                source: 1,
                destination: 3
            })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, f32::NAN, 0.0, 0.0]),
            Err(ModulatorAmplitudeError::NonFinite { operator: 1 })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, 0.0, -1.01, 0.0]),
            Err(ModulatorAmplitudeError::OutOfRange { operator: 2 })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, 0.0, 0.0, 1.01]),
            Err(ModulatorAmplitudeError::OutOfRange { operator: 3 })
        );

        assert_eq!(engine.routing_matrix, previous_routing);
        assert_eq!(engine.modulator_amplitudes, previous_amplitudes);
        assert_eq!(engine.next_sample(), 0.0);
        assert!(engine.next_sample() > 0.0);
    }

    #[test]
    fn unsupported_operator_routes_are_rejected_atomically_without_muting() {
        let mut engine = audible_engine(0.005);
        let mut valid = OperatorRoutingMatrix::default();
        valid.set_amount(0, 0, DestinationId::Tune, 0.25);
        engine.set_routing_matrix(valid).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        for destination in [DestinationId::Carrier, DestinationId::Modulator] {
            let mut invalid = valid;
            invalid.set_amount(2, 1, destination, 0.5);
            assert_eq!(
                engine.set_routing_matrix(invalid),
                Err(OperatorRoutingError::UnsupportedDestination {
                    source: 2,
                    operator: 1
                })
            );
            assert_eq!(engine.routing_matrix, valid);
        }

        let mut zero_level_route = valid;
        zero_level_route.set_amount(2, 1, DestinationId::Carrier, -0.0);
        assert_eq!(engine.set_routing_matrix(zero_level_route), Ok(()));
        assert!(
            engine
                .routing_matrix
                .amount(2, 1, DestinationId::Carrier)
                .is_sign_negative()
        );
        for _ in 0..8 {
            let sample = engine.next_sample();
            assert!(sample.is_finite());
            if sample.abs() > 0.01 {
                return;
            }
        }
        panic!("valid routing should continue producing audible samples");
    }

    #[test]
    fn inactive_xy_amounts_do_not_sum_in_tune_mode_but_are_recalled_and_keep_release() {
        use crate::operator_coordinates::CoordinateMode;

        let mut zero_xy = audible_engine(0.001);
        let mut active_xy = audible_engine(0.001);
        let mut zero_config = constant_envelope_config(0.001);
        let mut active_config = zero_config;
        zero_config.params[2].release_s = 0.02;
        active_config.params[2].release_s = 0.02;
        active_config.set_amount(2, 0, DestinationId::X, 20.0);
        active_config.set_amount(2, 0, DestinationId::Y, -30.0);
        zero_xy.set_envelope_config(zero_config).unwrap();
        active_xy.set_envelope_config(active_config).unwrap();

        let mut routes = OperatorRoutingMatrix::default();
        routes.set_amount(0, 0, DestinationId::X, 12.0);
        routes.set_amount(1, 0, DestinationId::Y, 8.0);
        zero_xy
            .set_routing_matrix(OperatorRoutingMatrix::default())
            .unwrap();
        active_xy.set_routing_matrix(routes).unwrap();
        zero_xy
            .set_modulator_amplitudes([1.0; OPERATOR_COUNT])
            .unwrap();
        active_xy
            .set_modulator_amplitudes([1.0; OPERATOR_COUNT])
            .unwrap();
        zero_xy.handle_event(&note_on(0, 0, 69, 127));
        active_xy.handle_event(&note_on(0, 0, 69, 127));

        for _ in 0..64 {
            assert_eq!(
                zero_xy.next_sample().to_bits(),
                active_xy.next_sample().to_bits()
            );
        }
        assert_eq!(
            active_xy.envelope_config.amount(2, 0, DestinationId::X),
            20.0
        );
        assert_eq!(
            active_xy.envelope_config.amount(2, 0, DestinationId::Y),
            -30.0
        );
        assert!(active_xy.envelope_config.uses_envelope(2));

        zero_xy.handle_event(&note_off(0, 0, 69));
        active_xy.handle_event(&note_off(0, 0, 69));
        for _ in 0..100 {
            zero_xy.next_sample();
            active_xy.next_sample();
        }
        assert!(zero_xy.voices[0].note.is_none());
        assert!(active_xy.voices[0].note.is_some());

        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[0].coordinate_mode = CoordinateMode::Xy;
        active_xy.set_pitch_config(pitch).unwrap();
        active_xy.next_sample();
        assert_ne!(active_xy.voices[0].coordinate_modulations[0].0, 0.0);
        assert_ne!(active_xy.voices[0].coordinate_modulations[0].1, 0.0);
    }

    #[test]
    fn route_and_envelope_sources_sum_independently_for_one_destination() {
        let mut engine = audible_engine(0.005);
        let mut config = constant_envelope_config(0.005);
        config.set_amount(0, 0, DestinationId::Tune, 3.0);
        config.set_amount(1, 0, DestinationId::Tune, -1.0);
        engine.set_envelope_config(config).unwrap();
        let mut routes = OperatorRoutingMatrix::default();
        routes.set_amount(0, 0, DestinationId::Tune, 0.5);
        routes.set_amount(1, 0, DestinationId::Tune, 0.25);
        engine.set_routing_matrix(routes).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.voices[0].previous_modulator_signals = [6.0, -4.0, 0.0, 0.0];

        engine.next_sample();

        let route_sum =
            engine
                .routing_matrix
                .route_sum(&[6.0, -4.0, 0.0, 0.0], 0, DestinationId::Tune);
        let envelope_outputs =
            std::array::from_fn(|index| engine.voices[0].envelopes[index].output());
        let envelope_sum =
            engine
                .envelope_config
                .envelope_sum(&envelope_outputs, 0, DestinationId::Tune);
        assert_eq!(route_sum, 2.0);
        assert_eq!(envelope_sum, 2.0);
        assert_eq!(route_sum + envelope_sum, 4.0);
        assert_eq!(engine.voices[0].coordinate_modulations[0].0, 4.0);
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 73.0);
    }

    #[test]
    fn self_feedback_and_cycles_use_exactly_one_sample_of_history() {
        let mut engine = audible_engine(0.005);
        let mut envelopes = constant_envelope_config(0.005);
        envelopes.set_amount(0, 1, DestinationId::Carrier, 1.0);
        engine.set_envelope_config(envelopes).unwrap();
        engine
            .set_modulator_amplitudes([1.0, 1.0, 0.0, 0.0])
            .unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 0, DestinationId::Tune, 1.0);
        routing.set_amount(0, 1, DestinationId::Tune, 1.0);
        routing.set_amount(1, 0, DestinationId::Tune, 1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 69.0);
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 69.0);
        engine.next_sample();

        let previous_signal = 1.0 * (std::f32::consts::TAU * 440.0 / engine.sample_rate_hz).sin();
        assert!(
            (engine.voices[0].operator_pitches[0].result_pitch - (69.0 + 2.0 * previous_signal))
                .abs()
                < 1e-5
        );
        assert!(
            (engine.voices[0].operator_pitches[1].result_pitch - (69.0 + previous_signal)).abs()
                < 1e-5
        );
        for _ in 0..256 {
            assert!(engine.next_sample().is_finite());
        }
    }

    #[test]
    fn operator_references_use_knob_pitch_not_source_routed_tune() {
        let mut engine = audible_engine(0.005);
        let mut pitch_config = OperatorPitchConfig::default();
        pitch_config.operators[0].reference = PitchReference::Operator(1);
        engine.set_pitch_config(pitch_config).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(2, 1, DestinationId::Tune, 1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.voices[0].previous_modulator_signals[2] = 6.0;

        engine.next_sample();

        assert_eq!(engine.voices[0].operator_pitches[1].base_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 75.0);
        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);

        let snapshot = PitchSnapshot::default();
        engine.publish_pitch_snapshot(&snapshot);
        let frame = snapshot.read_latest().unwrap();
        assert_eq!(frame.result_pitches[0], [69.0, 75.0, 69.0, 69.0]);
        assert_eq!(frame.base_pitches, [69.0; 4]);
    }

    #[test]
    fn operator_routes_sum_before_octave_clamp_and_stay_local() {
        let mut engine = audible_engine(0.005);
        let mut config = constant_envelope_config(0.005);
        config.set_amount(0, 1, DestinationId::Octave, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.set_octave_ups([0.0, 0.75, 0.0, 0.0]).unwrap();
        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[0].reference = PitchReference::Operator(1);
        engine.set_pitch_config(pitch).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(2, 1, DestinationId::Tune, -12.0);
        routing.set_amount(2, 1, DestinationId::Octave, -1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.voices[0].previous_modulator_signals[2] = 1.0;
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[1].base_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 57.0);
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
        assert_eq!(engine.voices[0].effective_octave_ups[1], 0.75);

        engine.voices[0].previous_modulator_signals[2] = -1.0;
        engine.next_sample();
        assert_eq!(engine.voices[0].effective_octave_ups[1], 1.0);
        config.set_amount(0, 1, DestinationId::Octave, -1.0);
        engine.set_envelope_config(config).unwrap();
        engine.voices[0].previous_modulator_signals[2] = 1.0;
        engine.next_sample();
        assert_eq!(engine.voices[0].effective_octave_ups[1], 0.0);

        engine
            .set_routing_matrix(OperatorRoutingMatrix::default())
            .unwrap();
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 69.0);
    }

    #[test]
    fn modulation_history_is_per_voice_and_preserved_until_retirement() {
        let mut engine = audible_engine(0.005);
        engine.set_modulator_amplitudes([1.0; 4]).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 0, DestinationId::Tune, 1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 72, 127));
        engine.voices[0].previous_modulator_signals[0] = 1.0;
        engine.voices[1].previous_modulator_signals[0] = 2.0;

        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 61.0);
        assert_eq!(engine.voices[1].operator_pitches[0].result_pitch, 74.0);

        engine.voices[0].previous_modulator_signals[0] = 1.0;
        engine.voices[1].previous_modulator_signals[0] = 2.0;
        let previous_history = engine.voices[0].previous_modulator_signals;
        engine.set_modulator_amplitudes([0.5; 4]).unwrap();
        routing.set_amount(0, 0, DestinationId::Tune, 0.5);
        engine.set_routing_matrix(routing).unwrap();
        assert_eq!(
            engine.voices[0].previous_modulator_signals,
            previous_history
        );

        engine.handle_event(&note_off(0, 0, 60));
        assert!(engine.voices[0].note.is_some());
        assert_eq!(
            engine.voices[0].previous_modulator_signals,
            previous_history
        );
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 60.5);
        assert_eq!(engine.voices[1].operator_pitches[0].result_pitch, 73.0);
        for _ in 0..1_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
        assert_eq!(engine.voices[0].previous_modulator_signals, [0.0; 4]);
        assert!(engine.voices[1].note.is_some());
    }

    #[test]
    fn pitch_conversion_cap_and_oscillator_limit_are_both_applied() {
        let mut engine = audible_engine(0.005);
        engine.reset(&AudioConfig::new(8_000.0, 64));
        engine
            .set_envelope_config(constant_envelope_config(0.005))
            .unwrap();
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = 100.0;
        engine.set_pitch_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        engine.next_sample();

        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 169.0);
        assert_eq!(
            engine.voices[0].operator_pitches[0].frequency_hz,
            8_000.0 * 0.245
        );
        assert_eq!(pitch_to_frequency(169.0), pitch_to_frequency(123.0));
        let expected = (std::f32::consts::TAU * 8_000.0 * 0.245 / 8_000.0).sin();
        assert!((engine.next_sample() - expected).abs() < 1e-5);
    }

    #[test]
    fn octave_up_controls_are_validated_atomically_without_resetting_voice_state() {
        let mut engine = audible_engine(0.005);
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.voices[0].previous_modulator_signals = [1.0, -2.0, 3.0, -4.0];
        let phase_before = engine.voices[0].phase(0);

        engine.set_octave_ups([0.25, 0.5, 0.75, 1.0]).unwrap();
        assert_eq!(engine.octave_ups, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(engine.voices[0].phase(0), phase_before);
        assert_eq!(
            engine.voices[0].previous_modulator_signals,
            [1.0, -2.0, 3.0, -4.0]
        );

        assert_eq!(
            engine.set_octave_ups([0.0, f32::NAN, 0.0, 0.0]),
            Err(OctaveUpError::NonFinite { operator: 1 })
        );
        assert_eq!(
            engine.set_octave_ups([0.0, 0.0, -0.01, 0.0]),
            Err(OctaveUpError::OutOfRange { operator: 2 })
        );
        assert_eq!(engine.octave_ups, [0.25, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn octave_up_is_per_operator_and_voices_keep_independent_phase() {
        let mut engine = audible_engine(0.005);
        engine.reset(&AudioConfig::new(48_000.0, 64));
        engine
            .set_envelope_config(constant_envelope_config(0.005))
            .unwrap();
        let mut envelopes = engine.envelope_config;
        envelopes.set_amount(0, 1, DestinationId::Carrier, 1.0);
        engine.set_envelope_config(envelopes).unwrap();
        let mut pitch_config = OperatorPitchConfig::default();
        pitch_config.operators[1].reference = PitchReference::Constant60;
        engine.set_pitch_config(pitch_config).unwrap();
        engine.set_octave_ups([1.0, 0.0, 0.0, 0.0]).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        let expected = (std::f32::consts::TAU * 880.0 / engine.sample_rate_hz).sin()
            + (std::f32::consts::TAU * pitch_to_frequency(60.0) / engine.sample_rate_hz).sin();
        assert!((engine.next_sample() - expected).abs() < 1e-5);

        for _ in 0..16 {
            engine.next_sample();
        }
        engine.handle_event(&note_on(0, 0, 72, 127));
        assert_ne!(engine.voices[0].phase(0), 0.0);
        assert_eq!(engine.voices[1].phase(0), 0.0);
    }

    #[test]
    fn modulation_changes_frequency_without_restarting_the_shared_phase() {
        let mut engine = audible_engine(0.005);
        engine
            .set_modulator_amplitudes([1.0, 0.0, 0.0, 0.0])
            .unwrap();
        engine.set_octave_ups([0.5, 0.0, 0.0, 0.0]).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 0, DestinationId::Tune, 1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.next_sample();

        let lower_phase = std::f32::consts::TAU * 440.0 / engine.sample_rate_hz;
        let blended_modulator = 1.0 * (0.5 * (lower_phase.sin() + (2.0 * lower_phase).sin()));
        assert!((engine.voices[0].previous_modulator_signals[0] - blended_modulator).abs() < 1e-5);
        let phase_before_pitch_change = engine.voices[0].phase(0);
        engine.next_sample();

        let result_pitch = 69.0 + blended_modulator;
        let modulated_frequency = pitch_to_frequency(result_pitch);
        assert!((engine.voices[0].operator_pitches[0].result_pitch - result_pitch).abs() < 1e-6);
        assert!(
            (engine.voices[0].phase(0)
                - (phase_before_pitch_change + modulated_frequency / engine.sample_rate_hz))
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn operators_keep_independent_pitch_and_oscillator_state() {
        let mut config = OperatorPitchConfig::default();
        config.operators[1].reference = PitchReference::Constant60;
        let mut engine = audible_engine(0.005);
        engine.set_pitch_config(config).unwrap();
        let mut envelopes = engine.envelope_config;
        envelopes.set_amount(0, 1, DestinationId::Carrier, 1.0);
        engine.set_envelope_config(envelopes).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].base_pitch, 60.0);
        assert_ne!(
            engine.voices[0].operator_pitches[0].frequency_hz,
            engine.voices[0].operator_pitches[1].frequency_hz
        );

        let expected = (std::f32::consts::TAU * 440.0 / engine.sample_rate_hz).sin()
            + (std::f32::consts::TAU * pitch_to_frequency(60.0) / engine.sample_rate_hz).sin();
        assert_eq!(engine.next_sample(), 0.0);
        assert!((engine.next_sample() - expected).abs() < 1e-6);
    }

    #[test]
    fn unassigned_operator_has_zero_amplitude() {
        let mut engine = SynthEngine::default();
        let mut config = engine.envelope_config;
        for operator in 0..OPERATOR_COUNT {
            for envelope in 0..ENVELOPE_COUNT {
                config.set_amount(envelope, operator, DestinationId::Carrier, 0.0);
            }
        }
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        assert!((0..512).all(|_| engine.next_sample() == 0.0));
        assert_eq!(engine.voices[0].operator_pitches[0].frequency_hz, 440.0);
        engine.handle_event(&note_off(0, 0, 69));
        assert!(engine.voices[0].note.is_none());
    }

    #[test]
    fn default_engine_is_silent_until_a_note_and_produces_an_enveloped_sound() {
        let mut engine = SynthEngine::default();
        assert!((0..256).all(|_| engine.next_sample() == 0.0));
        engine.handle_event(&note_on(0, 0, 69, 127));
        assert!((0..512).any(|_| engine.next_sample().abs() > 0.01));
    }

    #[test]
    fn fourth_envelope_shapes_audio_and_keeps_its_release_tail_alive() {
        let mut engine = SynthEngine::default();
        let mut config = EnvelopeConfig::default();
        config.params[3] = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.01,
        };
        for operator in 0..OPERATOR_COUNT {
            for envelope in 0..ENVELOPE_COUNT {
                config.set_amount(envelope, operator, DestinationId::Carrier, 0.0);
            }
        }
        config.set_amount(3, 0, DestinationId::Carrier, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        assert_eq!(engine.next_sample(), 0.0);
        assert!(engine.next_sample().abs() > 0.01);
        assert_eq!(engine.voices[0].envelopes[3].output(), 1.0);

        engine.handle_event(&note_off(0, 0, 69));
        for _ in 0..100 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_some());
        for _ in 0..600 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
    }

    fn envelope_config(assignments: [[f32; 2]; 4]) -> EnvelopeConfig {
        let mut config = EnvelopeConfig::default();
        config.params[0] = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 0.5,
            release_s: 0.1,
        };
        config.params[1] = EnvParam {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 0.25,
            release_s: 0.01,
        };
        for (operator, [first, second]) in assignments.into_iter().enumerate() {
            config.set_amount(0, operator, DestinationId::Carrier, first);
            config.set_amount(1, operator, DestinationId::Carrier, second);
            config.set_amount(2, operator, DestinationId::Carrier, 0.0);
            config.set_amount(3, operator, DestinationId::Carrier, 0.0);
        }
        config
    }

    fn sine_at(engine: &SynthEngine, samples: usize, frequency_hz: f32) -> f32 {
        (std::f32::consts::TAU * frequency_hz * samples as f32 / engine.sample_rate_hz).sin()
    }

    #[test]
    fn assigned_envelope_shapes_the_operator() {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(envelope_config([[1.0, 0.0], [0.0; 2], [0.0; 2], [0.0; 2]]))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        for sample in 1..=200 {
            let expected = sine_at(&engine, sample - 1, 440.0) * 0.5;
            assert!((engine.next_sample() - expected).abs() < 1e-5, "{sample}");
        }
    }

    #[test]
    fn one_envelope_feeds_several_operators_and_sources_sum_per_operator() {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(envelope_config([
                [0.5, 0.0],
                [0.5, 0.0],
                [1.0, -0.5],
                [0.0; 2],
            ]))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        // Weighted contributions are 0.25, 0.25, and 0.5 - 0.125.
        engine.next_sample();
        let sample = engine.next_sample();
        let expected = sine_at(&engine, 1, 440.0) * (0.25 + 0.25 + 0.375);
        assert!((sample - expected).abs() < 1e-5);
    }

    #[test]
    fn released_voice_lasts_until_the_assigned_release_tail_finishes() {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(envelope_config([[1.0, 0.0], [0.0; 2], [0.0; 2], [0.0; 2]]))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..1_000 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 69));

        // Envelope 0 releases over 100 ms, keeping the voice active through its tail.
        for _ in 0..2_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_some());
        for _ in 0..3_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
    }

    #[test]
    fn assignment_changes_do_not_retrigger_running_envelopes() {
        let mut engine = SynthEngine::default();
        let mut config = envelope_config([[0.0; 2]; 4]);
        config.params[0].attack_s = 1.0;
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..22_050 {
            engine.next_sample();
        }
        let level = engine.voices[0].envelopes[0].output();
        assert!((level - 0.5).abs() < 1e-3);

        config.set_amount(0, 0, DestinationId::Carrier, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.next_sample();
        assert!(engine.voices[0].envelopes[0].output() > level);
    }

    #[test]
    fn voices_keep_independent_envelope_state() {
        let mut engine = SynthEngine::default();
        let mut config = envelope_config([[1.0, 0.0], [0.0; 2], [0.0; 2], [0.0; 2]]);
        config.params[0].attack_s = 1.0;
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        for _ in 0..22_050 {
            engine.next_sample();
        }
        engine.handle_event(&note_on(0, 0, 64, 127));
        engine.next_sample();

        assert!(engine.voices[0].envelopes[0].output() > 0.49);
        assert!(engine.voices[1].envelopes[0].output() < 0.001);
    }

    #[test]
    fn modulator_envelopes_are_independent_for_overlapping_voices() {
        let mut engine = SynthEngine::default();
        let mut config = constant_envelope_config(0.005);
        config.params[0].attack_s = 1.0;
        config.set_amount(0, 0, DestinationId::Modulator, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..22_050 {
            engine.next_sample();
        }
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.next_sample();
        assert!(engine.voices[0].envelopes[0].output() > 0.49);
        assert!(engine.voices[1].envelopes[0].output() < 0.001);
        assert!(engine.voices[0].previous_modulator_signals[0].abs() > 0.01);
        assert!(engine.voices[1].previous_modulator_signals[0].abs() < 0.001);
    }

    #[test]
    fn stealing_restarts_envelopes_and_fades_in() {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(envelope_config([[1.0, 0.0], [0.0; 2], [0.0; 2], [0.0; 2]]))
            .unwrap();
        for note in 0..VOICE_CAPACITY as u8 {
            engine.handle_event(&note_on(0, 0, note, 127));
        }
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_on(0, 0, 100, 127));

        assert_eq!(engine.voices[0].envelopes[0].output(), 0.0);
        assert_eq!(engine.voices[0].fade_gain, 0.0);
    }

    #[test]
    fn invalid_envelope_configuration_preserves_the_previous_one() {
        let mut engine = SynthEngine::default();
        let previous = engine.envelope_config;
        let previous_used_envelopes = engine.used_envelopes;
        let mut invalid = EnvelopeConfig::default();
        invalid.set_amount(0, 0, DestinationId::Carrier, 1.1);

        assert!(engine.set_envelope_config(invalid).is_err());
        assert_eq!(engine.envelope_config, previous);
        assert_eq!(engine.used_envelopes, previous_used_envelopes);

        invalid = previous;
        invalid.set_amount(1, 1, DestinationId::Modulator, -64.1);
        assert!(engine.set_envelope_config(invalid).is_err());
        assert_eq!(engine.envelope_config, previous);
        assert_eq!(engine.used_envelopes, previous_used_envelopes);

        invalid = previous;
        invalid.set_amount(1, 1, DestinationId::Tune, f32::NAN);
        assert!(engine.set_envelope_config(invalid).is_err());
        assert_eq!(engine.envelope_config, previous);
        assert_eq!(engine.used_envelopes, previous_used_envelopes);

        invalid = previous;
        invalid.set_amount(0, 2, DestinationId::Octave, 1.01);
        assert!(engine.set_envelope_config(invalid).is_err());
        assert_eq!(engine.envelope_config, previous);
        assert_eq!(engine.used_envelopes, previous_used_envelopes);
    }

    #[test]
    fn independent_paths_use_raw_signal_and_unclamped_envelope_sums() {
        let mut engine = SynthEngine::default();
        let mut config = constant_envelope_config(0.005);
        config.set_amount(0, 0, DestinationId::Carrier, -1.0);
        config.set_amount(1, 0, DestinationId::Carrier, -1.0);
        config.set_amount(0, 0, DestinationId::Modulator, 1.0);
        config.set_amount(1, 0, DestinationId::Modulator, 1.0);
        config.set_amount(0, 1, DestinationId::Modulator, -1.0);
        engine.set_envelope_config(config).unwrap();
        engine
            .set_modulator_amplitudes([1.0, 0.0, 0.0, 0.0])
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        let carrier = engine.next_sample();
        let raw = carrier / -2.0;
        assert!(raw > 0.0);
        assert!((engine.voices[0].previous_modulator_signals[0] - raw * 3.0).abs() < 1e-5);
        assert!((engine.voices[0].previous_modulator_signals[1] + raw * 1.0).abs() < 1e-5);
        assert_eq!(engine.modulator_amplitudes[0], 1.0);
    }

    #[test]
    fn modulator_only_assignment_keeps_released_voice_until_its_tail_finishes() {
        let mut engine = SynthEngine::default();
        let mut config = envelope_config([[0.0; 2]; 4]);
        config.set_amount(0, 1, DestinationId::Modulator, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..100 {
            assert_eq!(engine.next_sample(), 0.0);
        }
        engine.handle_event(&note_off(0, 0, 69));
        assert!(engine.voices[0].note.is_some());
        for _ in 0..2_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_some());
        for _ in 0..3_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
    }

    #[test]
    fn carrier_and_modulator_tails_both_control_voice_retirement() {
        let mut engine = SynthEngine::default();
        let mut config = envelope_config([[0.0, 1.0], [0.0; 2], [0.0; 2], [0.0; 2]]);
        config.set_amount(0, 1, DestinationId::Modulator, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 69));
        for _ in 0..1_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].envelopes[1].is_released());
        assert!(engine.voices[0].note.is_some());
        for _ in 0..4_000 {
            engine.next_sample();
        }
        assert!(engine.voices[0].note.is_none());
    }

    #[test]
    fn envelope_tune_stays_local_in_reversed_reference_chain_per_voice() {
        let mut engine = SynthEngine::default();
        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[0].reference = PitchReference::Operator(1);
        pitch.operators[1].reference = PitchReference::Operator(2);
        pitch.operators[0].tune_pitch = 2.0;
        pitch.operators[1].tune_pitch = -1.0;
        engine.set_pitch_config(pitch).unwrap();
        let mut config = constant_envelope_config(0.01);
        config.params[0].attack_s = 0.1;
        config.set_amount(0, 2, DestinationId::Tune, 12.0);
        config.set_amount(0, 1, DestinationId::Tune, -4.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_on(0, 0, 72, 127));
        engine.next_sample();
        for (voice, midi) in [(0, 60.0), (1, 72.0)] {
            let level = engine.voices[voice].envelopes[0].output();
            let pitches = engine.voices[voice].operator_pitches;
            assert!((pitches[2].base_pitch - midi).abs() < 1e-4);
            assert!((pitches[2].result_pitch - (midi + 12.0 * level)).abs() < 1e-4);
            assert!((pitches[1].base_pitch - (midi - 1.0)).abs() < 1e-4);
            assert!((pitches[1].result_pitch - (midi - 1.0 - 4.0 * level)).abs() < 1e-4);
            assert!((pitches[0].base_pitch - (midi + 1.0)).abs() < 1e-4);
            assert!((pitches[0].result_pitch - (midi + 1.0)).abs() < 1e-4);
            assert_eq!(
                engine.voices[voice]
                    .base_operator_pitches
                    .map(|p| p.base_pitch),
                pitches.map(|p| p.base_pitch)
            );
        }
        assert!(engine.voices[0].envelopes[0].output() > engine.voices[1].envelopes[0].output());
        for operator in 0..OPERATOR_COUNT {
            for envelope in 0..ENVELOPE_COUNT {
                config.set_amount(envelope, operator, DestinationId::Tune, 0.0);
            }
        }
        let phase = engine.voices[0].phase(0);
        let history = engine.voices[0].previous_modulator_signals;
        engine.set_envelope_config(config).unwrap();
        assert_eq!(phase, engine.voices[0].phase(0));
        assert_eq!(history, engine.voices[0].previous_modulator_signals);
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 61.0);
    }

    #[test]
    fn tune_and_octave_assignments_keep_release_and_snapshot_voice_specific() {
        for tune_only in [true, false] {
            let mut engine = SynthEngine::default();
            engine.set_octave_ups([0.25, 0.0, 0.0, 0.0]).unwrap();
            let mut config = constant_envelope_config(0.01);
            for operator in 0..OPERATOR_COUNT {
                for envelope in 0..ENVELOPE_COUNT {
                    config.set_amount(envelope, operator, DestinationId::Carrier, 0.0);
                }
            }
            config.params[0].attack_s = 0.01;
            if tune_only {
                config.set_amount(0, 0, DestinationId::Tune, 12.0);
            } else {
                config.set_amount(0, 0, DestinationId::Octave, 1.0);
            }
            engine.set_envelope_config(config).unwrap();
            engine.handle_event(&note_on(0, 0, 60, 127));
            for _ in 0..200 {
                engine.next_sample();
            }
            engine.handle_event(&note_on(0, 0, 72, 127));
            engine.next_sample();
            let snapshot = PitchSnapshot::default();
            engine.publish_pitch_snapshot(&snapshot);
            let frame = snapshot.read_latest().unwrap();
            assert_eq!(frame.displayed_voice, Some(1));
            assert_eq!(
                frame.octave_ups[0],
                engine.voices[1].effective_octave_ups[0]
            );
            if !tune_only {
                assert!(engine.voices[0].effective_octave_ups[0] > frame.octave_ups[0]);
            }
            engine.handle_event(&note_off(0, 0, 72));
            assert!(engine.voices[1].note.is_some());
            for _ in 0..600 {
                engine.next_sample();
            }
            assert!(engine.voices[1].note.is_none());
            engine.publish_pitch_snapshot(&snapshot);
            let ended = snapshot.read_latest().unwrap();
            assert_eq!(ended.octave_ups, engine.voices[1].effective_octave_ups);
            assert_eq!(
                ended.result_pitches[1][0],
                engine.voices[1].operator_pitches[0].result_pitch
            );
            engine.set_octave_ups([0.75, 0.0, 0.0, 0.0]).unwrap();
            engine.publish_pitch_snapshot(&snapshot);
            assert_eq!(snapshot.read_latest().unwrap().octave_ups, ended.octave_ups);
        }
    }

    #[test]
    fn octave_envelope_changes_the_oscillator_crossfade() {
        let mut engine = SynthEngine::default();
        let mut config = constant_envelope_config(0.01);
        config.set_amount(0, 0, DestinationId::Octave, 1.0);
        engine.set_envelope_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        assert_eq!(engine.next_sample(), 0.0);
        let expected = (std::f32::consts::TAU * 880.0 / engine.sample_rate_hz).sin();
        assert!((engine.next_sample() - expected).abs() < 1e-5);
    }

    #[test]
    fn extreme_modulation_with_feedback_remains_finite() {
        let mut engine = SynthEngine::default();
        let mut config = constant_envelope_config(0.005);
        for operator in 0..OPERATOR_COUNT {
            for envelope in 0..2 {
                config.set_amount(envelope, operator, DestinationId::Carrier, 1.0);
                config.set_amount(envelope, operator, DestinationId::Modulator, 1.0);
            }
        }
        engine.set_envelope_config(config).unwrap();
        engine.set_modulator_amplitudes([1.0; 4]).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        for source in 0..OPERATOR_COUNT {
            for operator in 0..OPERATOR_COUNT {
                routing.set_amount(source, operator, DestinationId::Tune, 1.0);
                routing.set_amount(source, operator, DestinationId::Octave, 1.0);
            }
        }
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 127, 127));
        for _ in 0..10_000 {
            assert!(engine.next_sample().is_finite());
            assert!(
                engine.voices[0]
                    .operator_pitches
                    .iter()
                    .all(|pitch| pitch.result_pitch.is_finite())
            );
        }
    }

    #[test]
    fn envelope_shaped_output_stays_finite_across_sample_rates() {
        for sample_rate in [8_000.0, 44_100.0, 96_000.0] {
            let mut engine = SynthEngine::default();
            engine.reset(&AudioConfig::new(sample_rate, 64));
            engine
                .set_envelope_config(envelope_config([[1.0, 1.0]; 4]))
                .unwrap();
            engine.handle_event(&note_on(0, 0, 60, 100));
            for sample in 0..20_000 {
                if sample == 10_000 {
                    engine.handle_event(&note_off(0, 0, 60));
                }
                assert!(engine.next_sample().is_finite());
            }
        }
    }

    const XY_SPIRE_SECOND_DIFF_BOUND: f32 = 0.35;

    fn xy_center_config(x: f32, y: f32) -> OperatorPitchConfig {
        let span = 2.0 * crate::spiral::SPIRAL_MAX_RADIUS;
        let mut config = OperatorPitchConfig::default();
        config.operators[0].coordinate_mode = CoordinateMode::Xy;
        config.operators[0].reference = PitchReference::Center;
        config.operators[0].xy_positions = [
            (x + crate::spiral::SPIRAL_MAX_RADIUS) / span,
            (y + crate::spiral::SPIRAL_MAX_RADIUS) / span,
        ];
        config
    }

    fn max_second_difference(samples: &[f32]) -> f32 {
        samples
            .windows(3)
            .map(|window| (window[2] - 2.0 * window[1] + window[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn outward_xy_spire_crossing_keeps_sounding_waveform_continuous() {
        let mut engine = audible_engine(0.01);
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut samples = Vec::with_capacity(192);
        for _ in 0..64 {
            samples.push(engine.next_sample());
        }
        let before = engine.voices[0].operator_pitches[0];
        assert!((before.result_pitch - 69.0).abs() < 1e-3, "{before:?}");
        assert!((before.octave_up - 11.0 / 12.0).abs() < 1e-3, "{before:?}");

        engine
            .set_pitch_config(xy_center_config(-146.0, 0.0))
            .unwrap();
        for _ in 0..128 {
            samples.push(engine.next_sample());
        }
        let after = engine.voices[0].operator_pitches[0];
        assert!((after.result_pitch - 81.0).abs() < 1e-3, "{after:?}");
        assert!((after.octave_up - 1.0 / 12.0).abs() < 1e-3, "{after:?}");
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let peak = max_second_difference(&samples);
        assert!(
            peak < XY_SPIRE_SECOND_DIFF_BOUND,
            "outward X/Y spire crossing second-difference peak {peak}"
        );
    }

    #[test]
    fn inward_xy_spire_crossing_keeps_sounding_waveform_continuous() {
        let mut engine = audible_engine(0.01);
        engine
            .set_pitch_config(xy_center_config(-146.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut samples = Vec::with_capacity(192);
        for _ in 0..64 {
            samples.push(engine.next_sample());
        }
        let before = engine.voices[0].operator_pitches[0];
        assert!((before.result_pitch - 81.0).abs() < 1e-3, "{before:?}");
        assert!((before.octave_up - 1.0 / 12.0).abs() < 1e-3, "{before:?}");

        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        for _ in 0..128 {
            samples.push(engine.next_sample());
        }
        let after = engine.voices[0].operator_pitches[0];
        assert!((after.result_pitch - 69.0).abs() < 1e-3, "{after:?}");
        assert!((after.octave_up - 11.0 / 12.0).abs() < 1e-3, "{after:?}");
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let peak = max_second_difference(&samples);
        assert!(
            peak < XY_SPIRE_SECOND_DIFF_BOUND,
            "inward X/Y spire crossing second-difference peak {peak}"
        );
    }

    #[test]
    fn per_sample_modulated_xy_spire_crossing_preserves_phase_and_routing_history() {
        let mut engine = audible_engine(0.01);
        let mut envelopes = constant_envelope_config(0.01);
        envelopes.params[1] = EnvParam {
            attack_s: 0.005,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.01,
        };
        envelopes.set_amount(1, 0, DestinationId::X, -2.0);
        engine.set_envelope_config(envelopes).unwrap();
        engine
            .set_modulator_amplitudes([0.0, 1.0, 0.0, 0.0])
            .unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(1, 0, DestinationId::X, 1.0);
        engine.set_routing_matrix(routing).unwrap();
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        let mut samples = Vec::new();
        let mut crossing_sample: Option<usize> = None;
        for sample_index in 0..500 {
            let previous_history = engine.voices[0].previous_modulator_signals;
            let previous_pitch = engine.voices[0].operator_pitches[0];
            let sample = engine.next_sample();
            samples.push(sample);
            let current_pitch = engine.voices[0].operator_pitches[0];
            let delta_pitch = current_pitch.result_pitch - previous_pitch.result_pitch;
            let delta_blend = current_pitch.octave_up - previous_pitch.octave_up;
            if crossing_sample.is_none()
                && delta_pitch.abs() > 6.0
                && delta_pitch * delta_blend < 0.0
            {
                crossing_sample = Some(sample_index);
                let envelope_output = engine.voices[0].envelopes[1].output();
                let expected_x_modulation = previous_history[1] + envelope_output * -2.0;
                let actual_x_modulation = engine.voices[0].coordinate_modulations[0].0;
                assert!(
                    (actual_x_modulation - expected_x_modulation).abs() < 1e-4,
                    "crossing modulation {actual_x_modulation} != {expected_x_modulation}"
                );
                assert_ne!(previous_history[1], 0.0);
                assert_eq!(
                    engine.voices[0].previous_modulator_signals[1],
                    engine.voices[0].raw_signals[1]
                );
                assert_ne!(engine.voices[0].previous_modulator_signals[1], 0.0);
            }
        }
        let crossing_sample = crossing_sample.expect("X/Y modulation must cross a spire");
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let window_start = crossing_sample.saturating_sub(2);
        let window_end = (crossing_sample + 4).min(samples.len() - 1);
        let peak = max_second_difference(&samples[window_start..=window_end]);
        assert!(
            peak < XY_SPIRE_SECOND_DIFF_BOUND,
            "per-sample modulated crossing second-difference peak {peak}"
        );
    }

    #[test]
    fn tune_octave_changes_and_clamped_octave_do_not_remap_phase() {
        fn compare_next_sample(engine: &mut SynthEngine, reference: &mut SineOscillator) {
            let actual = engine.next_sample();
            let voice = &engine.voices[0];
            reference.set_frequency(pitch_to_frequency(voice.operator_pitches[0].result_pitch));
            let expected = reference.next_sample(voice.effective_octave_ups[0]);
            assert!(
                (actual - expected).abs() < 1e-6,
                "actual {actual} != reference {expected}"
            );
        }

        let mut engine = audible_engine(0.005);
        engine.set_octave_ups([0.5, 0.0, 0.0, 0.0]).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut reference = SineOscillator::default();
        reference.reset(engine.sample_rate_hz);
        for _ in 0..64 {
            compare_next_sample(&mut engine, &mut reference);
        }

        // Push Tune/Octave blend up with envelope modulation and clamp it at 1.0
        // while also jumping the pitch by +12 semitones at a block boundary.
        let mut envelopes = constant_envelope_config(0.005);
        envelopes.set_amount(1, 0, DestinationId::Octave, 0.5);
        engine.set_envelope_config(envelopes).unwrap();
        engine.set_octave_ups([1.0, 0.0, 0.0, 0.0]).unwrap();
        let mut pitch = OperatorPitchConfig::default();
        pitch.operators[0].tune_pitch = 12.0;
        engine.set_pitch_config(pitch).unwrap();
        for _ in 0..128 {
            compare_next_sample(&mut engine, &mut reference);
            assert_eq!(engine.voices[0].effective_octave_ups[0], 1.0);
            assert!((engine.voices[0].operator_pitches[0].result_pitch - 81.0).abs() < 1e-4);
            assert_eq!(engine.voices[0].xf_remaining[0], 0);
        }

        let mut routing = OperatorRoutingMatrix::default();
        routing.set_amount(0, 0, DestinationId::Octave, 0.5);
        engine.set_routing_matrix(routing).unwrap();
        engine
            .set_modulator_amplitudes([1.0, 0.0, 0.0, 0.0])
            .unwrap();
        engine.set_octave_ups([0.25, 0.0, 0.0, 0.0]).unwrap();
        for _ in 0..64 {
            compare_next_sample(&mut engine, &mut reference);
            assert_eq!(engine.voices[0].xf_remaining[0], 0);
        }
    }

    #[test]
    fn non_crossing_xy_motion_matches_shared_phase_reference() {
        fn compare_next_sample(
            engine: &mut SynthEngine,
            reference: &mut SineOscillator,
            previous_pitch: &mut f32,
            previous_blend: &mut f32,
            was_xy: &mut bool,
        ) -> f32 {
            let actual = engine.next_sample();
            let voice = &engine.voices[0];
            let result_pitch = voice.operator_pitches[0].result_pitch;
            let octave_up = voice.effective_octave_ups[0];
            let delta_pitch = result_pitch - *previous_pitch;
            let delta_blend = octave_up - *previous_blend;
            let bit_exact = delta_blend.abs() <= XY_BLEND_XF_THRESHOLD;
            reference.set_frequency(pitch_to_frequency(voice.operator_pitches[0].result_pitch));
            if *was_xy && delta_pitch.abs() > 6.0 && delta_pitch * delta_blend < 0.0 {
                let turn_delta = (delta_pitch / 12.0).round() as i32;
                if turn_delta != 0 {
                    reference.remap_phase_for_turns(turn_delta);
                }
            }
            let expected = reference.next_sample(octave_up);
            if voice.xf_remaining[0] == 0 {
                if bit_exact {
                    assert_eq!(actual, expected);
                } else {
                    assert!(
                        (actual - expected).abs() < 1e-6,
                        "actual {actual} != uninterrupted main reference {expected}"
                    );
                }
            } else {
                assert!(actual.is_finite());
            }
            *previous_pitch = result_pitch;
            *previous_blend = octave_up;
            *was_xy = voice.xy_sounding_mask & 1 != 0;
            actual
        }

        let mut engine = audible_engine(0.005);
        engine
            .set_pitch_config(xy_center_config(-150.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut reference = SineOscillator::default();
        reference.reset(engine.sample_rate_hz);
        let mut previous_pitch = 69.0;
        let mut previous_blend = 0.0;
        let mut was_xy = false;
        for _ in 0..64 {
            compare_next_sample(
                &mut engine,
                &mut reference,
                &mut previous_pitch,
                &mut previous_blend,
                &mut was_xy,
            );
        }
        // A sufficiently small X/Y move stays below the trigger and remains
        // sample-for-sample identical to the shared-phase reference.
        let current_x = -150.0;
        let small_target = current_x + 0.001;
        engine
            .set_pitch_config(xy_center_config(current_x, 0.0))
            .unwrap();
        for _ in 0..8 {
            compare_next_sample(
                &mut engine,
                &mut reference,
                &mut previous_pitch,
                &mut previous_blend,
                &mut was_xy,
            );
        }
        let before_small = engine.voices[0].operator_pitches[0].octave_up;
        engine
            .set_pitch_config(xy_center_config(small_target, 0.0))
            .unwrap();
        let expected_small = engine.pitch_config.resolve(69.0).unwrap()[0];
        assert!((expected_small.octave_up - before_small).abs() <= XY_BLEND_XF_THRESHOLD);
        for _ in 0..32 {
            compare_next_sample(
                &mut engine,
                &mut reference,
                &mut previous_pitch,
                &mut previous_blend,
                &mut was_xy,
            );
            assert_eq!(engine.voices[0].xf_remaining[0], 0);
        }

        for x in [-152.0, -148.0, -155.0, -146.0, -156.0] {
            engine.set_pitch_config(xy_center_config(x, 0.0)).unwrap();
            let target = engine.pitch_config.resolve(69.0).unwrap()[0];
            let mut samples = Vec::with_capacity(64);
            for sample_index in 0..64 {
                samples.push(compare_next_sample(
                    &mut engine,
                    &mut reference,
                    &mut previous_pitch,
                    &mut previous_blend,
                    &mut was_xy,
                ));
                let actual = engine.voices[0].operator_pitches[0];
                assert_eq!(actual.result_pitch, target.result_pitch);
                assert_eq!(actual.octave_up, target.octave_up);
                assert_eq!(engine.voices[0].effective_octave_ups[0], target.octave_up);
                assert!(samples[sample_index].is_finite());
            }
            assert!(
                engine.voices[0].xf_remaining[0] == 0,
                "fade must finish within the 64-sample target block"
            );
            let peak = max_second_difference(&samples);
            assert!(
                peak < XY_SPIRE_SECOND_DIFF_BOUND,
                "crossfaded X/Y block second-difference peak {peak}"
            );
            for _ in 0..8 {
                compare_next_sample(
                    &mut engine,
                    &mut reference,
                    &mut previous_pitch,
                    &mut previous_blend,
                    &mut was_xy,
                );
            }
        }
    }

    #[test]
    fn mode_switch_into_and_out_of_xy_does_not_trigger_seam_remap() {
        let mut engine = audible_engine(0.005);
        let mut tune_pitch = OperatorPitchConfig::default();
        tune_pitch.operators[0].tune_pitch = 12.0;
        engine.set_pitch_config(tune_pitch).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..32 {
            engine.next_sample();
        }
        assert_eq!(engine.voices[0].xy_sounding_mask & 1, 0);

        let phase_before_xy = engine.voices[0].phase(0);
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        assert_ne!(engine.voices[0].xy_pitch_pending_mask & 1, 0);
        assert_eq!(engine.voices[0].phase(0), phase_before_xy);
        engine.next_sample();
        let expected_xy_phase =
            (phase_before_xy + pitch_to_frequency(69.0) / engine.sample_rate_hz).fract();
        assert!(
            (engine.voices[0].phase(0) - expected_xy_phase).abs() < 1e-7,
            "first X/Y sample must not remap phase"
        );
        assert_ne!(engine.voices[0].xy_sounding_mask & 1, 0);
        assert!((engine.voices[0].operator_pitches[0].result_pitch - 69.0).abs() < 1e-3);

        let phase_before_tune = engine.voices[0].phase(0);
        engine.set_pitch_config(tune_pitch).unwrap();
        engine.next_sample();
        let expected_tune_phase =
            (phase_before_tune + pitch_to_frequency(81.0) / engine.sample_rate_hz).fract();
        assert!(
            (engine.voices[0].phase(0) - expected_tune_phase).abs() < 1e-7,
            "Tune/Octave sample must not remap phase"
        );
        assert_eq!(engine.voices[0].xy_sounding_mask & 1, 0);
    }

    #[test]
    fn xy_seam_masks_and_phase_reset_on_note_on_steal_and_sample_rate_reset() {
        for sample_rate in [44_100.0, 48_000.0, 8_000.0] {
            let mut engine = SynthEngine::default();
            engine.reset(&AudioConfig::new(sample_rate, 64));
            engine
                .set_envelope_config(constant_envelope_config(0.005))
                .unwrap();
            engine
                .set_pitch_config(xy_center_config(-144.0, 0.0))
                .unwrap();
            engine.handle_event(&note_on(0, 0, 69, 127));
            assert_eq!(engine.voices[0].phase(0), 0.0);
            assert_eq!(engine.voices[0].xy_sounding_mask, 0);
            assert_eq!(engine.voices[0].xy_pitch_pending_mask, 0);
            for _ in 0..32 {
                assert!(engine.next_sample().is_finite());
            }
            engine
                .set_pitch_config(xy_center_config(-146.0, 0.0))
                .unwrap();
            assert_ne!(engine.voices[0].xy_pitch_pending_mask & 1, 0);
            assert!(engine.next_sample().is_finite());
            assert_ne!(engine.voices[0].xy_sounding_mask & 1, 0);
            assert_eq!(engine.voices[0].xy_pitch_pending_mask & 1, 0);
            for _ in 0..64 {
                assert!(engine.next_sample().is_finite());
            }

            engine.reset(&AudioConfig::new(sample_rate, 64));
            assert_eq!(engine.voices[0].xy_sounding_mask, 0);
            assert_eq!(engine.voices[0].xy_pitch_pending_mask, 0);
            assert_eq!(engine.voices[0].xf_remaining, [0; OPERATOR_COUNT]);
            assert_eq!(
                engine.xf_total,
                crossfade_length_samples(sample_rate as f32)
            );
            assert_eq!(engine.voices[0].phase(0), 0.0);
            assert!(engine.voices[0].note.is_none());
        }

        let mut engine = audible_engine(0.005);
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        for note in 48..64 {
            engine.handle_event(&note_on(0, 0, note, 127));
        }
        engine.next_sample();
        assert_ne!(engine.voices[0].xy_sounding_mask & 1, 0);
        engine.handle_event(&note_on(0, 0, 80, 127));
        assert_eq!(engine.voices[0].xy_sounding_mask, 0);
        assert_eq!(engine.voices[0].xy_pitch_pending_mask, 0);
        assert_eq!(engine.voices[0].phase(0), 0.0);
    }

    #[test]
    fn abrupt_xy_blend_fade_preserves_exact_target_state_and_snapshot_origin() {
        let mut engine = audible_engine(0.005);
        engine.reset(&AudioConfig::new(44_100.0, 64));
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..64 {
            engine.next_sample();
        }

        let previous = engine.voices[0].operator_pitches[0];
        let pre_drive = engine.voices[0].generators[0];
        engine
            .set_pitch_config(xy_center_config(-146.1, 0.0))
            .unwrap();
        let target = engine.pitch_config.resolve(69.0).unwrap()[0];
        let delta_pitch = target.result_pitch - previous.result_pitch;
        let delta_blend = target.octave_up - previous.octave_up;
        assert!(delta_blend.abs() > 0.2);
        assert!(delta_pitch.abs() > 6.0 && delta_pitch * delta_blend < 0.0);

        let mut outgoing = pre_drive;
        let old_blend = previous.octave_up;
        let mut main = pre_drive;
        set_generator_pitch(&mut main, pitch_to_frequency(target.result_pitch));
        let turn_delta = (delta_pitch / 12.0).round() as i32;
        assert_ne!(turn_delta, 0);
        main.remap_phase_for_turns(turn_delta);
        for step in 1..=engine.xf_total {
            engine.next_sample();
            let voice = &engine.voices[0];
            assert_eq!(voice.operator_pitches[0].result_pitch, target.result_pitch);
            assert_eq!(voice.operator_pitches[0].octave_up, target.octave_up);
            assert_eq!(voice.effective_octave_ups[0], target.octave_up);
            let y_old = outgoing.next_blended_sample(old_blend);
            let y_new = main.next_blended_sample(target.octave_up);
            let weight = hann_weight(step, engine.xf_total);
            let expected = (1.0 - weight) * y_old + weight * y_new;
            let actual = voice.raw_signals[0];
            assert!(
                (actual - expected).abs() < 1e-6,
                "step {step}: {actual} != {expected}"
            );
            assert_eq!(voice.xf_remaining[0], (engine.xf_total - step) as u8);
        }
        assert_eq!(engine.voices[0].xf_remaining[0], 0);

        // A non-seam abrupt blend move follows the same mechanism, with no
        // phase remap; this independently checks the snapshot-before-drive path.
        let mut non_seam = audible_engine(0.005);
        non_seam
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        non_seam.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..32 {
            non_seam.next_sample();
        }
        let prior = non_seam.voices[0].operator_pitches[0];
        let pre = non_seam.voices[0].generators[0];
        non_seam
            .set_pitch_config(xy_center_config(-144.0, 8.0))
            .unwrap();
        let next = non_seam.pitch_config.resolve(69.0).unwrap()[0];
        let dp = next.result_pitch - prior.result_pitch;
        let db = next.octave_up - prior.octave_up;
        assert!(db.abs() > XY_BLEND_XF_THRESHOLD);
        assert!(
            !(dp.abs() > 6.0 && dp * db < 0.0),
            "expected non-seam move, dp={dp}, db={db}"
        );
        let mut old = pre;
        let mut current = pre;
        set_generator_pitch(&mut current, pitch_to_frequency(next.result_pitch));
        for step in 1..=non_seam.xf_total {
            non_seam.next_sample();
            let y_old = old.next_blended_sample(prior.octave_up);
            let y_new = current.next_blended_sample(next.octave_up);
            let expected = (1.0 - hann_weight(step, non_seam.xf_total)) * y_old
                + hann_weight(step, non_seam.xf_total) * y_new;
            assert!((non_seam.voices[0].raw_signals[0] - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn active_xy_fade_holds_its_countdown_and_cleans_up_on_mode_and_voice_lifecycle() {
        fn advance_main_reference(
            engine: &mut SynthEngine,
            main: &mut Generator,
            previous_pitch: &mut f32,
            previous_blend: &mut f32,
        ) -> (f32, f32) {
            engine.next_sample();
            let voice = &engine.voices[0];
            let pitch = voice.operator_pitches[0].result_pitch;
            let blend = voice.effective_octave_ups[0];
            set_generator_pitch(main, pitch_to_frequency(pitch));
            let delta_pitch = pitch - *previous_pitch;
            let delta_blend = blend - *previous_blend;
            if delta_pitch.abs() > 6.0 && delta_pitch * delta_blend < 0.0 {
                let turns = (delta_pitch / 12.0).round() as i32;
                if turns != 0 {
                    main.remap_phase_for_turns(turns);
                }
            }
            let expected_main = main.next_blended_sample(blend);
            *previous_pitch = pitch;
            *previous_blend = blend;
            (voice.raw_signals[0], expected_main)
        }

        let mut engine = audible_engine(0.005);
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        for _ in 0..48 {
            engine.next_sample();
        }

        let mut previous_pitch = engine.voices[0].operator_pitches[0].result_pitch;
        let mut previous_blend = engine.voices[0].operator_pitches[0].octave_up;
        let mut main = engine.voices[0].generators[0];
        engine
            .set_pitch_config(xy_center_config(-130.0, 40.0))
            .unwrap();
        advance_main_reference(
            &mut engine,
            &mut main,
            &mut previous_pitch,
            &mut previous_blend,
        );
        for _ in 0..5 {
            advance_main_reference(
                &mut engine,
                &mut main,
                &mut previous_pitch,
                &mut previous_blend,
            );
        }
        let remaining = engine.voices[0].xf_remaining[0];
        assert!(remaining > 0);
        let held_old_blend = engine.voices[0].xf_old_b[0];
        let held_outgoing_phase = engine.voices[0].xf_outgoing[0].phase();
        engine
            .set_pitch_config(xy_center_config(-114.0, -35.0))
            .unwrap();
        let target = engine.pitch_config.resolve(69.0).unwrap()[0];
        advance_main_reference(
            &mut engine,
            &mut main,
            &mut previous_pitch,
            &mut previous_blend,
        );
        assert_eq!(engine.voices[0].xf_remaining[0], remaining - 1);
        assert_eq!(engine.voices[0].xf_old_b[0], held_old_blend);
        assert_ne!(
            engine.voices[0].xf_outgoing[0].phase(),
            held_outgoing_phase,
            "outgoing oscillator advances through the held fade"
        );
        assert_eq!(
            engine.voices[0].operator_pitches[0].result_pitch,
            target.result_pitch
        );
        while engine.voices[0].xf_remaining[0] > 0 {
            let (actual, expected_main) = advance_main_reference(
                &mut engine,
                &mut main,
                &mut previous_pitch,
                &mut previous_blend,
            );
            assert!(actual.is_finite());
            if engine.voices[0].xf_remaining[0] == 0 {
                assert!((actual - expected_main).abs() < 1e-6);
                assert_eq!(
                    engine.voices[0].phase(0),
                    main.phase(),
                    "the uninterrupted main phase must survive the fade"
                );
            }
        }

        // A mode exit cancels the tail before emitting the Tune/Octave sample.
        engine
            .set_pitch_config(OperatorPitchConfig::default())
            .unwrap();
        let tune = engine.pitch_config.resolve(69.0).unwrap()[0];
        let mut tune_reference = engine.voices[0].generators[0];
        set_generator_pitch(&mut tune_reference, pitch_to_frequency(tune.result_pitch));
        let expected = tune_reference.next_blended_sample(engine.octave_ups[0]);
        engine.next_sample();
        assert_eq!(engine.voices[0].xf_remaining[0], 0);
        assert_eq!(engine.voices[0].raw_signals[0], expected);

        // Entering X/Y from Tune/Octave is not a sounding-to-sounding fade.
        engine
            .set_pitch_config(xy_center_config(-146.1, 0.0))
            .unwrap();
        engine.next_sample();
        assert_eq!(engine.voices[0].xf_remaining[0], 0);

        // Retriggering an occupied voice resets fade state on start.
        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.next_sample();
        engine
            .set_pitch_config(xy_center_config(-146.1, 0.0))
            .unwrap();
        engine.next_sample();
        assert!(engine.voices[0].xf_remaining[0] > 0);
        let retrigger_pitch = engine.pitch_config.resolve(60.0).unwrap();
        engine.voices[0].start(
            Note {
                group: 0,
                channel: 0,
                pitch: 60,
            },
            127,
            engine.sample_rate_hz,
            retrigger_pitch,
            engine.octave_ups,
        );
        assert_eq!(engine.voices[0].xf_remaining, [0; OPERATOR_COUNT]);
        assert!(
            engine.voices[0]
                .next_sample(&VoiceSettings {
                    fade_step: engine.fade_step,
                    sample_rate_hz: engine.sample_rate_hz,
                    modulator_amplitudes: engine.modulator_amplitudes,
                    octave_ups: engine.octave_ups,
                    routing_matrix: &engine.routing_matrix,
                    envelope_config: &engine.envelope_config,
                    used_envelopes: engine.used_envelopes,
                    pitch_config: &engine.pitch_config,
                    reference_order: &engine.reference_order,
                    has_tune_assignments: engine.has_tune_assignments || engine.has_tune_routes,
                    xf_total: engine.xf_total,
                })
                .is_finite()
        );

        engine
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        engine.next_sample();
        engine
            .set_pitch_config(xy_center_config(-146.1, 0.0))
            .unwrap();
        engine.next_sample();
        assert!(engine.voices[0].xf_remaining[0] > 0);
        engine.reset(&AudioConfig::new(96_000.0, 64));
        assert_eq!(engine.xf_total, 70);
        assert_eq!(engine.voices[0].xf_remaining, [0; OPERATOR_COUNT]);

        let mut retiring = Voice {
            note: Some(Note {
                group: 0,
                channel: 0,
                pitch: 60,
            }),
            xf_remaining: [7; OPERATOR_COUNT],
            ..Voice::default()
        };
        retiring.retire_if_finished(&[false; ENVELOPE_COUNT]);
        assert!(retiring.note.is_none());
        assert_eq!(retiring.xf_remaining, [0; OPERATOR_COUNT]);

        let mut stealing = audible_engine(0.005);
        stealing
            .set_pitch_config(xy_center_config(-144.0, 0.0))
            .unwrap();
        for pitch in 48..48 + VOICE_CAPACITY as u8 {
            stealing.handle_event(&note_on(0, 0, pitch, 127));
        }
        stealing.next_sample();
        let stolen_index = stealing.order[0];
        stealing
            .set_pitch_config(xy_center_config(-146.1, 0.0))
            .unwrap();
        stealing.next_sample();
        assert!(stealing.voices[stolen_index].xf_remaining[0] > 0);
        stealing.handle_event(&note_on(0, 0, 80, 127));
        assert_eq!(stealing.last_started_voice, Some(stolen_index));
        assert_eq!(
            stealing.voices[stolen_index].xf_remaining,
            [0; OPERATOR_COUNT]
        );
        assert!(stealing.next_sample().is_finite());
    }
}

#[cfg(test)]
mod size_budget_tests {
    use super::{SynthEngine, Voice};

    // Increment 15 adds whole-generator snapshots and a bounded fade countdown;
    // budgets leave modest room while preserving the 16-voice memory bound.
    const VOICE_SIZE_BUDGET_BYTES: usize = 512;
    const SYNTH_ENGINE_SIZE_BUDGET_BYTES: usize = 9_984;
    // Measured on x86_64 MSVC (Jan 2027): Voice = 484 B, SynthEngine = 9,232 B (debug).
    const BASELINE_VOICE_SIZE_BYTES: usize = 484;
    #[cfg(debug_assertions)]
    const BASELINE_SYNTH_ENGINE_SIZE_BYTES: usize = 9_232;
    #[cfg(not(debug_assertions))]
    const BASELINE_SYNTH_ENGINE_SIZE_BYTES: usize = 9_208;

    #[test]
    fn voice_and_engine_struct_sizes_do_not_grow() {
        assert_eq!(std::mem::size_of::<Voice>(), BASELINE_VOICE_SIZE_BYTES);
        assert_eq!(
            std::mem::size_of::<SynthEngine>(),
            BASELINE_SYNTH_ENGINE_SIZE_BYTES
        );
    }

    #[test]
    fn voice_and_engine_struct_sizes_stay_within_budget() {
        let voice_size = std::mem::size_of::<Voice>();
        let engine_size = std::mem::size_of::<SynthEngine>();
        assert!(
            voice_size <= VOICE_SIZE_BUDGET_BYTES,
            "Voice size {voice_size} B exceeds {VOICE_SIZE_BUDGET_BYTES} B budget"
        );
        assert!(
            engine_size <= SYNTH_ENGINE_SIZE_BUDGET_BYTES,
            "SynthEngine size {engine_size} B exceeds {SYNTH_ENGINE_SIZE_BUDGET_BYTES} B budget"
        );
    }
}
