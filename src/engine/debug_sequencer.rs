use truce::prelude::EventBody;

const NOTES: [u8; 4] = [60, 64, 67, 72];

#[derive(Debug, Default)]
pub(super) struct DebugSequencer {
    current: Option<usize>,
    elapsed: f64,
}

impl DebugSequencer {
    pub(super) fn next(&mut self, enabled: bool, sample_rate: f32) -> [Option<EventBody>; 2] {
        if !enabled {
            let note_off = self.current.take().map(note_off);
            self.elapsed = 0.0;
            return [note_off, None];
        }

        let mut events = [None, None];
        if self.current.is_none() {
            self.current = Some(0);
            events[1] = Some(note_on(0));
        } else if self.elapsed >= f64::from(sample_rate) {
            let previous = self.current.unwrap();
            let next = (previous + 1) % NOTES.len();
            self.elapsed -= f64::from(sample_rate);
            self.current = Some(next);
            events = [Some(note_off(previous)), Some(note_on(next))];
        }
        self.elapsed += 2.0;
        events
    }
}

fn note_on(index: usize) -> EventBody {
    EventBody::NoteOn {
        group: 0,
        channel: 0,
        note: NOTES[index],
        velocity: 120,
    }
}

fn note_off(index: usize) -> EventBody {
    EventBody::NoteOff {
        group: 0,
        channel: 0,
        note: NOTES[index],
        velocity: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_at_120_bpm_and_restarts_after_disabling() {
        let mut sequencer = DebugSequencer::default();
        let mut events = Vec::new();
        for sample in 0..23 {
            for event in sequencer.next(true, 10.0).into_iter().flatten() {
                match event {
                    EventBody::NoteOn { note, velocity, .. } => {
                        events.push((sample, true, note, velocity))
                    }
                    EventBody::NoteOff { note, velocity, .. } => {
                        events.push((sample, false, note, velocity))
                    }
                    _ => panic!("unexpected event"),
                }
            }
        }
        assert_eq!(
            events,
            vec![
                (0, true, 60, 120),
                (5, false, 60, 0),
                (5, true, 64, 120),
                (10, false, 64, 0),
                (10, true, 67, 120),
                (15, false, 67, 0),
                (15, true, 72, 120),
                (20, false, 72, 0),
                (20, true, 60, 120),
            ]
        );
        assert!(matches!(
            sequencer.next(false, 10.0)[0],
            Some(EventBody::NoteOff { note: 60, .. })
        ));
        assert!(sequencer.next(false, 10.0).iter().all(Option::is_none));
        assert!(matches!(
            sequencer.next(true, 10.0)[1],
            Some(EventBody::NoteOn {
                note: 60,
                velocity: 120,
                ..
            })
        ));
    }

    #[test]
    fn fractional_beat_lengths_do_not_drift() {
        let mut sequencer = DebugSequencer::default();
        let starts: Vec<_> = (0..23)
            .filter(|_| {
                matches!(
                    sequencer.next(true, 11.0)[1],
                    Some(EventBody::NoteOn { .. })
                )
            })
            .collect();
        assert_eq!(starts, [0, 6, 11, 17, 22]);
    }
}
