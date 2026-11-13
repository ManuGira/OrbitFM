use truce::prelude::{AudioConfig, EventBody};

use crate::dsp::{oscillator::SineOscillator, pitch::pitch_to_frequency};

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
                self.oscillator
                    .set_frequency(pitch_to_frequency(f32::from(*note)));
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

#[cfg(test)]
mod tests {
    use super::{EventBody, SynthEngine};

    #[test]
    fn midi_notes_set_the_oscillator_frequency() {
        for (note, frequency_hz) in [(57, 220.0), (69, 440.0), (81, 880.0)] {
            let mut engine = SynthEngine::default();
            engine.handle_event(&EventBody::NoteOn {
                group: 0,
                channel: 0,
                note,
                velocity: 127,
            });

            assert_eq!(engine.next_sample(), 0.0);
            let expected = (std::f32::consts::TAU * frequency_hz / engine.sample_rate_hz).sin()
                * (2.0 * engine.amplitude_step);
            assert!((engine.next_sample() - expected).abs() < 1e-6);
        }
    }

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
