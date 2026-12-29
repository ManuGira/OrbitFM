mod parameters;

#[cfg(all(debug_assertions, feature = "standalone", feature = "debug-sequencer"))]
pub use parameters::enable_standalone_debug_sequencer;
pub use parameters::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFmParams, OrbitFmParamsParamId,
};

use std::sync::Arc;

use truce::params::FloatParamReadF32;
use truce::prelude::{
    AudioBuffer, AudioConfig, BusLayout, Editor, EventList, PluginLogic, ProcessContext,
    ProcessStatus,
};

use crate::dsp::{destination::DestinationId, envelope::EnvParam, envelope_config::EnvelopeConfig};
use crate::dsp::{
    operator_pitch::{OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchSetting, PitchReference},
    operator_routing::OperatorRoutingMatrix,
};
use crate::engine::SynthEngine;
use crate::operator_coordinates::CoordinateMode;
use crate::spiral::SPIRAL_MAX_RADIUS;

pub struct OrbitFm;

fn envelope_config(params: &OrbitFmParams) -> EnvelopeConfig {
    let param = |attack: &truce::prelude::FloatParam,
                 decay: &truce::prelude::FloatParam,
                 sustain: &truce::prelude::FloatParam,
                 release: &truce::prelude::FloatParam| EnvParam {
        attack_s: attack.read(),
        decay_s: decay.read(),
        sustain: sustain.read(),
        release_s: release.read(),
    };
    let mut config = EnvelopeConfig::default();
    config.params = [
        param(
            &params.env0_attack,
            &params.env0_decay,
            &params.env0_sustain,
            &params.env0_release,
        ),
        param(
            &params.env1_attack,
            &params.env1_decay,
            &params.env1_sustain,
            &params.env1_release,
        ),
        param(
            &params.env2_attack,
            &params.env2_decay,
            &params.env2_sustain,
            &params.env2_release,
        ),
        param(
            &params.env3_attack,
            &params.env3_decay,
            &params.env3_sustain,
            &params.env3_release,
        ),
    ];
    macro_rules! assign {
        ($operator:literal, $destination:expr, [$($field:expr),+ $(,)?]) => {
            for (envelope, field) in [$(&$field),+].into_iter().enumerate() {
                config.set_amount(envelope, $operator, $destination, field.read());
            }
        };
    }

    assign!(
        0,
        DestinationId::Carrier,
        [
            params.env0_op0_carrier,
            params.env1_op0_carrier,
            params.env2_op0_carrier,
            params.env3_op0_carrier
        ]
    );
    assign!(
        1,
        DestinationId::Carrier,
        [
            params.env0_op1_carrier,
            params.env1_op1_carrier,
            params.env2_op1_carrier,
            params.env3_op1_carrier
        ]
    );
    assign!(
        2,
        DestinationId::Carrier,
        [
            params.env0_op2_carrier,
            params.env1_op2_carrier,
            params.env2_op2_carrier,
            params.env3_op2_carrier
        ]
    );
    assign!(
        3,
        DestinationId::Carrier,
        [
            params.env0_op3_carrier,
            params.env1_op3_carrier,
            params.env2_op3_carrier,
            params.env3_op3_carrier
        ]
    );
    assign!(
        0,
        DestinationId::Modulator,
        [
            params.env0_op0_modulator,
            params.env1_op0_modulator,
            params.env2_op0_modulator,
            params.env3_op0_modulator
        ]
    );
    assign!(
        1,
        DestinationId::Modulator,
        [
            params.env0_op1_modulator,
            params.env1_op1_modulator,
            params.env2_op1_modulator,
            params.env3_op1_modulator
        ]
    );
    assign!(
        2,
        DestinationId::Modulator,
        [
            params.env0_op2_modulator,
            params.env1_op2_modulator,
            params.env2_op2_modulator,
            params.env3_op2_modulator
        ]
    );
    assign!(
        3,
        DestinationId::Modulator,
        [
            params.env0_op3_modulator,
            params.env1_op3_modulator,
            params.env2_op3_modulator,
            params.env3_op3_modulator
        ]
    );
    assign!(
        0,
        DestinationId::Tune,
        [
            params.env0_op0_tune,
            params.env1_op0_tune,
            params.env2_op0_tune,
            params.env3_op0_tune
        ]
    );
    assign!(
        1,
        DestinationId::Tune,
        [
            params.env0_op1_tune,
            params.env1_op1_tune,
            params.env2_op1_tune,
            params.env3_op1_tune
        ]
    );
    assign!(
        2,
        DestinationId::Tune,
        [
            params.env0_op2_tune,
            params.env1_op2_tune,
            params.env2_op2_tune,
            params.env3_op2_tune
        ]
    );
    assign!(
        3,
        DestinationId::Tune,
        [
            params.env0_op3_tune,
            params.env1_op3_tune,
            params.env2_op3_tune,
            params.env3_op3_tune
        ]
    );
    assign!(
        0,
        DestinationId::Octave,
        [
            params.env0_op0_octave,
            params.env1_op0_octave,
            params.env2_op0_octave,
            params.env3_op0_octave
        ]
    );
    assign!(
        1,
        DestinationId::Octave,
        [
            params.env0_op1_octave,
            params.env1_op1_octave,
            params.env2_op1_octave,
            params.env3_op1_octave
        ]
    );
    assign!(
        2,
        DestinationId::Octave,
        [
            params.env0_op2_octave,
            params.env1_op2_octave,
            params.env2_op2_octave,
            params.env3_op2_octave
        ]
    );
    assign!(
        3,
        DestinationId::Octave,
        [
            params.env0_op3_octave,
            params.env1_op3_octave,
            params.env2_op3_octave,
            params.env3_op3_octave
        ]
    );
    assign!(
        0,
        DestinationId::X,
        [
            params.env0_op0_x,
            params.env1_op0_x,
            params.env2_op0_x,
            params.env3_op0_x
        ]
    );
    assign!(
        1,
        DestinationId::X,
        [
            params.env0_op1_x,
            params.env1_op1_x,
            params.env2_op1_x,
            params.env3_op1_x
        ]
    );
    assign!(
        2,
        DestinationId::X,
        [
            params.env0_op2_x,
            params.env1_op2_x,
            params.env2_op2_x,
            params.env3_op2_x
        ]
    );
    assign!(
        3,
        DestinationId::X,
        [
            params.env0_op3_x,
            params.env1_op3_x,
            params.env2_op3_x,
            params.env3_op3_x
        ]
    );
    assign!(
        0,
        DestinationId::Y,
        [
            params.env0_op0_y,
            params.env1_op0_y,
            params.env2_op0_y,
            params.env3_op0_y
        ]
    );
    assign!(
        1,
        DestinationId::Y,
        [
            params.env0_op1_y,
            params.env1_op1_y,
            params.env2_op1_y,
            params.env3_op1_y
        ]
    );
    assign!(
        2,
        DestinationId::Y,
        [
            params.env0_op2_y,
            params.env1_op2_y,
            params.env2_op2_y,
            params.env3_op2_y
        ]
    );
    assign!(
        3,
        DestinationId::Y,
        [
            params.env0_op3_y,
            params.env1_op3_y,
            params.env2_op3_y,
            params.env3_op3_y
        ]
    );
    config
}

