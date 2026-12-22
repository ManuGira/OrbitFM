use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub use crate::spiral::{DISPLAY_PITCH_MAX, SpiralPoint};
use crate::spiral::{SPIRAL_CENTER_PITCH, pitch_to_point};

pub const VOICE_CAPACITY: usize = 16;
pub const OPERATOR_COUNT: usize = 4;
pub const DISPLAY_PITCH_MIN: f32 = SPIRAL_CENTER_PITCH;

const SNAPSHOT_READ_RETRIES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchSnapshotFrame {
    pub active_voices: [bool; VOICE_CAPACITY],
    pub result_pitches: [[f32; OPERATOR_COUNT]; VOICE_CAPACITY],
    /// Effective blends of the displayed voice, retained after it ends.
    pub octave_ups: [f32; OPERATOR_COUNT],
    pub base_pitches: [f32; OPERATOR_COUNT],
    pub base_octave_ups: [f32; OPERATOR_COUNT],
    pub first_coordinate_modulations: [f32; OPERATOR_COUNT],
    pub second_coordinate_modulations: [f32; OPERATOR_COUNT],
    pub modulator_modulations: [f32; OPERATOR_COUNT],
    pub effective_references: [u32; OPERATOR_COUNT],
    pub control_references: [u32; OPERATOR_COUNT],
    pub coordinate_modes: [u32; OPERATOR_COUNT],
    pub settings_generation: u64,
    pub displayed_voice: Option<usize>,
    pub note_generation: u64,
}

impl Default for PitchSnapshotFrame {
    fn default() -> Self {
        Self {
            active_voices: [false; VOICE_CAPACITY],
            result_pitches: [[0.0; OPERATOR_COUNT]; VOICE_CAPACITY],
            octave_ups: [0.0; OPERATOR_COUNT],
            base_pitches: [0.0; OPERATOR_COUNT],
            base_octave_ups: [0.0; OPERATOR_COUNT],
            first_coordinate_modulations: [0.0; OPERATOR_COUNT],
            second_coordinate_modulations: [0.0; OPERATOR_COUNT],
            modulator_modulations: [0.0; OPERATOR_COUNT],
            effective_references: [0; OPERATOR_COUNT],
            control_references: [0; OPERATOR_COUNT],
            coordinate_modes: [0; OPERATOR_COUNT],
            settings_generation: 0,
            displayed_voice: None,
            note_generation: 0,
        }
    }
}

/// A bounded, atomic handoff from the audio thread to the editor.
///
/// The audio thread is the sole writer. A sequence counter lets the GUI
/// reject partially published frames without sharing mutable DSP state.
#[derive(Debug)]
pub struct PitchSnapshot {
    sequence: AtomicU64,
    active_voices: AtomicU32,
    result_pitches: [[AtomicU32; OPERATOR_COUNT]; VOICE_CAPACITY],
    octave_ups: [AtomicU32; OPERATOR_COUNT],
    base_pitches: [AtomicU32; OPERATOR_COUNT],
    base_octave_ups: [AtomicU32; OPERATOR_COUNT],
    first_coordinate_modulations: [AtomicU32; OPERATOR_COUNT],
    second_coordinate_modulations: [AtomicU32; OPERATOR_COUNT],
    modulator_modulations: [AtomicU32; OPERATOR_COUNT],
    effective_references: [AtomicU32; OPERATOR_COUNT],
    control_references: [AtomicU32; OPERATOR_COUNT],
    coordinate_modes: [AtomicU32; OPERATOR_COUNT],
    settings_generation: AtomicU64,
    displayed_voice: AtomicU32,
    note_generation: AtomicU64,
}

