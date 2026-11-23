use truce::prelude::{AudioConfig, EventBody};

use crate::dsp::{
    envelope::{EnvParamError, EnvelopeState},
    envelope_config::{ENVELOPE_COUNT, EnvelopeConfig},
    lfo::{LfoParamError, LfoState},
    lfo_config::{LFO_COUNT, LfoConfig},
    operator_pitch::{OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchState, PitchConfigError},
    operator_routing::{
        MAX_MODULATOR_AMPLITUDE, MIN_MODULATOR_AMPLITUDE, OperatorRoutingError,
        OperatorRoutingMatrix, modulator_signal,
    },
    operator_signal::{carrier_signal, shape_signal, sum_carriers},
    oscillator::SineOscillator,
    pitch::pitch_to_frequency,
};
use crate::visualization::{PitchSnapshot, PitchSnapshotFrame};

const NOTE_FADE_SECONDS: f32 = 0.005;
const VOICE_CAPACITY: usize = 16;
const DEFAULT_CARRIER_AMPLITUDES: [f32; OPERATOR_COUNT] = [1.0, 0.0, 0.0, 0.0];
const DEFAULT_OCTAVE_UPS: [f32; OPERATOR_COUNT] = [0.0; OPERATOR_COUNT];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Note {
    group: u8,
    channel: u8,
    pitch: u8,
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    oscillators: [SineOscillator; OPERATOR_COUNT],
    operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
    previous_modulator_signals: [f32; OPERATOR_COUNT],
    note: Option<Note>,
    held: bool,
    velocity_gain: f32,
    // Fade-in applied only when a sounding voice is stolen.
    fade_gain: f32,
    envelopes: [EnvelopeState; ENVELOPE_COUNT],
    lfos: [LfoState; LFO_COUNT],
}

struct VoiceSettings<'a> {
    fade_step: f32,
    sample_rate_hz: f32,
    carrier_amplitudes: [f32; OPERATOR_COUNT],
    modulator_amplitudes: [f32; OPERATOR_COUNT],
    octave_ups: [f32; OPERATOR_COUNT],
    routing_matrix: &'a OperatorRoutingMatrix,
    envelope_config: &'a EnvelopeConfig,
    lfo_config: &'a LfoConfig,
}

impl Voice {
    fn start(
        &mut self,
        note: Note,
        velocity: u8,
        sample_rate_hz: f32,
        operator_pitches: [OperatorPitchState; OPERATOR_COUNT],
    ) {
        for oscillator in &mut self.oscillators {
            oscillator.reset(sample_rate_hz);
        }
        self.previous_modulator_signals = [0.0; OPERATOR_COUNT];
        self.set_operator_pitches(operator_pitches);
        self.fade_gain = if self.note.is_some() { 0.0 } else { 1.0 };
        self.note = Some(note);
        self.held = true;
        self.velocity_gain = f32::from(velocity) / 127.0;
        for envelope in &mut self.envelopes {
            envelope.note_on();
        }
        for lfo in &mut self.lfos {
            lfo.reset();
        }
    }

    fn set_operator_pitches(&mut self, mut operator_pitches: [OperatorPitchState; OPERATOR_COUNT]) {
        for (oscillator, pitch) in self.oscillators.iter_mut().zip(operator_pitches.iter_mut()) {
            oscillator.set_frequency(pitch.frequency_hz);
            pitch.frequency_hz = oscillator.frequency_hz();
        }
        self.operator_pitches = operator_pitches;
    }

    fn release(&mut self, config: &EnvelopeConfig) {
        self.held = false;
        for envelope in &mut self.envelopes {
            envelope.note_off();
        }
        self.retire_if_finished(config);
    }

    // A released voice ends once every envelope an operator currently uses has finished.
    fn retire_if_finished(&mut self, config: &EnvelopeConfig) {
        if self.held {
            return;
        }
        let finished = (0..ENVELOPE_COUNT)
            .all(|index| !config.uses_envelope(index) || self.envelopes[index].is_released());
        if finished {
            self.note = None;
            self.previous_modulator_signals = [0.0; OPERATOR_COUNT];
        }
    }