fn routing_matrix(params: &OrbitFmParams) -> OperatorRoutingMatrix {
    let mut matrix = OperatorRoutingMatrix::default();
    macro_rules! route {
        ($source:literal, $destination:expr, [$($field:expr),+ $(,)?]) => {
            for (operator, field) in [$(&$field),+].into_iter().enumerate() {
                matrix.set_amount($source, operator, $destination, field.read());
            }
        };
    }
    route!(
        0,
        DestinationId::Tune,
        [
            params.route_0_to_0_tune,
            params.route_0_to_1_tune,
            params.route_0_to_2_tune,
            params.route_0_to_3_tune
        ]
    );
    route!(
        1,
        DestinationId::Tune,
        [
            params.route_1_to_0_tune,
            params.route_1_to_1_tune,
            params.route_1_to_2_tune,
            params.route_1_to_3_tune
        ]
    );
    route!(
        2,
        DestinationId::Tune,
        [
            params.route_2_to_0_tune,
            params.route_2_to_1_tune,
            params.route_2_to_2_tune,
            params.route_2_to_3_tune
        ]
    );
    route!(
        3,
        DestinationId::Tune,
        [
            params.route_3_to_0_tune,
            params.route_3_to_1_tune,
            params.route_3_to_2_tune,
            params.route_3_to_3_tune
        ]
    );
    route!(
        0,
        DestinationId::Octave,
        [
            params.route_0_to_0_octave,
            params.route_0_to_1_octave,
            params.route_0_to_2_octave,
            params.route_0_to_3_octave
        ]
    );
    route!(
        1,
        DestinationId::Octave,
        [
            params.route_1_to_0_octave,
            params.route_1_to_1_octave,
            params.route_1_to_2_octave,
            params.route_1_to_3_octave
        ]
    );
    route!(
        2,
        DestinationId::Octave,
        [
            params.route_2_to_0_octave,
            params.route_2_to_1_octave,
            params.route_2_to_2_octave,
            params.route_2_to_3_octave
        ]
    );
    route!(
        3,
        DestinationId::Octave,
        [
            params.route_3_to_0_octave,
            params.route_3_to_1_octave,
            params.route_3_to_2_octave,
            params.route_3_to_3_octave
        ]
    );
    route!(
        0,
        DestinationId::X,
        [
            params.route_0_to_0_x,
            params.route_0_to_1_x,
            params.route_0_to_2_x,
            params.route_0_to_3_x
        ]
    );
    route!(
        1,
        DestinationId::X,
        [
            params.route_1_to_0_x,
            params.route_1_to_1_x,
            params.route_1_to_2_x,
            params.route_1_to_3_x
        ]
    );
    route!(
        2,
        DestinationId::X,
        [
            params.route_2_to_0_x,
            params.route_2_to_1_x,
            params.route_2_to_2_x,
            params.route_2_to_3_x
        ]
    );
    route!(
        3,
        DestinationId::X,
        [
            params.route_3_to_0_x,
            params.route_3_to_1_x,
            params.route_3_to_2_x,
            params.route_3_to_3_x
        ]
    );
    route!(
        0,
        DestinationId::Y,
        [
            params.route_0_to_0_y,
            params.route_0_to_1_y,
            params.route_0_to_2_y,
            params.route_0_to_3_y
        ]
    );
    route!(
        1,
        DestinationId::Y,
        [
            params.route_1_to_0_y,
            params.route_1_to_1_y,
            params.route_1_to_2_y,
            params.route_1_to_3_y
        ]
    );
    route!(
        2,
        DestinationId::Y,
        [
            params.route_2_to_0_y,
            params.route_2_to_1_y,
            params.route_2_to_2_y,
            params.route_2_to_3_y
        ]
    );
    route!(
        3,
        DestinationId::Y,
        [
            params.route_3_to_0_y,
            params.route_3_to_1_y,
            params.route_3_to_2_y,
            params.route_3_to_3_y
        ]
    );
    matrix
}

