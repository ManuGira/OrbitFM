pub(crate) mod bindings;
mod parameters;

#[cfg(all(debug_assertions, feature = "standalone", feature = "debug-sequencer"))]
pub use parameters::enable_standalone_debug_sequencer;
pub use parameters::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFmParams, OrbitFmParamsParamId,
};

use std::sync::Arc;

use truce::params::FloatParamReadF32;
use truce::prelude::{
    AudioBuffer, AudioConfig, BusLayout, Editor, EventList, InitContext, PluginLogic,
    ProcessContext, ProcessStatus,
};

use crate::dsp::envelope_config::EnvelopeConfig;
use crate::dsp::{
    operator_pitch::{OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchSetting, PitchReference},
    operator_routing::OperatorRoutingMatrix,
};
use crate::engine::SynthEngine;
use crate::operator_coordinates::CoordinateMode;
use crate::spiral::SPIRAL_MAX_RADIUS;

pub struct OrbitFm;

fn envelope_config(params: &OrbitFmParams) -> EnvelopeConfig {
    bindings::envelope_config(params)
}

fn routing_matrix(params: &OrbitFmParams) -> OperatorRoutingMatrix {
    bindings::routing_matrix(params)
}

fn snap_xy_smoothers(params: &OrbitFmParams) {
    let xy_params = [
        &params.xy_x_0,
        &params.xy_y_0,
        &params.xy_x_1,
        &params.xy_y_1,
        &params.xy_x_2,
        &params.xy_y_2,
        &params.xy_x_3,
        &params.xy_y_3,
    ];
    for param in xy_params {
        param.smoother.snap(param.raw_target());
    }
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
                params.xy_x_0.value(),
                params.xy_y_0.value(),
            ),
            setting(
                params.pitch_reference_1.value(),
                params.coordinate_mode_1.value(),
                params.tune_pitch_1.read(),
                params.xy_x_1.value(),
                params.xy_y_1.value(),
            ),
            setting(
                params.pitch_reference_2.value(),
                params.coordinate_mode_2.value(),
                params.tune_pitch_2.read(),
                params.xy_x_2.value(),
                params.xy_y_2.value(),
            ),
            setting(
                params.pitch_reference_3.value(),
                params.coordinate_mode_3.value(),
                params.tune_pitch_3.read(),
                params.xy_x_3.value(),
                params.xy_y_3.value(),
            ),
        ],
    }
}

impl PluginLogic for OrbitFm {
    type Params = OrbitFmParams;
    type DspState = SynthEngine;

    fn init(params: &OrbitFmParams, _cx: &InitContext) -> SynthEngine {
        snap_xy_smoothers(params);
        SynthEngine::default()
    }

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

        let mut prev_xy_positions = [
            [
                (params.xy_x_0.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (params.xy_y_0.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ],
            [
                (params.xy_x_1.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (params.xy_y_1.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ],
            [
                (params.xy_x_2.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (params.xy_y_2.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ],
            [
                (params.xy_x_3.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                (params.xy_y_3.current() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
            ],
        ];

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

            let xy_positions = [
                [
                    (params.xy_x_0.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                    (params.xy_y_0.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                ],
                [
                    (params.xy_x_1.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                    (params.xy_y_1.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                ],
                [
                    (params.xy_x_2.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                    (params.xy_y_2.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                ],
                [
                    (params.xy_x_3.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                    (params.xy_y_3.read() + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
                ],
            ];
            let xy_moving_mask = xy_positions
                .iter()
                .zip(prev_xy_positions.iter())
                .enumerate()
                .fold(0u8, |mask, (index, (current, previous))| {
                    if current != previous {
                        mask | (1 << index)
                    } else {
                        mask
                    }
                });
            prev_xy_positions = xy_positions;

            let sample = state.next_sample_with_xy_positions(&xy_positions, xy_moving_mask)
                * params.master_volume.read();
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
