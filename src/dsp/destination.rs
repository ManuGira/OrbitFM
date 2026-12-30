use crate::operator_coordinates::CoordinateMode;
use crate::spiral::SPIRAL_MAX_RADIUS;

use super::envelope_config::ENVELOPE_COUNT;
use super::operator_pitch::OPERATOR_COUNT;
use super::operator_routing::{MAX_OCTAVE_AMOUNT, MAX_TUNE_AMOUNT, MAX_XY_AMOUNT};

/// Stable identity for a modulatable operator destination.
///
/// The discriminants match the existing editor slot and persisted assignment
/// numbering. Append future variants; do not reorder the host destinations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum DestinationId {
    Carrier = 0,
    Modulator = 1,
    Tune = 2,
    Octave = 3,
    X = 4,
    Y = 5,
    #[cfg(test)]
    PulseWidth = 6,
}

impl DestinationId {
    #[cfg(not(test))]
    pub const COUNT: usize = 6;
    #[cfg(test)]
    pub const COUNT: usize = 7;

    #[cfg(not(test))]
    pub const ALL: [Self; Self::COUNT] = [
        Self::Carrier,
        Self::Modulator,
        Self::Tune,
        Self::Octave,
        Self::X,
        Self::Y,
    ];
    #[cfg(test)]
    pub const ALL: [Self; Self::COUNT] = [
        Self::Carrier,
        Self::Modulator,
        Self::Tune,
        Self::Octave,
        Self::X,
        Self::Y,
        Self::PulseWidth,
    ];

    /// Destinations represented by current host parameters and editor columns.
    pub const HOST_DESTINATIONS: [Self; 6] = [
        Self::Carrier,
        Self::Modulator,
        Self::Tune,
        Self::Octave,
        Self::X,
        Self::Y,
    ];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Carrier),
            1 => Some(Self::Modulator),
            2 => Some(Self::Tune),
            3 => Some(Self::Octave),
            4 => Some(Self::X),
            5 => Some(Self::Y),
            #[cfg(test)]
            6 => Some(Self::PulseWidth),
            _ => None,
        }
    }

    #[inline]
    pub fn metadata(self) -> &'static DestinationMetadata {
        &DESTINATION_METADATA[self.index()]
    }
}

/// A modulation input's source kind and source index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModulationSource {
    Envelope(usize),
    Operator(usize),
}

impl ModulationSource {
    pub const COUNT: usize = ENVELOPE_COUNT + OPERATOR_COUNT;