impl Default for PitchSnapshot {
    fn default() -> Self {
        Self {
            sequence: AtomicU64::new(0),
            active_voices: AtomicU32::new(0),
            result_pitches: std::array::from_fn(|_| {
                std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits()))
            }),
            octave_ups: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            base_pitches: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            base_octave_ups: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            first_coordinate_modulations: std::array::from_fn(|_| {
                AtomicU32::new(0.0_f32.to_bits())
            }),
            second_coordinate_modulations: std::array::from_fn(|_| {
                AtomicU32::new(0.0_f32.to_bits())
            }),
            modulator_modulations: std::array::from_fn(|_| AtomicU32::new(0.0_f32.to_bits())),
            effective_references: std::array::from_fn(|_| AtomicU32::new(0)),
            control_references: std::array::from_fn(|_| AtomicU32::new(0)),
            coordinate_modes: std::array::from_fn(|_| AtomicU32::new(0)),
            settings_generation: AtomicU64::new(0),
            displayed_voice: AtomicU32::new(VOICE_CAPACITY as u32),
            note_generation: AtomicU64::new(0),
        }
    }
}

impl PitchSnapshot {
    pub(crate) fn publish(&self, frame: &PitchSnapshotFrame) {
        self.sequence.fetch_add(1, Ordering::SeqCst);

        let mut active_mask = 0_u32;
        for (voice, active) in frame.active_voices.iter().copied().enumerate() {
            if active {
                active_mask |= 1 << voice;
            }
        }
        self.active_voices.store(active_mask, Ordering::SeqCst);

        for (voice, pitches) in frame.result_pitches.iter().enumerate() {
            for (operator, pitch) in pitches.iter().copied().enumerate() {
                self.result_pitches[voice][operator].store(pitch.to_bits(), Ordering::SeqCst);
            }
        }
        for (slot, octave_up) in self.octave_ups.iter().zip(frame.octave_ups) {
            slot.store(octave_up.to_bits(), Ordering::SeqCst);
        }
        for (slot, value) in self.base_pitches.iter().zip(frame.base_pitches) {
            slot.store(value.to_bits(), Ordering::SeqCst);
        }
        for (slot, value) in self.base_octave_ups.iter().zip(frame.base_octave_ups) {
            slot.store(value.to_bits(), Ordering::SeqCst);
        }
        for (slot, value) in self
            .first_coordinate_modulations
            .iter()
            .zip(frame.first_coordinate_modulations)
        {
            slot.store(value.to_bits(), Ordering::SeqCst);
        }
        for (slot, value) in self
            .second_coordinate_modulations
            .iter()
            .zip(frame.second_coordinate_modulations)
        {
            slot.store(value.to_bits(), Ordering::SeqCst);
        }
        for (slot, value) in self
            .modulator_modulations
            .iter()
            .zip(frame.modulator_modulations)
        {
            slot.store(value.to_bits(), Ordering::SeqCst);
        }
        for (slot, reference) in self
            .effective_references
            .iter()
            .zip(frame.effective_references)
        {
            slot.store(reference, Ordering::SeqCst);
        }
        for (slot, reference) in self.control_references.iter().zip(frame.control_references) {
            slot.store(reference, Ordering::SeqCst);
        }
        for (slot, mode) in self.coordinate_modes.iter().zip(frame.coordinate_modes) {
            slot.store(mode, Ordering::SeqCst);
        }
        self.settings_generation
            .store(frame.settings_generation, Ordering::SeqCst);
        self.displayed_voice.store(
            frame
                .displayed_voice
                .filter(|voice| *voice < VOICE_CAPACITY)
                .map_or(VOICE_CAPACITY as u32, |voice| voice as u32),
            Ordering::SeqCst,
        );
        self.note_generation
            .store(frame.note_generation, Ordering::SeqCst);

        self.sequence.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn clear(&self) {
        self.publish(&PitchSnapshotFrame::default());
    }

    /// Returns one coherent, recent frame, or `None` if a write overlapped
    /// every bounded read attempt. The caller can keep displaying its last
    /// successful frame in that rare case.
    #[must_use]
    pub fn read_latest(&self) -> Option<PitchSnapshotFrame> {
        for _ in 0..SNAPSHOT_READ_RETRIES {
            let before = self.sequence.load(Ordering::SeqCst);
            if before & 1 != 0 {
                continue;
            }

            let active_mask = self.active_voices.load(Ordering::SeqCst);
            let mut frame = PitchSnapshotFrame::default();
            for voice in 0..VOICE_CAPACITY {
                frame.active_voices[voice] = active_mask & (1 << voice) != 0;
                for operator in 0..OPERATOR_COUNT {
                    frame.result_pitches[voice][operator] =
                        f32::from_bits(self.result_pitches[voice][operator].load(Ordering::SeqCst));
                }
            }
            for (octave_up, slot) in frame.octave_ups.iter_mut().zip(&self.octave_ups) {
                *octave_up = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (value, slot) in frame.base_pitches.iter_mut().zip(&self.base_pitches) {
                *value = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (value, slot) in frame.base_octave_ups.iter_mut().zip(&self.base_octave_ups) {
                *value = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (value, slot) in frame
                .first_coordinate_modulations
                .iter_mut()
                .zip(&self.first_coordinate_modulations)
            {
                *value = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (value, slot) in frame
                .second_coordinate_modulations
                .iter_mut()
                .zip(&self.second_coordinate_modulations)
            {
                *value = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (value, slot) in frame
                .modulator_modulations
                .iter_mut()
                .zip(&self.modulator_modulations)
            {
                *value = f32::from_bits(slot.load(Ordering::SeqCst));
            }
            for (reference, slot) in frame
                .effective_references
                .iter_mut()
                .zip(&self.effective_references)
            {
                *reference = slot.load(Ordering::SeqCst);
            }
            for (reference, slot) in frame
                .control_references
                .iter_mut()
                .zip(&self.control_references)
            {
                *reference = slot.load(Ordering::SeqCst);
            }
            for (mode, slot) in frame
                .coordinate_modes
                .iter_mut()
                .zip(&self.coordinate_modes)
            {
                *mode = slot.load(Ordering::SeqCst);
            }
            frame.settings_generation = self.settings_generation.load(Ordering::SeqCst);
            let displayed_voice = self.displayed_voice.load(Ordering::SeqCst) as usize;
            frame.displayed_voice = (displayed_voice < VOICE_CAPACITY).then_some(displayed_voice);
            frame.note_generation = self.note_generation.load(Ordering::SeqCst);

            let after = self.sequence.load(Ordering::SeqCst);
            if before == after {
                return Some(frame);
            }
        }
        None
    }
}

/// Operator raw outputs followed by the master output.
pub const SCOPE_CHANNELS: usize = OPERATOR_COUNT + 1;
pub const SCOPE_MASTER_CHANNEL: usize = OPERATOR_COUNT;
pub const SCOPE_CAPACITY: usize = 4096;

/// A bounded ring of recent samples per scope channel.
///
/// The audio thread is the sole writer; the editor copies recent samples and
/// tolerates a torn window, which only affects what is drawn.
#[derive(Debug)]
pub struct ScopeBuffer {
    written: AtomicU64,
    // Channel-major, heap-allocated so construction never builds a large stack value.
    samples: Box<[AtomicU32]>,
}

impl Default for ScopeBuffer {
    fn default() -> Self {
        Self {
            written: AtomicU64::new(0),
            samples: (0..SCOPE_CHANNELS * SCOPE_CAPACITY)
                .map(|_| AtomicU32::new(0.0_f32.to_bits()))
                .collect(),
        }
    }
}

impl ScopeBuffer {
    pub(crate) fn push(&self, frame: [f32; SCOPE_CHANNELS]) {
        let written = self.written.load(Ordering::Relaxed);
        let slot = written as usize % SCOPE_CAPACITY;
        for (channel, value) in frame.into_iter().enumerate() {
            self.samples[channel * SCOPE_CAPACITY + slot].store(value.to_bits(), Ordering::Relaxed);
        }
        self.written
            .store(written.wrapping_add(1), Ordering::Release);
    }

    pub(crate) fn clear(&self) {
        for slot in &*self.samples {
            slot.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
    }

    /// Copies the most recent samples of `channel`, oldest first, into
    /// `out`. Samples not yet written read as silence.
    pub fn read_recent(&self, channel: usize, out: &mut [f32]) {
        let written = self.written.load(Ordering::Acquire);
        let len = out.len().min(SCOPE_CAPACITY);
        let start = written.wrapping_sub(len as u64);
        for (offset, value) in out[..len].iter_mut().enumerate() {
            let slot = start.wrapping_add(offset as u64) as usize % SCOPE_CAPACITY;
            *value = f32::from_bits(
                self.samples[channel * SCOPE_CAPACITY + slot].load(Ordering::Relaxed),
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PitchDisplayRange {
    Below,
    InRange,
    Above,
    NonFinite,
}

#[must_use]
pub fn classify_pitch(pitch: f32) -> PitchDisplayRange {
    if !pitch.is_finite() {
        PitchDisplayRange::NonFinite
    } else if pitch < DISPLAY_PITCH_MIN {
        PitchDisplayRange::Below
    } else if pitch > DISPLAY_PITCH_MAX {
        PitchDisplayRange::Above
    } else {
        PitchDisplayRange::InRange
    }
}

/// Maps an in-range result pitch to spiral space. `octave_up` is a
/// visualization-only radial offset of up to one turn and does not alter DSP pitch.
#[must_use]
pub fn pitch_to_spiral(pitch: f32, octave_up: f32) -> Option<SpiralPoint> {
    if classify_pitch(pitch) != PitchDisplayRange::InRange
        || !octave_up.is_finite()
        || !(0.0..=1.0).contains(&octave_up)
    {
        return None;
    }

    pitch_to_point(pitch, octave_up)
}

#[cfg(test)]
mod tests {
    use super::{
        DISPLAY_PITCH_MAX, DISPLAY_PITCH_MIN, OPERATOR_COUNT, PitchDisplayRange, PitchSnapshot,
        PitchSnapshotFrame, ScopeBuffer, SpiralPoint, VOICE_CAPACITY, classify_pitch,
        pitch_to_spiral,
    };

    #[test]
    fn scope_returns_recent_samples_oldest_first_per_channel() {
        let scope = ScopeBuffer::default();
        for index in 0..5_000 {
            scope.push([index as f32, -(index as f32), 0.0, 0.0, 1.0]);
        }
        let mut out = [0.0; 3];
        scope.read_recent(1, &mut out);
        assert_eq!(out, [-4997.0, -4998.0, -4999.0]);
        scope.read_recent(4, &mut out);
        assert_eq!(out, [1.0; 3]);
    }

    #[test]
    fn scope_reads_silence_before_enough_samples_are_written() {
        let scope = ScopeBuffer::default();
        scope.push([0.5; super::SCOPE_CHANNELS]);
        let mut out = [9.0; 3];
        scope.read_recent(0, &mut out);
        assert_eq!(out, [0.0, 0.0, 0.5]);
    }

    fn radius(point: SpiralPoint) -> f32 {
        point.x.hypot(point.y)
    }

    #[test]
    fn pitch_mapping_starts_up_and_makes_one_turn_per_octave() {
        let start = pitch_to_spiral(0.0, 0.0).unwrap();
        let octave = pitch_to_spiral(12.0, 0.0).unwrap();

        assert!(start.x.abs() < 1e-5);
        assert!(start.y > 0.0);
        assert!((octave.x - start.x).abs() < 1e-4);
        assert!((octave.y - start.y - 12.0).abs() < 1e-4);
    }

    #[test]
    fn octave_up_moves_between_turns_without_changing_angle() {
        let base = pitch_to_spiral(69.0, 0.0).unwrap();
        let halfway = pitch_to_spiral(69.0, 0.5).unwrap();
        let raised = pitch_to_spiral(69.0, 1.0).unwrap();
        let next_octave = pitch_to_spiral(81.0, 0.0).unwrap();

        assert!((radius(halfway) - radius(base) - 6.0).abs() < 1e-4);
        assert!((radius(raised) - radius(base) - 12.0).abs() < 1e-4);
        for point in [halfway, raised] {
            assert!((base.x * point.y - base.y * point.x).abs() < 1e-3);
        }
        assert!((halfway.x - (base.x + raised.x) * 0.5).abs() < 1e-4);
        assert!((halfway.y - (base.y + raised.y) * 0.5).abs() < 1e-4);
        assert!((raised.x - next_octave.x).abs() < 1e-4);
        assert!((raised.y - next_octave.y).abs() < 1e-4);

        let upper_edge = pitch_to_spiral(DISPLAY_PITCH_MAX, 1.0).unwrap();
        assert!((radius(upper_edge) - (DISPLAY_PITCH_MAX - DISPLAY_PITCH_MIN + 12.0)).abs() < 1e-4);
    }

    #[test]
    fn display_range_boundaries_and_off_scale_pitches_are_explicit() {
        assert_eq!(
            classify_pitch(DISPLAY_PITCH_MIN),
            PitchDisplayRange::InRange
        );
        assert_eq!(
            classify_pitch(DISPLAY_PITCH_MAX),
            PitchDisplayRange::InRange
        );
        assert_eq!(
            classify_pitch(DISPLAY_PITCH_MIN - 0.01),
            PitchDisplayRange::Below
        );
        assert_eq!(
            classify_pitch(DISPLAY_PITCH_MAX + 0.01),
            PitchDisplayRange::Above
        );
        assert!(pitch_to_spiral(DISPLAY_PITCH_MIN, 0.0).is_some());
        assert!(pitch_to_spiral(DISPLAY_PITCH_MAX, 0.0).is_some());
        assert!(pitch_to_spiral(DISPLAY_PITCH_MIN - 0.01, 0.0).is_none());
        assert!(pitch_to_spiral(DISPLAY_PITCH_MAX + 0.01, 0.0).is_none());
    }

    #[test]
    fn extreme_finite_and_non_finite_pitches_never_produce_ui_geometry() {
        for pitch in [
            f32::MIN,
            f32::MAX,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NAN,
        ] {
            assert!(pitch_to_spiral(pitch, 0.5).is_none());
        }
        assert_eq!(classify_pitch(f32::MIN), PitchDisplayRange::Below);
        assert_eq!(classify_pitch(f32::MAX), PitchDisplayRange::Above);
        assert_eq!(classify_pitch(f32::NAN), PitchDisplayRange::NonFinite);
    }

    #[test]
    fn snapshot_publishes_all_voice_data_and_clears_stale_voices() {
        let snapshot = PitchSnapshot::default();
        let mut frame = PitchSnapshotFrame::default();
        frame.active_voices[0] = true;
        frame.active_voices[VOICE_CAPACITY - 1] = true;
        frame.displayed_voice = Some(VOICE_CAPACITY - 1);
        frame.result_pitches[0] = [60.0, 72.5, -64.0, 190.0];
        frame.result_pitches[VOICE_CAPACITY - 1] = [127.0; OPERATOR_COUNT];
        frame.octave_ups = [0.0, 0.25, 0.5, 1.0];
        frame.base_pitches = [60.0, 72.0, 84.0, 96.0];
        frame.base_octave_ups = [0.0, 0.1, 0.2, 0.3];
        frame.first_coordinate_modulations = [1.0, -2.0, 3.0, -4.0];
        frame.second_coordinate_modulations = [0.1, 0.2, 0.3, 0.4];
        frame.modulator_modulations = [-0.1, -0.2, -0.3, -0.4];
        frame.note_generation = 42;

        snapshot.publish(&frame);
        assert_eq!(snapshot.read_latest(), Some(frame));

        snapshot.clear();
        assert_eq!(snapshot.read_latest(), Some(PitchSnapshotFrame::default()));
    }
}