    fn next_sample(&mut self, settings: &VoiceSettings<'_>) -> f32 {
        if self.note.is_none() {
            return 0.0;
        }
        self.fade_gain = (self.fade_gain + settings.fade_step).min(1.0);

        let mut lfo_outputs = [1.0; LFO_COUNT];
        for (index, output) in lfo_outputs.iter_mut().enumerate() {
            *output = self.lfos[index]
                .next_sample(&settings.lfo_config.params[index], settings.sample_rate_hz);
        }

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
        let mut carrier_signals = [0.0; OPERATOR_COUNT];
        let previous_modulator_signals = self.previous_modulator_signals;
        let mut current_modulator_signals = [0.0; OPERATOR_COUNT];
        for (index, oscillator) in self.oscillators.iter_mut().enumerate() {
            let result_pitch = self.operator_pitches[index].base_pitch
                + settings
                    .routing_matrix
                    .pitch_modulation(&previous_modulator_signals, index);
            self.operator_pitches[index].result_pitch = result_pitch;
            let frequency_hz = pitch_to_frequency(result_pitch);
            oscillator.set_frequency(frequency_hz);
            self.operator_pitches[index].frequency_hz = oscillator.frequency_hz();
            let raw_signal = oscillator.next_sample(settings.octave_ups[index]);
            let amplitude = settings
                .envelope_config
                .operator_amplitude(index, envelope_outputs)
                + settings.lfo_config.operator_amplitude(index, lfo_outputs);
            let base_signal = shape_signal(raw_signal, amplitude);
            carrier_signals[index] =
                carrier_signal(base_signal, settings.carrier_amplitudes[index]);
            current_modulator_signals[index] =
                modulator_signal(base_signal, settings.modulator_amplitudes[index]);
        }
        self.previous_modulator_signals = current_modulator_signals;
        let sample = sum_carriers(&carrier_signals) * self.velocity_gain * self.fade_gain;
        self.retire_if_finished(settings.envelope_config);
        sample
    }
}

#[derive(Debug)]
pub struct SynthEngine {
    voices: [Voice; VOICE_CAPACITY],
    pitch_config: OperatorPitchConfig,
    envelope_config: EnvelopeConfig,
    lfo_config: LfoConfig,
    carrier_amplitudes: [f32; OPERATOR_COUNT],
    modulator_amplitudes: [f32; OPERATOR_COUNT],
    octave_ups: [f32; OPERATOR_COUNT],
    routing_matrix: OperatorRoutingMatrix,
    // Voice indices in allocation order, oldest first.
    order: [usize; VOICE_CAPACITY],
    last_started_voice: Option<usize>,
    note_generation: u64,
    sample_rate_hz: f32,
    fade_step: f32,
}

impl Default for SynthEngine {
    fn default() -> Self {
        Self {
            voices: [Voice::default(); VOICE_CAPACITY],
            pitch_config: OperatorPitchConfig::default(),
            envelope_config: EnvelopeConfig::default(),
            lfo_config: LfoConfig::default(),
            carrier_amplitudes: DEFAULT_CARRIER_AMPLITUDES,
            modulator_amplitudes: [0.0; OPERATOR_COUNT],
            octave_ups: DEFAULT_OCTAVE_UPS,
            routing_matrix: OperatorRoutingMatrix::default(),
            order: std::array::from_fn(|index| index),
            last_started_voice: None,
            note_generation: 0,
            sample_rate_hz: 44_100.0,
            fade_step: 1.0 / (44_100.0 * NOTE_FADE_SECONDS),
        }
    }
}

impl SynthEngine {
    pub(crate) fn publish_pitch_snapshot(&self, snapshot: &PitchSnapshot) {
        let mut frame = PitchSnapshotFrame {
            octave_ups: self.octave_ups,
            displayed_voice: self.last_started_voice,
            note_generation: self.note_generation,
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
            for (operator, pitch) in self.voices[index].operator_pitches.iter().enumerate() {
                frame.result_pitches[index][operator] = pitch.result_pitch;
            }
        }
        snapshot.publish(&frame);
    }