fn modulator_amplitudes(params: &OrbitFmParams) -> [f32; OPERATOR_COUNT] {
    [
        params.modulator_amplitude_0.read(),
        params.modulator_amplitude_1.read(),
        params.modulator_amplitude_2.read(),
        params.modulator_amplitude_3.read(),
    ]
}

fn octave_ups(params: &OrbitFmParams) -> [f32; OPERATOR_COUNT] {
    [
        params.octave_up_0.read(),
        params.octave_up_1.read(),
        params.octave_up_2.read(),
        params.octave_up_3.read(),
    ]
}

pub(crate) fn operator_pitch_config(params: &OrbitFmParams) -> OperatorPitchConfig {
    let setting = |reference: OperatorPitchReference,
                   mode: OperatorCoordinateMode,
                   tune_pitch,
                   xy_x: f32,
                   xy_y: f32| {
        OperatorPitchSetting {
            reference: match reference {
                OperatorPitchReference::MidiNote => PitchReference::MidiNote,
                OperatorPitchReference::Constant60 => PitchReference::Constant60,
                OperatorPitchReference::Operator0 => PitchReference::Operator(0),
                OperatorPitchReference::Operator1 => PitchReference::Operator(1),
                OperatorPitchReference::Operator2 => PitchReference::Operator(2),
                OperatorPitchReference::Operator3 => PitchReference::Operator(3),
                OperatorPitchReference::Center => PitchReference::Center,
            },
            tune_pitch,
            coordinate_mode: match mode {
                OperatorCoordinateMode::TuneOctave => CoordinateMode::TuneOctave,
                OperatorCoordinateMode::Xy => CoordinateMode::Xy,
            },
            xy_positions: [
                (xy_x + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (xy_y + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ],
        }
    };
    OperatorPitchConfig {
        operators: [
            setting(
                params.pitch_reference_0.value(),
                params.coordinate_mode_0.value(),
                params.tune_pitch_0.read(),
                params.xy_x_0.read(),
                params.xy_y_0.read(),
            ),
            setting(
                params.pitch_reference_1.value(),
                params.coordinate_mode_1.value(),
                params.tune_pitch_1.read(),
                params.xy_x_1.read(),
                params.xy_y_1.read(),
            ),
            setting(
                params.pitch_reference_2.value(),
                params.coordinate_mode_2.value(),
                params.tune_pitch_2.read(),
                params.xy_x_2.read(),
                params.xy_y_2.read(),
            ),
            setting(
                params.pitch_reference_3.value(),
                params.coordinate_mode_3.value(),
                params.tune_pitch_3.read(),
                params.xy_x_3.read(),
                params.xy_y_3.read(),
            ),
        ],
    }
}

impl PluginLogic for OrbitFm {
    type Params = OrbitFmParams;
    type DspState = SynthEngine;

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        state.reset(config);
        params.pitch_snapshot.clear();
        params.scope.clear();
    }

    fn process(
        state: &mut Self::DspState,
        params: &Self::Params,
        buffer: &mut AudioBuffer,
        events: &EventList,
        _context: &mut ProcessContext,
    ) -> ProcessStatus {
        let mut next_event = 0;
        let num_samples = buffer.num_samples();
        #[cfg(debug_assertions)]
        let sequencer_enabled = params
            .debug_sequencer_enabled
            .load(std::sync::atomic::Ordering::Relaxed);

        // Settings and assignments change only at block boundaries.
        let _ = state.set_envelope_config(envelope_config(params));
        let _ = state.set_routing_matrix(routing_matrix(params));
        let _ = state.set_modulator_amplitudes(modulator_amplitudes(params));
        let _ = state.set_octave_ups(octave_ups(params));
        let _ = state.set_pitch_config(operator_pitch_config(params));

        for sample_index in 0..num_samples {
            while let Some(event) = events.get(next_event) {
                if event.sample_offset as usize > sample_index {
                    break;
                }
                state.handle_event(&event.body);
                next_event += 1;
            }

            #[cfg(debug_assertions)]
            state.advance_debug_sequencer(sequencer_enabled);

            let sample = state.next_sample() * params.master_volume.read();
            let [op0, op1, op2, op3] = state.scope_raw_signals();
            params.scope.push([op0, op1, op2, op3, sample]);
            for channel in 0..buffer.num_output_channels() {
                buffer.output(channel)[sample_index] = sample;
            }
        }

        while let Some(event) = events.get(next_event) {
            state.handle_event(&event.body);
            next_event += 1;
        }

        state.publish_pitch_snapshot(&params.pitch_snapshot);
        ProcessStatus::Normal
    }

    fn bus_layouts() -> Vec<BusLayout> {
        BusLayout::stereo_and_mono_output()
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        crate::gui::editor(params)
    }
}

#[cfg(test)]
mod tests {
    use super::envelope_config;
    use crate::dsp::destination::DestinationId;
    use crate::plugin::OrbitFmParams;

    #[test]
    fn fourth_envelope_host_parameters_reach_the_dsp_config() {
        let params = OrbitFmParams::default();
        params.env3_attack.set_value(0.25);
        params.env3_op2_carrier.set_value(-0.5);
        params.env3_op1_modulator.set_value(0.75);
        params.env3_op0_tune.set_value(12.0);
        params.env3_op3_octave.set_value(-0.25);
        params.env3_op1_x.set_value(-300.5);
        params.env2_op2_y.set_value(532.0);

        let config = envelope_config(&params);

        assert_eq!(config.params[3].attack_s, 0.25);
        assert_eq!(config.amount(3, 2, DestinationId::Carrier), -0.5);
        assert_eq!(config.amount(3, 1, DestinationId::Modulator), 0.75);
        assert_eq!(config.amount(3, 0, DestinationId::Tune), 12.0);
        assert_eq!(config.amount(3, 3, DestinationId::Octave), -0.25);
        assert_eq!(config.amount(3, 1, DestinationId::X), -300.5);
        assert_eq!(config.amount(2, 2, DestinationId::Y), 532.0);
        assert_eq!(config.amount(3, 0, DestinationId::X), 0.0);
        assert_eq!(config.amount(3, 1, DestinationId::Tune), 0.0);
    }
}
