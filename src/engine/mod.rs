use truce::prelude::{AudioConfig, EventBody};

use crate::dsp::oscillator::SineOscillator;

const NOTE_FADE_SECONDS: f32 = 0.005;

#[derive(Debug)]
pub struct SynthEngine {
    oscillator: SineOscillator,
    sample_rate_hz: f32,
    active_note: Option<u8>,
    amplitude: f32,
    target_amplitude: f32,
    amplitude_step: f32,
}

impl Default for SynthEngine {
    fn default() -> Self {
        Self {
            oscillator: SineOscillator::default(),
            sample_rate_hz: 44_100.0,
            active_note: None,
            amplitude: 0.0,
            target_amplitude: 0.0,
            amplitude_step: 1.0 / (44_100.0 * NOTE_FADE_SECONDS),
        }
    }
}

impl SynthEngine {
    pub fn reset(&mut self, config: &AudioConfig) {
        self.sample_rate_hz = config.sample_rate as f32;
        self.oscillator.reset(self.sample_rate_hz);
        self.active_note = None;
        self.amplitude = 0.0;
        self.target_amplitude = 0.0;
        self.amplitude_step = 1.0 / (self.sample_rate_hz * NOTE_FADE_SECONDS);
    }

    pub fn handle_event(&mut self, event: &EventBody) {
        match event {
            EventBody::NoteOn { note, velocity, .. } if *velocity > 0 => {
                self.active_note = Some(*note);
                self.oscillator.set_frequency(midi_note_to_frequency(*note));
                self.target_amplitude = f32::from(*velocity) / 127.0;
            }
            EventBody::NoteOn {
                note, velocity: 0, ..
            }
            | EventBody::NoteOff { note, .. }
                if self.active_note == Some(*note) =>
            {
                self.active_note = None;
                self.target_amplitude = 0.0;
            }
            _ => {}
        }
    }

    pub fn next_sample(&mut self) -> f32 {
        if self.amplitude < self.target_amplitude {
            self.amplitude = (self.amplitude + self.amplitude_step).min(self.target_amplitude);
        } else if self.amplitude > self.target_amplitude {
            self.amplitude = (self.amplitude - self.amplitude_step).max(self.target_amplitude);
        }

        self.oscillator.next_sample() * self.amplitude
    }
}

fn midi_note_to_frequency(note: u8) -> f32 {
    440.0 * 2.0_f32.powf((f32::from(note) - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::{EventBody, SynthEngine};

    #[test]
    fn note_off_only_releases_the_active_note() {
        let mut engine = SynthEngine::default();
        engine.handle_event(&EventBody::NoteOn {
            group: 0,
            channel: 0,
            note: 60,
            velocity: 127,
        });
        engine.handle_event(&EventBody::NoteOff {
            group: 0,
            channel: 0,
            note: 61,
            velocity: 0,
        });

        assert_eq!(engine.active_note, Some(60));

        engine.handle_event(&EventBody::NoteOff {
            group: 0,
            channel: 0,
            note: 60,
            velocity: 0,
        });

        assert_eq!(engine.active_note, None);
        assert_eq!(engine.target_amplitude, 0.0);
    }
}
