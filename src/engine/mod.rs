use truce::prelude::{AudioConfig, EventBody};

use crate::dsp::{
    operator_pitch::{OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchState, PitchConfigError},
    operator_signal::{carrier_signal, shape_signal, sum_carriers},
    oscillator::SineOscillator,
};

const NOTE_FADE_SECONDS: f32 = 0.005;
const VOICE_CAPACITY: usize = 16;
const DEFAULT_CARRIER_AMPLITUDES: [f32; OPERATOR_COUNT] = [1.0, 0.0, 0.0, 0.0];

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
    note: Option<Note>,
    held: bool,
    amplitude: f32,
    target_amplitude: f32,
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
        self.set_operator_pitches(operator_pitches);
        self.note = Some(note);
        self.held = true;
        self.amplitude = 0.0;
        self.target_amplitude = f32::from(velocity) / 127.0;
    }

    fn set_operator_pitches(&mut self, operator_pitches: [OperatorPitchState; OPERATOR_COUNT]) {
        for (oscillator, pitch) in self.oscillators.iter_mut().zip(operator_pitches) {
            oscillator.set_frequency(pitch.frequency_hz);
        }
        self.operator_pitches = operator_pitches;
    }

    fn release(&mut self) {
        self.held = false;
        self.target_amplitude = 0.0;
        if self.amplitude == 0.0 {
            self.note = None;
        }
    }

    fn next_sample(
        &mut self,
        amplitude_step: f32,
        carrier_amplitudes: [f32; OPERATOR_COUNT],
    ) -> f32 {
        if self.note.is_none() {
            return 0.0;
        }
        if self.amplitude < self.target_amplitude {
            self.amplitude = (self.amplitude + amplitude_step).min(self.target_amplitude);
        } else if self.amplitude > self.target_amplitude {
            self.amplitude = (self.amplitude - amplitude_step).max(self.target_amplitude);
        }

        let mut carrier_signals = [0.0; OPERATOR_COUNT];
        for (index, oscillator) in self.oscillators.iter_mut().enumerate() {
            let raw_signal = oscillator.next_sample();
            let base_signal = shape_signal(raw_signal, 1.0);
            carrier_signals[index] = carrier_signal(base_signal, carrier_amplitudes[index]);
        }
        let sample = sum_carriers(&carrier_signals) * self.amplitude;
        if !self.held && self.amplitude == 0.0 {
            self.note = None;
        }
        sample
    }
}

#[derive(Debug)]
pub struct SynthEngine {
    voices: [Voice; VOICE_CAPACITY],
    pitch_config: OperatorPitchConfig,
    carrier_amplitudes: [f32; OPERATOR_COUNT],
    // Voice indices in allocation order, oldest first.
    order: [usize; VOICE_CAPACITY],
    sample_rate_hz: f32,
    amplitude_step: f32,
}

impl Default for SynthEngine {
    fn default() -> Self {
        Self {
            voices: [Voice::default(); VOICE_CAPACITY],
            pitch_config: OperatorPitchConfig::default(),
            carrier_amplitudes: DEFAULT_CARRIER_AMPLITUDES,
            order: std::array::from_fn(|index| index),
            sample_rate_hz: 44_100.0,
            amplitude_step: 1.0 / (44_100.0 * NOTE_FADE_SECONDS),
        }
    }
}

impl SynthEngine {
    pub fn reset(&mut self, config: &AudioConfig) {
        self.sample_rate_hz = (config.sample_rate as f32).max(1.0);
        self.voices = [Voice::default(); VOICE_CAPACITY];
        self.pitch_config = OperatorPitchConfig::default();
        self.carrier_amplitudes = DEFAULT_CARRIER_AMPLITUDES;
        self.order = std::array::from_fn(|index| index);
        self.amplitude_step = 1.0 / (self.sample_rate_hz * NOTE_FADE_SECONDS);
    }

