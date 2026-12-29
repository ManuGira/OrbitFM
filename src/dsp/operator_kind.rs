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

#[cfg(test)]
pub(crate) const PULSE_DESTINATIONS: &[DestinationId] = &[
    DestinationId::Tune,
    DestinationId::PulseWidth,
    DestinationId::Carrier,
    DestinationId::Modulator,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperatorKind {
    Sine,
    #[cfg(test)]
    Pulse,
}

impl OperatorKind {
    pub(crate) const fn destinations(self, mode: CoordinateMode) -> &'static [DestinationId] {
        match (self, mode) {
            (Self::Sine, CoordinateMode::TuneOctave) => TUNE_OCTAVE_DESTINATIONS,
            (Self::Sine, CoordinateMode::Xy) => XY_DESTINATIONS,
            #[cfg(test)]
            (Self::Pulse, _) => PULSE_DESTINATIONS,
        }
    }

    /// Pitch coordinate destinations for kinds whose signal has pitch.
    ///
    /// `None` is reserved for a future unpitched kind; none is implemented in
    /// this increment.
    pub(crate) const fn pitch_destinations(
        self,
        mode: CoordinateMode,
    ) -> Option<[DestinationId; 2]> {
        match (self, mode) {
            (Self::Sine, CoordinateMode::TuneOctave) => {
                Some([DestinationId::Tune, DestinationId::Octave])
            }
            (Self::Sine, CoordinateMode::Xy) => Some([DestinationId::X, DestinationId::Y]),
            #[cfg(test)]
            (Self::Pulse, _) => Some([DestinationId::Tune, DestinationId::Octave]),
        }
    }

    pub(crate) fn matrix_destinations(self, mode: CoordinateMode) -> [DestinationId; 4] {
        #[cfg(test)]
        if self == Self::Pulse {
            return [
                DestinationId::Carrier,
                DestinationId::Modulator,
                DestinationId::Tune,
                DestinationId::PulseWidth,
            ];
        }
        let mut coordinates = [DestinationId::Tune; 2];
        let mut count = 0;
        for destination in [
            DestinationId::Tune,
            DestinationId::Octave,
            DestinationId::X,
            DestinationId::Y,
        ] {
            if destination.metadata().mode.applies_to(mode) {
                assert!(count < coordinates.len(), "mode has too many coordinates");
                coordinates[count] = destination;
                count += 1;
            }
        }
        assert_eq!(count, coordinates.len(), "mode must have two coordinates");
        if let Some(pitch_destinations) = self.pitch_destinations(mode) {
            assert_eq!(
                coordinates, pitch_destinations,
                "operator pitch destinations must match metadata mode filtering"
            );
        }
        [
            DestinationId::Carrier,
            DestinationId::Modulator,
            coordinates[0],
            coordinates[1],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_destinations_keep_levels_then_mode_specific_coordinates() {
        assert_eq!(
            OperatorKind::Sine.matrix_destinations(CoordinateMode::TuneOctave),
            [
                DestinationId::Carrier,
                DestinationId::Modulator,
                DestinationId::Tune,
                DestinationId::Octave,
            ]
        );
        assert_eq!(
            OperatorKind::Sine.matrix_destinations(CoordinateMode::Xy),
            [
                DestinationId::Carrier,
                DestinationId::Modulator,
                DestinationId::X,
                DestinationId::Y,
            ]
        );
    }
}
