use crate::operator_coordinates::CoordinateMode;

use super::destination::DestinationId;

pub(crate) const TUNE_OCTAVE_DESTINATIONS: &[DestinationId] = &[
    DestinationId::Tune,
    DestinationId::Octave,
    DestinationId::Carrier,
    DestinationId::Modulator,
];

pub(crate) const XY_DESTINATIONS: &[DestinationId] = &[
    DestinationId::X,
    DestinationId::Y,
    DestinationId::Carrier,
    DestinationId::Modulator,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperatorKind {
    Sine,
}

impl OperatorKind {
    pub(crate) const fn destinations(self, mode: CoordinateMode) -> &'static [DestinationId] {
        match (self, mode) {
            (Self::Sine, CoordinateMode::TuneOctave) => TUNE_OCTAVE_DESTINATIONS,
            (Self::Sine, CoordinateMode::Xy) => XY_DESTINATIONS,
        }
    }

    pub(crate) const fn pitch_destinations(self, mode: CoordinateMode) -> [DestinationId; 2] {
        match (self, mode) {
            (Self::Sine, CoordinateMode::TuneOctave) => {
                [DestinationId::Tune, DestinationId::Octave]
            }
            (Self::Sine, CoordinateMode::Xy) => [DestinationId::X, DestinationId::Y],
        }
    }
}