    pub fn handle_event(&mut self, event: &EventBody) {
        match *event {
            EventBody::NoteOn {
                group,
                channel,
                note,
                velocity,
            } if velocity > 0 => {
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
                    self.voices[index].release();
                }
            }
            _ => {}
        }
    }

    pub fn next_sample(&mut self) -> f32 {
        self.voices
            .iter_mut()
            .map(|voice| voice.next_sample(self.amplitude_step, self.carrier_amplitudes))
            .sum()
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

    pub fn set_pitch_config(
        &mut self,
        pitch_config: OperatorPitchConfig,
    ) -> Result<(), PitchConfigError> {
        pitch_config.validate()?;
        self.pitch_config = pitch_config;

        for voice in &mut self.voices {
            if let Some(note) = voice.note
                && let Ok(operator_pitches) = self.pitch_config.resolve(f32::from(note.pitch))
            {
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

#[cfg(test)]
mod tests {
    use super::{
        AudioConfig, CarrierAmplitudeError, EventBody, Note, OperatorPitchConfig, PitchConfigError,
        SynthEngine, VOICE_CAPACITY,
    };
    use crate::dsp::operator_pitch::PitchReference;
    use crate::dsp::oscillator::SineOscillator;
    use crate::dsp::pitch::pitch_to_frequency;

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

    #[test]
    fn midi_notes_set_the_oscillator_frequency() {
        for (note, frequency_hz) in [(57, 220.0), (69, 440.0), (81, 880.0)] {
            let mut engine = SynthEngine::default();
            engine.handle_event(&note_on(0, 0, note, 127));

            assert_eq!(engine.next_sample(), 0.0);
            let expected = (std::f32::consts::TAU * frequency_hz / engine.sample_rate_hz).sin()
                * (2.0 * engine.amplitude_step);
            assert!((engine.next_sample() - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn overlapping_notes_sum_and_release_independently() {
        let mut both = SynthEngine::default();
        let mut first = SynthEngine::default();
        let mut second = SynthEngine::default();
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
        let mut engine = SynthEngine::default();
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
        let mut engine = SynthEngine::default();
        for note in 0..VOICE_CAPACITY as u8 {
            engine.handle_event(&note_on(0, 0, note, 127));
        }
        for _ in 0..100 {
            engine.next_sample();
        }
        engine.handle_event(&note_off(0, 0, 5));
        engine.handle_event(&note_off(0, 0, 3));
        engine.handle_event(&note_on(0, 0, 100, 127));
        assert_eq!(
            engine.voices[3].note,
            Some(Note {
                group: 0,
                channel: 0,
                pitch: 100
            })
        );
        assert_eq!(engine.voices[3].amplitude, 0.0);
        engine.handle_event(&note_on(0, 0, 101, 127));
        assert_eq!(engine.voices[5].note.unwrap().pitch, 101);
        engine.handle_event(&note_on(0, 0, 102, 127));
        assert_eq!(engine.voices[0].note.unwrap().pitch, 102);
        engine.handle_event(&note_off(0, 0, 0));
        assert!(engine.voices[0].held);
    }

    #[test]
    fn idle_slots_are_reused_before_audible_release_tails() {
        let mut engine = SynthEngine::default();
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
        engine.reset(&AudioConfig::new(8_000.0, 64));
        assert_eq!(engine.next_sample(), 0.0);
        assert!(engine.voices.iter().all(|voice| voice.note.is_none()));
        engine.handle_event(&note_on(0, 0, 127, 127));
        for _ in 0..1_000 {
            assert!(engine.next_sample().is_finite());
        }
        engine.reset(&AudioConfig::new(48_000.0, 128));
        engine.handle_event(&note_on(0, 0, 69, 127));
        assert_eq!(engine.next_sample(), 0.0);
        let expected = (std::f32::consts::TAU * 440.0 / 48_000.0).sin()
            * (2.0 / (48_000.0 * super::NOTE_FADE_SECONDS));
        assert!((engine.next_sample() - expected).abs() < 1e-6);
    }

    #[test]
    fn overlapping_voices_keep_independent_operator_pitch_state() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = 2.5;
        config.operators[1].reference = PitchReference::Constant60;
        config.operators[1].tune_pitch = -1.25;
        let mut engine = SynthEngine::default();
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
    fn operators_keep_independent_pitch_and_oscillator_state() {
        let mut config = OperatorPitchConfig::default();
        config.operators[1].reference = PitchReference::Constant60;
        let mut engine = SynthEngine::default();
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
        let amplitude = 2.0 * engine.amplitude_step;
        assert_eq!(engine.next_sample(), 0.0);
        assert!((engine.next_sample() - expected * amplitude).abs() < 1e-6);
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
    fn default_carrier_configuration_preserves_the_single_operator_output() {
        let mut engine = SynthEngine::default();
        let mut reference_oscillator = SineOscillator::default();
        reference_oscillator.reset(engine.sample_rate_hz);
        reference_oscillator.set_frequency(440.0);
        let mut reference_amplitude = 0.0;
        engine.handle_event(&note_on(0, 0, 69, 127));

        for _ in 0..512 {
            reference_amplitude = (reference_amplitude + engine.amplitude_step).min(1.0);
            let expected = reference_oscillator.next_sample() * reference_amplitude;
            assert_eq!(engine.next_sample(), expected);
            assert_eq!(engine.voices[0].operator_pitches[0].frequency_hz, 440.0);
        }
    }
}
