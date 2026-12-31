use crate::dsp::pitch::pitch_to_frequency;
use crate::operator_coordinates::{CoordinateError, CoordinateMode};
use crate::spiral::SPIRAL_CENTER_PITCH;

pub const OPERATOR_COUNT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PitchReference {
    MidiNote,
    Constant60,
    Operator(usize),
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorPitchSetting {
    pub reference: PitchReference,
    pub tune_pitch: f32,
    pub coordinate_mode: CoordinateMode,
    pub xy_positions: [f32; 2],
}

impl Default for OperatorPitchSetting {
    fn default() -> Self {
        Self {
            reference: PitchReference::MidiNote,
            tune_pitch: 0.0,
            coordinate_mode: CoordinateMode::TuneOctave,
            xy_positions: [0.5; 2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperatorPitchConfig {
    pub operators: [OperatorPitchSetting; OPERATOR_COUNT],
}

impl Default for OperatorPitchConfig {
    fn default() -> Self {
        Self {
            operators: [OperatorPitchSetting::default(); OPERATOR_COUNT],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PitchConfigError {
    OperatorOutOfRange {
        operator: usize,
    },
    SelfReference {
        operator: usize,
    },
    CyclicReference {
        operator: usize,
    },
    NonFiniteTune {
        operator: usize,
    },
    NonFiniteMidiPitch,
    NonFiniteBasePitch {
        operator: usize,
    },
    InvalidCoordinates {
        operator: usize,
        error: CoordinateError,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OperatorPitchState {
    /// Knob-position pitch before envelope and operator-route modulation.
    /// Operator-to-operator references read this pitch (the spiral's empty circle).
    pub base_pitch: f32,
    /// Pitch after this operator's own envelope and route pitch modulation.
    /// Equals `base_pitch` when unmodulated; drives frequency and the filled marker.
    pub result_pitch: f32,
    pub frequency_hz: f32,
    pub octave_up: f32,
}

fn resolve_reference_pitch(
    reference: PitchReference,
    midi_pitch: f32,
    knob_states: &[OperatorPitchState; OPERATOR_COUNT],
    resolved: &[bool; OPERATOR_COUNT],
    operator: usize,
) -> Result<f32, PitchConfigError> {
    match reference {
        PitchReference::MidiNote => Ok(midi_pitch),
        PitchReference::Constant60 => Ok(60.0),
        PitchReference::Center => Ok(SPIRAL_CENTER_PITCH),
        PitchReference::Operator(source) if source < OPERATOR_COUNT && resolved[source] => {
            Ok(knob_states[source].base_pitch)
        }
        PitchReference::Operator(source) if source >= OPERATOR_COUNT => {
            Err(PitchConfigError::OperatorOutOfRange { operator: source })
        }
        PitchReference::Operator(_) => Err(PitchConfigError::CyclicReference { operator }),
    }
}

impl OperatorPitchConfig {
    /// Returns a dependency-first order for a validated pitch-reference graph.
    pub fn reference_order(&self) -> Result<[usize; OPERATOR_COUNT], PitchConfigError> {
        self.validate()?;
        let mut order = [0; OPERATOR_COUNT];
        let mut resolved = [false; OPERATOR_COUNT];
        let mut count = 0;
        while count < OPERATOR_COUNT {
            for operator in 0..OPERATOR_COUNT {
                if resolved[operator] {
                    continue;
                }
                if let PitchReference::Operator(source) = self.operators[operator].reference
                    && !resolved[source]
                {
                    continue;
                }
                order[count] = operator;
                count += 1;
                resolved[operator] = true;
            }
        }
        Ok(order)
    }

    pub fn validate(&self) -> Result<(), PitchConfigError> {
        let mut visit_state = [0; OPERATOR_COUNT];
        for operator in 0..OPERATOR_COUNT {
            self.validate_operator(operator, &mut visit_state)?;
        }
        Ok(())
    }

    fn validate_operator(
        &self,
        operator: usize,
        visit_state: &mut [u8; OPERATOR_COUNT],
    ) -> Result<(), PitchConfigError> {
        if !self.operators[operator].tune_pitch.is_finite() {
            return Err(PitchConfigError::NonFiniteTune { operator });
        }
        for (slot, position) in self.operators[operator]
            .xy_positions
            .iter()
            .copied()
            .enumerate()
        {
            if !position.is_finite() || !(0.0..=1.0).contains(&position) {
                return Err(PitchConfigError::InvalidCoordinates {
                    operator,
                    error: CoordinateError::InvalidSlot { slot },
                });
            }
        }

        match visit_state[operator] {
            1 => return Err(PitchConfigError::CyclicReference { operator }),
            2 => return Ok(()),
            _ => {}
        }
        visit_state[operator] = 1;

        if let PitchReference::Operator(source) = self.operators[operator].reference {
            if source >= OPERATOR_COUNT {
                return Err(PitchConfigError::OperatorOutOfRange { operator: source });
            }
            if source == operator {
                return Err(PitchConfigError::SelfReference { operator });
            }
            self.validate_operator(source, visit_state)?;
        }

        visit_state[operator] = 2;
        Ok(())
    }

    /// Resolves knob-only pitch states with zero envelope/route modulation.
    pub fn resolve(
        &self,
        midi_pitch: f32,
    ) -> Result<[OperatorPitchState; OPERATOR_COUNT], PitchConfigError> {
        let order = self.reference_order()?;
        self.resolve_knob_with_order(midi_pitch, &order)
    }

    #[inline]
    pub fn resolve_modulated(
        &self,
        midi_pitch: f32,
        first_modulation: [f32; OPERATOR_COUNT],
        second_modulation: [f32; OPERATOR_COUNT],
    ) -> Result<[OperatorPitchState; OPERATOR_COUNT], PitchConfigError> {
        let order = self.reference_order()?;
        let knob_states = self.resolve_knob_with_order(midi_pitch, &order)?;
        self.resolve_modulated_with_order(
            midi_pitch,
            first_modulation,
            second_modulation,
            &knob_states,
            &order,
        )
    }

    fn resolve_knob_with_order(
        &self,
        midi_pitch: f32,
        order: &[usize; OPERATOR_COUNT],
    ) -> Result<[OperatorPitchState; OPERATOR_COUNT], PitchConfigError> {
        if !midi_pitch.is_finite() {
            return Err(PitchConfigError::NonFiniteMidiPitch);
        }

        let mut states = [OperatorPitchState::default(); OPERATOR_COUNT];
        let mut resolved = [false; OPERATOR_COUNT];

        for operator in order.iter().copied() {
            let setting = self.operators[operator];
            let reference_pitch = resolve_reference_pitch(
                setting.reference,
                midi_pitch,
                &states,
                &resolved,
                operator,
            )?;

            let (base_pitch, octave_up) = match setting.coordinate_mode {
                CoordinateMode::TuneOctave => {
                    let pitch = reference_pitch + setting.tune_pitch;
                    if !pitch.is_finite() {
                        return Err(PitchConfigError::NonFiniteBasePitch { operator });
                    }
                    (pitch, 0.0)
                }
                CoordinateMode::Xy => {
                    let coordinates = setting
                        .coordinate_mode
                        .resolve(setting.xy_positions, [0.0; 2], reference_pitch)
                        .map_err(|error| PitchConfigError::InvalidCoordinates {
                            operator,
                            error,
                        })?;
                    (coordinates.pitch, coordinates.octave_up)
                }
            };
            states[operator] = OperatorPitchState {
                base_pitch,
                result_pitch: base_pitch,
                frequency_hz: pitch_to_frequency(base_pitch),
                octave_up,
            };
            resolved[operator] = true;
        }

        if !resolved.iter().all(|is_resolved| *is_resolved) {
            return Err(PitchConfigError::CyclicReference { operator: 0 });
        }
        Ok(states)
    }

    /// Resolves `result_pitch` after each operator's own envelope and route pitch
    /// modulation. `knob_states` must be the matching `resolve(midi_pitch)` result
    /// for this voice so `Operator` references read knob-only (empty-circle) pitches
    /// and the audio thread avoids re-resolving knob X/Y geometry per sample.
    #[inline]
    pub(crate) fn resolve_modulated_with_order(
        &self,
        midi_pitch: f32,
        first_modulation: [f32; OPERATOR_COUNT],
        second_modulation: [f32; OPERATOR_COUNT],
        knob_states: &[OperatorPitchState; OPERATOR_COUNT],
        order: &[usize; OPERATOR_COUNT],
    ) -> Result<[OperatorPitchState; OPERATOR_COUNT], PitchConfigError> {
        self.resolve_modulated_with_xy_override(
            midi_pitch,
            first_modulation,
            second_modulation,
            knob_states,
            order,
            None,
        )
    }

    #[inline]
    pub(crate) fn resolve_modulated_with_xy_override(
        &self,
        midi_pitch: f32,
        first_modulation: [f32; OPERATOR_COUNT],
        second_modulation: [f32; OPERATOR_COUNT],
        knob_states: &[OperatorPitchState; OPERATOR_COUNT],
        order: &[usize; OPERATOR_COUNT],
        xy_override: Option<&[[f32; 2]; OPERATOR_COUNT]>,
    ) -> Result<[OperatorPitchState; OPERATOR_COUNT], PitchConfigError> {
        if !midi_pitch.is_finite() {
            return Err(PitchConfigError::NonFiniteMidiPitch);
        }

        let mut states = *knob_states;
        let mut resolved = [false; OPERATOR_COUNT];

        for operator in order.iter().copied() {
            let setting = self.operators[operator];
            let reference_pitch = resolve_reference_pitch(
                setting.reference,
                midi_pitch,
                knob_states,
                &resolved,
                operator,
            )?;
            let base_pitch = knob_states[operator].base_pitch;

            let (result_pitch, octave_up) = match setting.coordinate_mode {
                CoordinateMode::TuneOctave => {
                    let pitch = base_pitch + first_modulation[operator];
                    if !pitch.is_finite() {
                        return Err(PitchConfigError::NonFiniteBasePitch { operator });
                    }
                    (pitch, 0.0)
                }
                CoordinateMode::Xy => {
                    let xy_positions =
                        xy_override.map_or(setting.xy_positions, |positions| positions[operator]);
                    let coordinates = setting
                        .coordinate_mode
                        .resolve(
                            xy_positions,
                            [first_modulation[operator], second_modulation[operator]],
                            reference_pitch,
                        )
                        .map_err(|error| PitchConfigError::InvalidCoordinates {
                            operator,
                            error,
                        })?;
                    (coordinates.pitch, coordinates.octave_up)
                }
            };
            states[operator] = OperatorPitchState {
                base_pitch,
                result_pitch,
                frequency_hz: pitch_to_frequency(result_pitch),
                octave_up,
            };
            resolved[operator] = true;
        }

        if !resolved.iter().all(|is_resolved| *is_resolved) {
            return Err(PitchConfigError::CyclicReference { operator: 0 });
        }
        Ok(states)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchSetting, PitchConfigError, PitchReference,
    };
    use crate::operator_coordinates::CoordinateMode;
    use crate::spiral::{SPIRAL_CENTER_PITCH, SPIRAL_MAX_RADIUS};

    #[test]
    fn defaults_all_operators_to_the_midi_note() {
        let pitches = OperatorPitchConfig::default().resolve(69.0).unwrap();

        for pitch in pitches {
            assert_eq!(pitch.base_pitch, 69.0);
            assert_eq!(pitch.result_pitch, 69.0);
            assert!((pitch.frequency_hz - 440.0).abs() < 1e-4);
        }
    }

    #[test]
    fn xy_override_changes_sounding_pitch_but_not_knob_reference_pitches() {
        let normalized = |x: f32, y: f32| {
            [
                (x + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (y + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ]
        };
        let mut config = OperatorPitchConfig::default();
        config.operators[0] = OperatorPitchSetting {
            reference: PitchReference::Center,
            coordinate_mode: CoordinateMode::Xy,
            xy_positions: normalized(-144.0, 0.0),
            ..OperatorPitchSetting::default()
        };
        config.operators[1] = OperatorPitchSetting {
            reference: PitchReference::Operator(0),
            tune_pitch: 4.5,
            ..OperatorPitchSetting::default()
        };
        let order = config.reference_order().unwrap();
        let knob_states = config.resolve_knob_with_order(69.0, &order).unwrap();
        let mut override_positions = config.operators.map(|setting| setting.xy_positions);
        override_positions[0] = normalized(-140.0, 8.0);

        let sounding = config
            .resolve_modulated_with_xy_override(
                69.0,
                [0.0; OPERATOR_COUNT],
                [0.0; OPERATOR_COUNT],
                &knob_states,
                &order,
                Some(&override_positions),
            )
            .unwrap();
        let mut expected_config = config;
        expected_config.operators[0].xy_positions = override_positions[0];
        let expected = expected_config
            .resolve_modulated_with_order(
                69.0,
                [0.0; OPERATOR_COUNT],
                [0.0; OPERATOR_COUNT],
                &knob_states,
                &order,
            )
            .unwrap();

        assert_eq!(sounding[0].base_pitch, knob_states[0].base_pitch);
        assert_eq!(sounding[0].result_pitch, expected[0].result_pitch);
        assert_eq!(sounding[0].octave_up, expected[0].octave_up);
        assert!((sounding[0].result_pitch - knob_states[0].base_pitch).abs() > 0.1);
        assert_eq!(
            sounding[1].result_pitch,
            knob_states[0].base_pitch + config.operators[1].tune_pitch
        );
        assert_eq!(knob_states[0].result_pitch, knob_states[0].base_pitch);
        assert_eq!(
            knob_states[0].octave_up,
            config.resolve(69.0).unwrap()[0].octave_up
        );
    }

    #[test]
    fn resolves_constant_midi_and_chained_references_independent_of_order() {
        let mut config = OperatorPitchConfig::default();
        config.operators = [
            OperatorPitchSetting {
                reference: PitchReference::Operator(2),
                tune_pitch: -0.5,
                ..OperatorPitchSetting::default()
            },
            OperatorPitchSetting {
                reference: PitchReference::Constant60,
                tune_pitch: 2.25,
                ..OperatorPitchSetting::default()
            },
            OperatorPitchSetting {
                reference: PitchReference::MidiNote,
                tune_pitch: 1.5,
                ..OperatorPitchSetting::default()
            },
            OperatorPitchSetting {
                reference: PitchReference::Operator(1),
                tune_pitch: -4.0,
                ..OperatorPitchSetting::default()
            },
        ];

        let pitches = config.resolve(69.25).unwrap();

        assert_eq!(pitches[0].base_pitch, 70.25);
        assert_eq!(pitches[1].base_pitch, 62.25);
        assert_eq!(pitches[2].base_pitch, 70.75);
        assert_eq!(pitches[3].base_pitch, 58.25);
        assert_eq!(pitches[0].result_pitch, pitches[0].base_pitch);
        assert!(
            (pitches[0].frequency_hz - crate::dsp::pitch::pitch_to_frequency(70.25)).abs() < 1e-5
        );
    }

    #[test]
    fn rejects_self_cyclic_and_out_of_range_references() {
        for (reference, expected_error) in [
            (
                PitchReference::Operator(0),
                PitchConfigError::SelfReference { operator: 0 },
            ),
            (
                PitchReference::Operator(1),
                PitchConfigError::CyclicReference { operator: 0 },
            ),
            (
                PitchReference::Operator(OPERATOR_COUNT),
                PitchConfigError::OperatorOutOfRange {
                    operator: OPERATOR_COUNT,
                },
            ),
        ] {
            let mut config = OperatorPitchConfig::default();
            config.operators[0].reference = reference;
            if reference == PitchReference::Operator(1) {
                config.operators[1].reference = PitchReference::Operator(0);
            }
            assert_eq!(config.validate(), Err(expected_error));
        }
    }

    #[test]
    fn rejects_non_finite_tuning() {
        let mut config = OperatorPitchConfig::default();
        config.operators[2].tune_pitch = f32::NAN;

        assert_eq!(
            config.validate(),
            Err(PitchConfigError::NonFiniteTune { operator: 2 })
        );
    }

    #[test]
    fn rejects_non_finite_voice_pitch_calculations() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = f32::INFINITY;
        assert_eq!(
            config.resolve(69.0),
            Err(PitchConfigError::NonFiniteTune { operator: 0 })
        );

        config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = f32::MAX;
        config.operators[1].reference = PitchReference::Operator(0);
        config.operators[1].tune_pitch = f32::MAX;
        assert_eq!(
            config.resolve(69.0),
            Err(PitchConfigError::NonFiniteBasePitch { operator: 1 })
        );
    }

    #[test]
    fn rejects_non_finite_midi_pitch() {
        assert_eq!(
            OperatorPitchConfig::default().resolve(f32::NAN),
            Err(PitchConfigError::NonFiniteMidiPitch)
        );
    }

    #[test]
    fn center_reference_allows_pitches_below_the_spiral() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Center;
        config.operators[0].tune_pitch = -5.0;
        config.operators[1].reference = PitchReference::Operator(0);
        config.operators[1].tune_pitch = 2.0;

        let pitches = config.resolve(69.0).unwrap();
        assert_eq!(
            pitches[0].base_pitch,
            crate::spiral::SPIRAL_CENTER_PITCH - 5.0
        );
        assert_eq!(
            pitches[1].base_pitch,
            crate::spiral::SPIRAL_CENTER_PITCH - 3.0
        );
        assert!(pitches[0].frequency_hz.is_finite());
    }

    #[test]
    fn xy_resolves_reference_relative_pitch_and_destination_unit_modulation() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].coordinate_mode = CoordinateMode::Xy;
        config.operators[0].reference = PitchReference::Center;
        config.operators[0].xy_positions = [0.5; 2];
        let base = config.resolve(69.0).unwrap();
        let modulated = config
            .resolve_modulated(69.0, [532.0, 0.0, 0.0, 0.0], [0.0; 4])
            .unwrap();
        assert_eq!(base[0].base_pitch, SPIRAL_CENTER_PITCH);
        let expected = crate::operator_coordinates::CoordinateMode::Xy
            .resolve([0.5; 2], [532.0, 0.0], SPIRAL_CENTER_PITCH)
            .unwrap()
            .pitch;
        assert_eq!(modulated[0].base_pitch, SPIRAL_CENTER_PITCH);
        assert_eq!(modulated[0].result_pitch, expected);
        assert!(modulated[0].result_pitch > SPIRAL_MAX_RADIUS);
    }

    #[test]
    fn tune_modulation_adds_semitones_to_reference_and_tuning() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = 2.5;
        let modulated = config
            .resolve_modulated(60.0, [12.0, 0.0, 0.0, 0.0], [0.0; 4])
            .unwrap();
        assert_eq!(modulated[0].base_pitch, 62.5);
        assert_eq!(modulated[0].result_pitch, 74.5);
        let extreme = config
            .resolve_modulated(60.0, [-128.0, 0.0, 0.0, 0.0], [0.0; 4])
            .unwrap();
        assert_eq!(extreme[0].base_pitch, 62.5);
        assert_eq!(extreme[0].result_pitch, -65.5);
    }

    #[test]
    fn operator_reference_reads_knob_pitch_before_source_modulation_in_chains() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Constant60;
        config.operators[0].tune_pitch = 1.0;
        config.operators[1].reference = PitchReference::Operator(0);
        config.operators[1].tune_pitch = 2.0;
        config.operators[2].reference = PitchReference::Operator(1);
        config.operators[2].tune_pitch = 3.0;

        let knob = config.resolve(60.0).unwrap();
        let modulated = config
            .resolve_modulated(60.0, [10.0, -20.0, 5.0, 0.0], [0.0; 4])
            .unwrap();
        let order = config.reference_order().unwrap();
        let via_precomputed = config
            .resolve_modulated_with_order(60.0, [10.0, -20.0, 5.0, 0.0], [0.0; 4], &knob, &order)
            .unwrap();

        assert_eq!(modulated, via_precomputed);
        assert_eq!(modulated[0].base_pitch, 61.0);
        assert_eq!(modulated[1].base_pitch, 63.0);
        assert_eq!(modulated[2].base_pitch, 66.0);
        assert_eq!(modulated[0].result_pitch, 71.0);
        assert_eq!(modulated[1].result_pitch, 43.0);
        assert_eq!(modulated[2].result_pitch, 71.0);
        assert_eq!(
            modulated[0].frequency_hz,
            crate::dsp::pitch::pitch_to_frequency(71.0)
        );
    }

    #[test]
    fn xy_operator_reference_uses_knob_pitch_at_blend_zero_ignoring_source_modulation() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::MidiNote;
        config.operators[1] = xy_setting(PitchReference::Operator(0), 10.0, 0.0);

        let knob = config.resolve(69.0).unwrap();
        let first_mod = [15.0, -8.0, 4.0, 0.0];
        let second_mod = [2.0, 6.0, 0.0, 0.0];
        let modulated = config
            .resolve_modulated(69.0, first_mod, second_mod)
            .unwrap();

        assert!(modulated[0].result_pitch > knob[0].base_pitch + 1.0);
        assert_eq!(modulated[1].base_pitch, knob[1].base_pitch);

        // Reference point is knob-only op 0 pitch (69 st) at blend 0, not op 0's
        // modulated result pitch. Op 1 adds its own (X, Y) offsets + modulation.
        let reference_point = crate::spiral::pitch_to_point(knob[0].base_pitch, 0.0).unwrap();
        assert!((reference_point.x + 133.0).abs() < 1e-3);
        assert_eq!(knob[0].base_pitch, 69.0);

        let own_expected = crate::operator_coordinates::CoordinateMode::Xy
            .resolve(
                config.operators[1].xy_positions,
                [first_mod[1], second_mod[1]],
                knob[0].base_pitch,
            )
            .unwrap();
        assert_eq!(modulated[1].result_pitch, own_expected.pitch);
        assert_eq!(modulated[1].octave_up, own_expected.octave_up);
        assert_ne!(modulated[1].result_pitch, modulated[1].base_pitch);
    }

    fn xy_setting(reference: PitchReference, x: f32, y: f32) -> OperatorPitchSetting {
        OperatorPitchSetting {
            reference,
            coordinate_mode: CoordinateMode::Xy,
            xy_positions: [0.5 + x / 532.0, 0.5 + y / 532.0],
            ..OperatorPitchSetting::default()
        }
    }

    fn spiral_point(state: &super::OperatorPitchState) -> crate::spiral::SpiralPoint {
        crate::spiral::pitch_to_point(state.result_pitch, state.octave_up).unwrap()
    }

    #[test]
    fn xy_offsets_move_from_midi_operator_and_center_references() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].tune_pitch = -3.0;
        config.operators[1] = xy_setting(PitchReference::MidiNote, 10.0, 0.0);
        config.operators[2] = xy_setting(PitchReference::Operator(0), 0.0, 10.0);
        config.operators[3] = xy_setting(PitchReference::Center, 10.0, 0.0);

        let states = config.resolve(69.0).unwrap();
        let midi = crate::spiral::pitch_to_point(69.0, 0.0).unwrap();
        let operator = crate::spiral::pitch_to_point(66.0, 0.0).unwrap();
        for (state, x, y) in [
            (&states[1], midi.x + 10.0, midi.y),
            (&states[2], operator.x, operator.y + 10.0),
            (&states[3], 10.0, 0.0),
        ] {
            let point = spiral_point(state);
            assert!((point.x - x).abs() < 1e-3 && (point.y - y).abs() < 1e-3);
        }
        assert_eq!(states[1].result_pitch, states[1].base_pitch);
    }

    #[test]
    fn xy_modulation_is_added_in_spiral_space_around_the_reference() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0] = xy_setting(PitchReference::MidiNote, 0.0, 0.0);
        let modulated = config
            .resolve_modulated(69.0, [10.0, 0.0, 0.0, 0.0], [5.0, 0.0, 0.0, 0.0])
            .unwrap();
        let point = spiral_point(&modulated[0]);
        assert!((point.x + 123.0).abs() < 1e-3 && (point.y - 5.0).abs() < 1e-3);
    }

    #[test]
    fn xy_rejects_references_that_cannot_be_mapped_to_the_spiral() {
        let mut config = OperatorPitchConfig::default();
        config.operators[0].reference = PitchReference::Center;
        config.operators[0].tune_pitch = -5.0;
        config.operators[1] = xy_setting(PitchReference::Operator(0), 0.0, 0.0);

        assert_eq!(
            config.resolve(69.0),
            Err(PitchConfigError::InvalidCoordinates {
                operator: 1,
                error: crate::operator_coordinates::CoordinateError::UnmappableReference,
            })
        );

        // The same reference remains valid for Tune/Octave dependents.
        config.operators[1] = OperatorPitchSetting {
            reference: PitchReference::Operator(0),
            ..OperatorPitchSetting::default()
        };
        assert!(config.resolve(69.0).is_ok());
    }
}