    pub fn reset(&mut self, config: &AudioConfig) {
        self.sample_rate_hz = (config.sample_rate as f32).max(1.0);
        self.voices = [Voice::default(); VOICE_CAPACITY];
        self.pitch_config = OperatorPitchConfig::default();
        self.envelope_config = EnvelopeConfig::default();
        self.lfo_config = LfoConfig::default();
        self.carrier_amplitudes = DEFAULT_CARRIER_AMPLITUDES;
        self.modulator_amplitudes = [0.0; OPERATOR_COUNT];
        self.octave_ups = DEFAULT_OCTAVE_UPS;
        self.routing_matrix = OperatorRoutingMatrix::default();
        self.order = std::array::from_fn(|index| index);
        self.last_started_voice = None;
        self.note_generation = 0;
        self.fade_step = 1.0 / (self.sample_rate_hz * NOTE_FADE_SECONDS);
    }

    pub fn handle_event(&mut self, event: &EventBody) {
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
                    self.voices[index].start(note, velocity, self.sample_rate_hz, operator_pitches);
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
                if let Some(index) =
                    self.order.iter().copied().find(|&index| {
                        self.voices[index].held && self.voices[index].note == Some(note)
                    })
                {
                    self.voices[index].release(&self.envelope_config);
                }
            }
            _ => {}
        }
    }

    pub fn next_sample(&mut self) -> f32 {
        let settings = VoiceSettings {
            fade_step: self.fade_step,
            sample_rate_hz: self.sample_rate_hz,
            carrier_amplitudes: self.carrier_amplitudes,
            modulator_amplitudes: self.modulator_amplitudes,
            octave_ups: self.octave_ups,
            routing_matrix: &self.routing_matrix,
            envelope_config: &self.envelope_config,
            lfo_config: &self.lfo_config,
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
        self.envelope_config = config;
        Ok(())
    }

    /// Replaces LFO controls at a block boundary without resetting playing voices.
    pub fn set_lfo_config(&mut self, config: LfoConfig) -> Result<(), LfoParamError> {
        config.validate()?;
        self.lfo_config = config;
        Ok(())
    }

    pub fn set_carrier_amplitudes(
        &mut self,
        carrier_amplitudes: [f32; OPERATOR_COUNT],
    ) -> Result<(), CarrierAmplitudeError> {
        for (operator, amplitude) in carrier_amplitudes.iter().copied().enumerate() {
            if !amplitude.is_finite() {
                return Err(CarrierAmplitudeError::NonFinite { operator });
            }
            if !(0.0..=1.0).contains(&amplitude) {
                return Err(CarrierAmplitudeError::OutOfRange { operator });
            }
        }

        self.carrier_amplitudes = carrier_amplitudes;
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
        self.routing_matrix = routing_matrix;
        Ok(())
    }

    pub fn set_pitch_config(
        &mut self,
        pitch_config: OperatorPitchConfig,
    ) -> Result<(), PitchConfigError> {
        if pitch_config == self.pitch_config {
            return Ok(());
        }

        pitch_config.validate()?;
        for midi_pitch in u8::MIN..=u8::MAX {
            pitch_config.resolve(f32::from(midi_pitch))?;
        }

        let mut resolved_pitches = [None; VOICE_CAPACITY];
        for (index, voice) in self.voices.iter().enumerate() {
            if let Some(note) = voice.note {
                resolved_pitches[index] = Some(pitch_config.resolve(f32::from(note.pitch))?);
            }
        }

        self.pitch_config = pitch_config;
        for (voice, operator_pitches) in self.voices.iter_mut().zip(resolved_pitches) {
            if let Some(operator_pitches) = operator_pitches {
                voice.set_operator_pitches(operator_pitches);
            }
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarrierAmplitudeError {
    NonFinite { operator: usize },
    OutOfRange { operator: usize },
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
        AudioConfig, CarrierAmplitudeError, EnvelopeConfig, EventBody, LfoConfig,
        ModulatorAmplitudeError, Note, OPERATOR_COUNT, OctaveUpError, OperatorPitchConfig,
        OperatorRoutingError, OperatorRoutingMatrix, PitchConfigError, SynthEngine, VOICE_CAPACITY,
    };
    use crate::dsp::envelope::EnvParam;
    use crate::dsp::lfo::{LfoParam, LfoParamError, LfoState};
    use crate::dsp::operator_pitch::PitchReference;
    use crate::dsp::oscillator::SineOscillator;
    use crate::dsp::pitch::pitch_to_frequency;
    use crate::visualization::{PitchSnapshot, PitchSnapshotFrame};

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
        EnvelopeConfig {
            params: [param; 2],
            assignments: [[1.0, 0.0]; 4],
        }
    }

    fn audible_engine(release_s: f32) -> SynthEngine {
        let mut engine = SynthEngine::default();
        engine
            .set_envelope_config(constant_envelope_config(release_s))
            .unwrap();
        engine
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
        assert_eq!(engine.voices[3].oscillators[0].phase(), 0.0);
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
        let mut engine = audible_engine(0.005);
        engine.set_pitch_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));
        engine.handle_event(&note_on(0, 0, 72, 127));

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 62.5);
        assert_eq!(engine.voices[1].operator_pitches[0].base_pitch, 74.5);
        assert_eq!(engine.voices[0].operator_pitches[1].base_pitch, 58.75);
        assert_eq!(engine.voices[1].operator_pitches[1].base_pitch, 58.75);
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
    fn pitch_snapshots_follow_modulation_voice_lifecycle_and_reset() {
        let mut engine = audible_engine(0.001);
        engine
            .set_modulator_amplitudes([12.0, 0.0, 0.0, 0.0])
            .unwrap();
        let mut routes = OperatorRoutingMatrix::default();
        routes.routes[0][0] = 0.5;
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
            std::array::from_fn(|index| engine.voices[0].oscillators[index].phase());
        let history = engine.voices[0].previous_modulator_signals;

        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Constant60;
        config.operators[0].tune_pitch = 4.0;
        engine.set_pitch_config(config).unwrap();
        engine
            .set_carrier_amplitudes([0.75, 0.5, 0.25, 1.0])
            .unwrap();

        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 64.0);
        assert_eq!(
            std::array::from_fn(|index| engine.voices[0].oscillators[index].phase()),
            phases
        );
        assert_eq!(engine.voices[0].previous_modulator_signals, history);
        assert_eq!(engine.carrier_amplitudes, [0.75, 0.5, 0.25, 1.0]);
    }

    #[test]
    fn routing_uses_source_destination_orientation_and_sums_incoming_signals() {
        let mut engine = audible_engine(0.005);
        engine.handle_event(&note_on(0, 0, 69, 127));
        let mut routing = OperatorRoutingMatrix::default();
        routing.routes[0][1] = 0.5;
        routing.routes[0][2] = 0.5;
        routing.routes[1][2] = 0.25;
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
        routing.routes[0][1] = 0.5;
        engine.set_routing_matrix(routing).unwrap();
        engine
            .set_modulator_amplitudes([0.0, 12.0, -64.0, 64.0])
            .unwrap();
        let previous_routing = engine.routing_matrix;
        let previous_amplitudes = engine.modulator_amplitudes;

        routing.routes[3][2] = f32::INFINITY;
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::NonFinite {
                source: 3,
                destination: 2
            })
        );
        routing.routes[3][2] = 1.01;
        assert_eq!(
            engine.set_routing_matrix(routing),
            Err(OperatorRoutingError::OutOfRange {
                source: 3,
                destination: 2
            })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, f32::NAN, 0.0, 0.0]),
            Err(ModulatorAmplitudeError::NonFinite { operator: 1 })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, 0.0, -64.01, 0.0]),
            Err(ModulatorAmplitudeError::OutOfRange { operator: 2 })
        );
        assert_eq!(
            engine.set_modulator_amplitudes([0.0, 0.0, 0.0, 64.01]),
            Err(ModulatorAmplitudeError::OutOfRange { operator: 3 })
        );

        assert_eq!(engine.routing_matrix, previous_routing);
        assert_eq!(engine.modulator_amplitudes, previous_amplitudes);
        assert_eq!(engine.next_sample(), 0.0);
        assert!(engine.next_sample() > 0.0);
    }

    #[test]
    fn self_feedback_and_cycles_use_exactly_one_sample_of_history() {
        let mut engine = audible_engine(0.005);
        let mut envelopes = constant_envelope_config(0.005);
        envelopes.assignments[1][0] = 1.0;
        engine.set_envelope_config(envelopes).unwrap();
        engine
            .set_modulator_amplitudes([12.0, 12.0, 0.0, 0.0])
            .unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.routes[0][0] = 1.0;
        routing.routes[0][1] = 1.0;
        routing.routes[1][0] = 1.0;
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 69.0);
        engine.next_sample();
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 69.0);
        engine.next_sample();

        let previous_signal = 12.0 * (std::f32::consts::TAU * 440.0 / engine.sample_rate_hz).sin();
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
    fn operator_references_use_base_pitch_not_modulated_pitch() {
        let mut engine = audible_engine(0.005);
        let mut pitch_config = OperatorPitchConfig::default();
        pitch_config.operators[0].reference = PitchReference::Operator(1);
        engine.set_pitch_config(pitch_config).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.routes[2][1] = 1.0;
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.voices[0].previous_modulator_signals[2] = 6.0;

        engine.next_sample();

        assert_eq!(engine.voices[0].operator_pitches[1].result_pitch, 75.0);
        assert_eq!(engine.voices[0].operator_pitches[0].base_pitch, 69.0);
        assert_eq!(engine.voices[0].operator_pitches[0].result_pitch, 69.0);
    }

    #[test]
    fn modulation_history_is_per_voice_and_preserved_until_retirement() {
        let mut engine = audible_engine(0.005);
        engine.set_modulator_amplitudes([1.0; 4]).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.routes[0][0] = 1.0;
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
        engine.set_modulator_amplitudes([2.0; 4]).unwrap();
        routing.routes[0][0] = 0.5;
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
        let phase_before = engine.voices[0].oscillators[0].phase();

        engine.set_octave_ups([0.25, 0.5, 0.75, 1.0]).unwrap();
        assert_eq!(engine.octave_ups, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(engine.voices[0].oscillators[0].phase(), phase_before);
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
        engine.set_carrier_amplitudes([1.0, 1.0, 0.0, 0.0]).unwrap();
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
        assert_ne!(engine.voices[0].oscillators[0].phase(), 0.0);
        assert_eq!(engine.voices[1].oscillators[0].phase(), 0.0);
    }

    #[test]
    fn modulation_changes_frequency_without_restarting_the_shared_phase() {
        let mut engine = audible_engine(0.005);
        engine
            .set_modulator_amplitudes([12.0, 0.0, 0.0, 0.0])
            .unwrap();
        engine.set_octave_ups([0.5, 0.0, 0.0, 0.0]).unwrap();
        let mut routing = OperatorRoutingMatrix::default();
        routing.routes[0][0] = 1.0;
        engine.set_routing_matrix(routing).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));
        engine.next_sample();
        engine.next_sample();

        let lower_phase = std::f32::consts::TAU * 440.0 / engine.sample_rate_hz;
        let blended_modulator = 12.0 * (0.5 * (lower_phase.sin() + (2.0 * lower_phase).sin()));
        assert!((engine.voices[0].previous_modulator_signals[0] - blended_modulator).abs() < 1e-5);
        let phase_before_pitch_change = engine.voices[0].oscillators[0].phase();
        engine.next_sample();

        let result_pitch = 69.0 + blended_modulator;
        let modulated_frequency = pitch_to_frequency(result_pitch);
        assert!((engine.voices[0].operator_pitches[0].result_pitch - result_pitch).abs() < 1e-6);
        assert!(
            (engine.voices[0].oscillators[0].phase()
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
        engine.set_carrier_amplitudes([1.0, 1.0, 0.0, 0.0]).unwrap();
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
    fn carrier_amplitudes_are_bounded_and_invalid_updates_are_rejected() {
        let mut engine = SynthEngine::default();
        let original = engine.carrier_amplitudes;

        assert_eq!(
            engine.set_carrier_amplitudes([1.0, 0.5, -0.1, 0.0]),
            Err(CarrierAmplitudeError::OutOfRange { operator: 2 })
        );
        assert_eq!(engine.carrier_amplitudes, original);
        assert_eq!(
            engine.set_carrier_amplitudes([1.0, f32::NAN, 0.0, 0.0]),
            Err(CarrierAmplitudeError::NonFinite { operator: 1 })
        );
        assert_eq!(engine.carrier_amplitudes, original);

        engine
            .set_carrier_amplitudes([0.0, 0.25, 0.5, 1.0])
            .unwrap();
        assert_eq!(engine.carrier_amplitudes, [0.0, 0.25, 0.5, 1.0]);
    }

    #[test]
    fn unassigned_default_operator_has_zero_amplitude() {
        let mut engine = SynthEngine::default();
        engine.handle_event(&note_on(0, 0, 69, 127));

        assert!((0..512).all(|_| engine.next_sample() == 0.0));
        assert_eq!(engine.voices[0].operator_pitches[0].frequency_hz, 440.0);
        engine.handle_event(&note_off(0, 0, 69));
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
        config.assignments = assignments;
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
        engine.set_carrier_amplitudes([1.0, 1.0, 1.0, 0.0]).unwrap();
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

        config.assignments[0] = [1.0, 0.0];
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
        let mut invalid = EnvelopeConfig::default();
        invalid.assignments[0][0] = 1.1;

        assert!(engine.set_envelope_config(invalid).is_err());
        assert_eq!(engine.envelope_config, previous);
    }

    #[test]
    fn lfos_are_independent_per_voice_and_continue_during_release() {
        let mut engine = audible_engine(0.25);
        engine.reset(&AudioConfig::new(4.0, 64));
        engine
            .set_envelope_config(constant_envelope_config(0.25))
            .unwrap();
        let mut config = LfoConfig::default();
        config.params[0] = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        config.params[1] = LfoParam {
            rate_hz: 0.5,
            depth: 1.0,
        };
        engine.set_lfo_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 60, 127));

        let mut expected_voice_0_lfos = [LfoState::default(); 2];
        engine.next_sample();
        for (lfo, param) in expected_voice_0_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        assert_eq!(engine.voices[0].lfos, expected_voice_0_lfos);
        engine.next_sample();
        for (lfo, param) in expected_voice_0_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        assert_eq!(engine.voices[0].lfos, expected_voice_0_lfos);

        engine.handle_event(&note_on(0, 0, 67, 127));
        engine.next_sample();
        for (lfo, param) in expected_voice_0_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        let mut expected_voice_1_lfos = [LfoState::default(); 2];
        for (lfo, param) in expected_voice_1_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        assert_eq!(engine.voices[0].lfos, expected_voice_0_lfos);
        assert_eq!(engine.voices[1].lfos, expected_voice_1_lfos);

        engine.handle_event(&note_off(0, 0, 67));
        engine.next_sample();
        for (lfo, param) in expected_voice_0_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        for (lfo, param) in expected_voice_1_lfos.iter_mut().zip(config.params) {
            lfo.next_sample(&param, 4.0);
        }
        assert_eq!(engine.voices[0].lfos, expected_voice_0_lfos);
        assert_eq!(engine.voices[1].lfos, expected_voice_1_lfos);
        assert!(engine.voices[1].note.is_none());
    }

    #[test]
    fn voice_stealing_restarts_lfo_phase() {
        let mut engine = SynthEngine::default();
        engine.reset(&AudioConfig::new(4.0, 64));
        let mut config = LfoConfig::default();
        config.params[0] = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        engine.set_lfo_config(config).unwrap();

        for note in 0..VOICE_CAPACITY as u8 {
            engine.handle_event(&note_on(0, 0, note, 127));
        }
        engine.next_sample();
        engine.next_sample();
        assert_ne!(engine.voices[0].lfos, [LfoState::default(); 2]);

        engine.handle_event(&note_on(0, 0, 100, 127));
        assert_eq!(engine.voices[0].note.unwrap().pitch, 100);
        assert_eq!(engine.voices[0].lfos, [LfoState::default(); 2]);
    }

    #[test]
    fn invalid_lfo_configuration_preserves_the_previous_one() {
        let mut engine = SynthEngine::default();
        let mut config = LfoConfig::default();
        config.params[0].depth = 0.75;
        engine.set_lfo_config(config).unwrap();

        let mut invalid = config;
        invalid.assignments[0][0] = f32::NAN;
        assert_eq!(
            engine.set_lfo_config(invalid),
            Err(LfoParamError::NonFinite {
                param: "assignment"
            })
        );
        assert_eq!(engine.lfo_config, config);
    }

    #[test]
    fn assigned_lfo_outputs_add_to_envelope_sums_and_are_reused_per_sample() {
        let mut engine = SynthEngine::default();
        engine.reset(&AudioConfig::new(4.0, 64));
        engine
            .set_carrier_amplitudes([0.5, 0.25, 0.0, 0.0])
            .unwrap();
        let mut envelopes = envelope_config([[1.0, 1.0], [1.0, 0.0], [0.0; 2], [0.0; 2]]);
        envelopes.params[0].sustain = 0.5;
        envelopes.params[1].sustain = 0.25;
        engine.set_envelope_config(envelopes).unwrap();

        let mut lfos = LfoConfig::default();
        lfos.params = [
            LfoParam {
                rate_hz: 1.0,
                depth: 1.0,
            },
            LfoParam {
                rate_hz: 1.0,
                depth: 1.0,
            },
        ];
        lfos.set_assignment(0, 0, 0.5).unwrap();
        lfos.set_assignment(0, 1, 0.5).unwrap();
        lfos.set_assignment(1, 0, -0.5).unwrap();
        engine.set_lfo_config(lfos).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        let mut expected_lfos = [LfoState::default(); 2];
        assert_eq!(engine.next_sample(), 0.0);
        for (lfo, param) in expected_lfos.iter_mut().zip(lfos.params) {
            lfo.next_sample(&param, 4.0);
        }
        for (lfo, param) in expected_lfos.iter_mut().zip(lfos.params) {
            assert_eq!(lfo.next_sample(&param, 4.0), 0.5);
        }
        let mut expected_oscillator = SineOscillator::default();
        expected_oscillator.reset(4.0);
        expected_oscillator.set_frequency(440.0);
        expected_oscillator.next_sample(0.0);
        let raw_signal = expected_oscillator.next_sample(0.0);
        let expected = raw_signal * ((0.75 + 0.5) * 0.5 + (0.5 - 0.25) * 0.25);
        assert!((engine.next_sample() - expected).abs() < 1e-5);
        assert_eq!(engine.voices[0].lfos, expected_lfos);
    }

    #[test]
    fn changing_lfo_assignment_uses_existing_source_phase() {
        let mut engine = SynthEngine::default();
        engine.reset(&AudioConfig::new(4.0, 64));
        engine
            .set_envelope_config(constant_envelope_config(1.0))
            .unwrap();
        let mut config = LfoConfig::default();
        config.params[0] = LfoParam {
            rate_hz: 1.0,
            depth: 1.0,
        };
        config.params[1] = LfoParam {
            rate_hz: 0.5,
            depth: 1.0,
        };
        config.set_assignment(0, 0, 1.0).unwrap();
        engine.set_lfo_config(config).unwrap();
        engine.handle_event(&note_on(0, 0, 69, 127));

        let mut expected_lfos = [LfoState::default(); 2];
        for _ in 0..2 {
            engine.next_sample();
            for (lfo, param) in expected_lfos.iter_mut().zip(config.params) {
                lfo.next_sample(&param, 4.0);
            }
        }

        config.set_assignment(0, 0, 0.0).unwrap();
        config.set_assignment(0, 1, 0.75).unwrap();
        engine.set_lfo_config(config).unwrap();

        let mut expected_oscillator = SineOscillator::default();
        expected_oscillator.reset(4.0);
        expected_oscillator.set_frequency(440.0);
        expected_oscillator.next_sample(0.0);
        expected_oscillator.next_sample(0.0);
        let raw_signal = expected_oscillator.next_sample(0.0);
        let expected_gain = expected_lfos[1].next_sample(&config.params[1], 4.0) * 0.75;
        expected_lfos[0].next_sample(&config.params[0], 4.0);

        assert!((engine.next_sample() - raw_signal * (1.0 + expected_gain)).abs() < 1e-5);
        assert_eq!(engine.voices[0].lfos, expected_lfos);
    }

    #[test]
    fn envelope_shaped_output_stays_finite_across_sample_rates() {
        for sample_rate in [8_000.0, 44_100.0, 96_000.0] {
            let mut engine = SynthEngine::default();
            engine.reset(&AudioConfig::new(sample_rate, 64));
            engine.set_carrier_amplitudes([1.0, 1.0, 1.0, 1.0]).unwrap();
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
}