    /// Stable source slots: envelopes first, then operator outputs.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Envelope(0),
        Self::Envelope(1),
        Self::Envelope(2),
        Self::Envelope(3),
        Self::Operator(0),
        Self::Operator(1),
        Self::Operator(2),
        Self::Operator(3),
    ];

    /// Returns the flat source slot, or `None` for an invalid inner index.
    pub const fn slot_index(self) -> Option<usize> {
        match self {
            Self::Envelope(index) if index < ENVELOPE_COUNT => Some(index),
            Self::Operator(index) if index < OPERATOR_COUNT => Some(ENVELOPE_COUNT + index),
            _ => None,
        }
    }

    /// Whether this valid source kind can modulate the specified destination.
    pub fn supports(self, destination: DestinationId) -> bool {
        if self.slot_index().is_none() {
            return false;
        }
        match self {
            Self::Envelope(_) => destination.metadata().supports_envelope,
            Self::Operator(_) => destination.metadata().supports_operator,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationUnit {
    Semitones,
    Blend,
    Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeApplicability {
    Any,
    TuneOctave,
    Xy,
}

impl ModeApplicability {
    pub const fn applies_to(self, mode: CoordinateMode) -> bool {
        matches!(
            (self, mode),
            (Self::Any, _)
                | (Self::TuneOctave, CoordinateMode::TuneOctave)
                | (Self::Xy, CoordinateMode::Xy)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestinationProcessing {
    Level,
    Blend,
    PitchOffset,
    SpiralAxis,
    #[cfg(test)]
    Clamp01,
}

impl DestinationProcessing {
    /// Applies scalar destination processing after its modulation sum.
    #[inline(always)]
    pub(crate) fn apply_scalar(self, host_base: Option<f32>, modulation_sum: f32) -> f32 {
        match (self, host_base) {
            // Blend destinations combine base and modulation, then clamp.
            (Self::Blend, Some(base)) => (base + modulation_sum).clamp(0.0, 1.0),
            // Level destinations with a base add it before signal use.
            (Self::Level, Some(base)) => base + modulation_sum,
            // A carrier level is already the complete sum; preserve signed zero.
            (Self::Level, None) => modulation_sum,
            // A base-less blend still clamps its modulation result.
            (Self::Blend, None) => modulation_sum.clamp(0.0, 1.0),
            // Test PulseWidth processing ignores any supplied base.
            #[cfg(test)]
            (Self::Clamp01, _) => modulation_sum.clamp(0.0, 1.0),
            // Pitch coordinates are resolved by the pitch/spiral graph.
            (Self::PitchOffset | Self::SpiralAxis, _) => modulation_sum,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaseControl {
    pub range: (f32, f32),
    pub step: f32,
    pub default: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DestinationMetadata {
    pub id: DestinationId,
    /// Exact matrix column suffix, e.g. `"Mod"` and `"X (st)"`.
    pub matrix_label: &'static str,
    /// Exact operator panel label, which omits matrix unit suffixes.
    pub panel_label: &'static str,
    pub unit: DestinationUnit,
    pub amount_range: (f32, f32),
    pub amount_step: f32,
    pub base: Option<BaseControl>,
    pub supports_envelope: bool,
    pub supports_operator: bool,
    pub mode: ModeApplicability,
    pub processing: DestinationProcessing,
    pub validation_name: &'static str,
}

const HOST_DESTINATION_METADATA: [DestinationMetadata; 6] = [
    DestinationMetadata {
        id: DestinationId::Carrier,
        matrix_label: "Carrier",
        panel_label: "Carrier",
        unit: DestinationUnit::Level,
        amount_range: (-1.0, 1.0),
        amount_step: 0.01,
        base: None,
        supports_envelope: true,
        supports_operator: false,
        mode: ModeApplicability::Any,
        processing: DestinationProcessing::Level,
        validation_name: "carrier assignment",
    },
    DestinationMetadata {
        id: DestinationId::Modulator,
        matrix_label: "Mod",
        panel_label: "Mod",
        unit: DestinationUnit::Level,
        amount_range: (-1.0, 1.0),
        amount_step: 0.01,
        base: Some(BaseControl {
            range: (-1.0, 1.0),
            step: 0.01,
            default: 1.0,
        }),
        supports_envelope: true,
        supports_operator: false,
        mode: ModeApplicability::Any,
        processing: DestinationProcessing::Level,
        validation_name: "modulator assignment",
    },
    DestinationMetadata {
        id: DestinationId::Tune,
        matrix_label: "Tune",
        panel_label: "Tune",
        unit: DestinationUnit::Semitones,
        amount_range: (-MAX_TUNE_AMOUNT, MAX_TUNE_AMOUNT),
        amount_step: 0.01,
        base: Some(BaseControl {
            range: (-64.0, 64.0),
            step: 0.01,
            default: 0.0,
        }),
        supports_envelope: true,
        supports_operator: true,
        mode: ModeApplicability::TuneOctave,
        processing: DestinationProcessing::PitchOffset,
        validation_name: "tune assignment",
    },
    DestinationMetadata {
        id: DestinationId::Octave,
        matrix_label: "Octave",
        panel_label: "Octave",
        unit: DestinationUnit::Blend,
        amount_range: (-MAX_OCTAVE_AMOUNT, MAX_OCTAVE_AMOUNT),
        amount_step: 0.01,
        base: Some(BaseControl {
            range: (0.0, 1.0),
            step: 0.01,
            default: 0.0,
        }),
        supports_envelope: true,
        supports_operator: true,
        mode: ModeApplicability::TuneOctave,
        processing: DestinationProcessing::Blend,
        validation_name: "octave assignment",
    },
    DestinationMetadata {
        id: DestinationId::X,
        matrix_label: "X (st)",
        panel_label: "X",
        unit: DestinationUnit::Semitones,
        amount_range: (-MAX_XY_AMOUNT, MAX_XY_AMOUNT),
        amount_step: 0.1,
        base: Some(BaseControl {
            range: (-SPIRAL_MAX_RADIUS, SPIRAL_MAX_RADIUS),
            step: 0.01,
            default: 0.0,
        }),
        supports_envelope: true,
        supports_operator: true,
        mode: ModeApplicability::Xy,
        processing: DestinationProcessing::SpiralAxis,
        validation_name: "x assignment",
    },
    DestinationMetadata {
        id: DestinationId::Y,
        matrix_label: "Y (st)",
        panel_label: "Y",
        unit: DestinationUnit::Semitones,
        amount_range: (-MAX_XY_AMOUNT, MAX_XY_AMOUNT),
        amount_step: 0.1,
        base: Some(BaseControl {
            range: (-SPIRAL_MAX_RADIUS, SPIRAL_MAX_RADIUS),
            step: 0.01,
            default: 0.0,
        }),
        supports_envelope: true,
        supports_operator: true,
        mode: ModeApplicability::Xy,
        processing: DestinationProcessing::SpiralAxis,
        validation_name: "y assignment",
    },
];

#[cfg(not(test))]
pub static DESTINATION_METADATA: [DestinationMetadata; DestinationId::COUNT] =
    HOST_DESTINATION_METADATA;

#[cfg(test)]
pub static DESTINATION_METADATA: [DestinationMetadata; DestinationId::COUNT] = [
    HOST_DESTINATION_METADATA[0],
    HOST_DESTINATION_METADATA[1],
    HOST_DESTINATION_METADATA[2],
    HOST_DESTINATION_METADATA[3],
    HOST_DESTINATION_METADATA[4],
    HOST_DESTINATION_METADATA[5],
    DestinationMetadata {
        id: DestinationId::PulseWidth,
        matrix_label: "PW",
        panel_label: "PW",
        unit: DestinationUnit::Level,
        amount_range: (-1.0, 1.25),
        amount_step: 0.01,
        base: None,
        supports_envelope: true,
        supports_operator: true,
        mode: ModeApplicability::Any,
        processing: DestinationProcessing::Clamp01,
        validation_name: "pulse width assignment",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_preserve_slots_and_round_trip_indices() {
        assert_eq!(DestinationId::COUNT, if cfg!(test) { 7 } else { 6 });
        assert_eq!(DestinationId::ALL.map(|id| id as u8), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(DestinationId::HOST_DESTINATIONS.len(), 6);
        assert_eq!(&DestinationId::ALL[..6], &DestinationId::HOST_DESTINATIONS);
        for id in DestinationId::ALL {
            assert_eq!(id.index(), id as usize);
            assert_eq!(DestinationId::from_index(id.index()), Some(id));
            assert_eq!(id.metadata().id, id);
        }
        assert_eq!(DestinationId::from_index(DestinationId::COUNT), None);
        assert_eq!(DestinationId::from_index(usize::MAX), None);
    }

    #[test]
    fn metadata_is_indexed_by_destination_id_and_has_exact_labels() {
        let expected = [
            ("Carrier", "Carrier"),
            ("Mod", "Mod"),
            ("Tune", "Tune"),
            ("Octave", "Octave"),
            ("X (st)", "X"),
            ("Y (st)", "Y"),
            ("PW", "PW"),
        ];
        for (index, id) in DestinationId::ALL.into_iter().enumerate() {
            let metadata = id.metadata();
            assert_eq!(metadata.id, id);
            assert_eq!(&DESTINATION_METADATA[id.index()], metadata);
            assert_eq!(
                (metadata.matrix_label, metadata.panel_label),
                expected[index]
            );
        }
    }

    #[test]
    fn support_and_mode_metadata_match_current_destinations() {
        for id in DestinationId::ALL {
            assert!(id.metadata().supports_envelope);
            assert_eq!(
                id.metadata().supports_operator,
                matches!(
                    id,
                    DestinationId::Tune
                        | DestinationId::Octave
                        | DestinationId::X
                        | DestinationId::Y
                        | DestinationId::PulseWidth
                )
            );
        }
        assert_eq!(
            DestinationId::Carrier.metadata().mode,
            ModeApplicability::Any
        );
        assert_eq!(
            DestinationId::Modulator.metadata().mode,
            ModeApplicability::Any
        );
        assert_eq!(
            DestinationId::Tune.metadata().mode,
            ModeApplicability::TuneOctave
        );
        assert_eq!(
            DestinationId::Octave.metadata().mode,
            ModeApplicability::TuneOctave
        );
        assert_eq!(DestinationId::X.metadata().mode, ModeApplicability::Xy);
        assert_eq!(DestinationId::Y.metadata().mode, ModeApplicability::Xy);
    }

    #[test]
    fn bases_amount_units_and_validation_names_match_host_contract() {
        let validation_names = [
            "carrier assignment",
            "modulator assignment",
            "tune assignment",
            "octave assignment",
            "x assignment",
            "y assignment",
            "pulse width assignment",
        ];
        for (id, validation_name) in DestinationId::ALL.into_iter().zip(validation_names) {
            assert_eq!(id.metadata().validation_name, validation_name);
            assert_eq!(
                id.metadata().base.is_none(),
                matches!(id, DestinationId::Carrier | DestinationId::PulseWidth)
            );
        }
        assert_eq!(
            DestinationId::Modulator.metadata().base.unwrap().default,
            1.0
        );
        assert_eq!(DestinationId::Tune.metadata().amount_range, (-128.0, 128.0));
        assert_eq!(DestinationId::Octave.metadata().amount_range, (-1.0, 1.0));
        assert_eq!(DestinationId::X.metadata().amount_range, (-532.0, 532.0));
        assert_eq!(DestinationId::Y.metadata().amount_range, (-532.0, 532.0));
        assert_eq!(
            DestinationId::Carrier.metadata().unit,
            DestinationUnit::Level
        );
        assert_eq!(
            DestinationId::Tune.metadata().processing,
            DestinationProcessing::PitchOffset
        );
        assert_eq!(
            DestinationId::Octave.metadata().processing,
            DestinationProcessing::Blend
        );
        assert_eq!(
            DestinationId::X.metadata().processing,
            DestinationProcessing::SpiralAxis
        );
    }

    #[test]
    fn scalar_processing_covers_destination_kinds_and_preserves_signed_zero() {
        assert_eq!(
            DestinationProcessing::Level.apply_scalar(Some(0.75), -0.25),
            0.5
        );
        let carrier_zero = DestinationProcessing::Level.apply_scalar(None, -0.0);
        assert_eq!(carrier_zero.to_bits(), (-0.0_f32).to_bits());
        assert_eq!(
            DestinationProcessing::Blend.apply_scalar(Some(0.75), 0.5),
            1.0
        );
        assert_eq!(
            DestinationProcessing::Blend.apply_scalar(Some(0.25), -0.5),
            0.0
        );
        assert_eq!(DestinationProcessing::Blend.apply_scalar(None, 1.5), 1.0);
        assert_eq!(DestinationProcessing::Blend.apply_scalar(None, -0.5), 0.0);
        assert_eq!(
            DestinationProcessing::PitchOffset.apply_scalar(Some(12.0), -3.0),
            -3.0
        );
        assert_eq!(
            DestinationProcessing::SpiralAxis.apply_scalar(Some(8.0), 4.0),
            4.0
        );
        #[cfg(test)]
        {
            assert_eq!(DestinationProcessing::Clamp01.apply_scalar(None, 1.5), 1.0);
            assert_eq!(
                DestinationProcessing::Clamp01.apply_scalar(Some(0.8), -0.5),
                0.0
            );
        }
    }

    #[test]
    fn test_destination_has_metadata_and_no_host_presence() {
        let pulse_width = DestinationId::PulseWidth.metadata();
        assert_eq!(pulse_width.id, DestinationId::PulseWidth);
        assert_eq!(pulse_width.matrix_label, "PW");
        assert_eq!(pulse_width.panel_label, "PW");
        assert_eq!(pulse_width.unit, DestinationUnit::Level);
        assert_eq!(pulse_width.amount_range, (-1.0, 1.25));
        assert_eq!(pulse_width.amount_step, 0.01);
        assert_eq!(pulse_width.base, None);
        assert!(pulse_width.supports_envelope);
        assert!(pulse_width.supports_operator);
        assert_eq!(pulse_width.mode, ModeApplicability::Any);
        assert_eq!(pulse_width.processing, DestinationProcessing::Clamp01);
        assert_eq!(pulse_width.validation_name, "pulse width assignment");
        assert!(!DestinationId::HOST_DESTINATIONS.contains(&DestinationId::PulseWidth));
    }

    #[test]
    fn modulation_sources_have_stable_slots_and_reject_invalid_indices() {
        assert_eq!(ModulationSource::COUNT, 8);
        for (slot, source) in ModulationSource::ALL.into_iter().enumerate() {
            assert_eq!(source.slot_index(), Some(slot));
            assert!(
                ModulationSource::ALL[..slot]
                    .iter()
                    .all(|prior| *prior != source)
            );
        }
        assert_eq!(ModulationSource::Envelope(4).slot_index(), None);
        assert_eq!(ModulationSource::Operator(4).slot_index(), None);
        assert_eq!(ModulationSource::Operator(usize::MAX).slot_index(), None);
    }

    #[test]
    fn source_support_delegates_to_destination_metadata() {
        for source in ModulationSource::ALL {
            for destination in DestinationId::ALL {
                let expected = match source {
                    ModulationSource::Envelope(_) => destination.metadata().supports_envelope,
                    ModulationSource::Operator(_) => destination.metadata().supports_operator,
                };
                assert_eq!(source.supports(destination), expected);
            }
        }
        assert!(!ModulationSource::Envelope(ENVELOPE_COUNT).supports(DestinationId::Tune));
        assert!(!ModulationSource::Operator(OPERATOR_COUNT).supports(DestinationId::Tune));
        assert!(!ModulationSource::Envelope(usize::MAX).supports(DestinationId::Carrier));
    }
}
