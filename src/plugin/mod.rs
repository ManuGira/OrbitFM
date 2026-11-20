mod parameters;

pub use parameters::{OperatorPitchReference, OrbitFmParams, OrbitFmParamsParamId};

use std::sync::Arc;

use truce::params::FloatParamReadF32;
use truce::prelude::{
    AudioBuffer, AudioConfig, BusLayout, Editor, EventList, PluginLogic, ProcessContext,
    ProcessStatus,
};

use crate::dsp::{envelope::EnvParam, envelope_config::EnvelopeConfig};
use crate::dsp::{lfo::LfoParam, lfo_config::LfoConfig};
use crate::dsp::{
    operator_pitch::{OPERATOR_COUNT, OperatorPitchConfig, OperatorPitchSetting, PitchReference},
    operator_routing::OperatorRoutingMatrix,
};
use crate::engine::SynthEngine;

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
    EnvelopeConfig {
        params: [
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
        ],
        assignments: [
            [params.env0_op0.read(), params.env1_op0.read()],
            [params.env0_op1.read(), params.env1_op1.read()],
            [params.env0_op2.read(), params.env1_op2.read()],
            [params.env0_op3.read(), params.env1_op3.read()],
        ],
    }
}

fn lfo_config(params: &OrbitFmParams) -> LfoConfig {
    LfoConfig {
        params: [
            LfoParam {
                rate_hz: params.lfo0_rate.read(),
                depth: params.lfo0_depth.read(),
            },
            LfoParam {
                rate_hz: params.lfo1_rate.read(),
                depth: params.lfo1_depth.read(),
            },
        ],
        assignments: [
            [params.lfo0_op0.read(), params.lfo1_op0.read()],
            [params.lfo0_op1.read(), params.lfo1_op1.read()],
            [params.lfo0_op2.read(), params.lfo1_op2.read()],
            [params.lfo0_op3.read(), params.lfo1_op3.read()],
        ],
    }
}

fn routing_matrix(params: &OrbitFmParams) -> OperatorRoutingMatrix {
    OperatorRoutingMatrix {
        routes: [
            [
                params.route_0_to_0.read(),
                params.route_0_to_1.read(),
                params.route_0_to_2.read(),
                params.route_0_to_3.read(),
            ],
            [
                params.route_1_to_0.read(),
                params.route_1_to_1.read(),
                params.route_1_to_2.read(),
                params.route_1_to_3.read(),
            ],
            [
                params.route_2_to_0.read(),
                params.route_2_to_1.read(),
                params.route_2_to_2.read(),
                params.route_2_to_3.read(),
            ],
            [
                params.route_3_to_0.read(),
                params.route_3_to_1.read(),
                params.route_3_to_2.read(),
                params.route_3_to_3.read(),
            ],
        ],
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
    let setting = |reference: OperatorPitchReference, tune_pitch| OperatorPitchSetting {
        reference: match reference {
            OperatorPitchReference::MidiNote => PitchReference::MidiNote,
            OperatorPitchReference::Constant60 => PitchReference::Constant60,
            OperatorPitchReference::Operator0 => PitchReference::Operator(0),
            OperatorPitchReference::Operator1 => PitchReference::Operator(1),
            OperatorPitchReference::Operator2 => PitchReference::Operator(2),
            OperatorPitchReference::Operator3 => PitchReference::Operator(3),
        },
        tune_pitch,
    };
    OperatorPitchConfig {
        operators: [
            setting(params.pitch_reference_0.value(), params.tune_pitch_0.read()),
            setting(params.pitch_reference_1.value(), params.tune_pitch_1.read()),
            setting(params.pitch_reference_2.value(), params.tune_pitch_2.read()),
            setting(params.pitch_reference_3.value(), params.tune_pitch_3.read()),
        ],
    }
}

fn carrier_amplitudes(params: &OrbitFmParams) -> [f32; OPERATOR_COUNT] {
    [
        params.carrier_amplitude_0.read(),
        params.carrier_amplitude_1.read(),
        params.carrier_amplitude_2.read(),
        params.carrier_amplitude_3.read(),
    ]
}

impl PluginLogic for OrbitFm {
    type Params = OrbitFmParams;
    type DspState = SynthEngine;

    fn reset(state: &mut Self::DspState, params: &Self::Params, config: &AudioConfig) {
        state.reset(config);
        params.pitch_snapshot.clear();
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

        // Settings and assignments change only at block boundaries.
        let _ = state.set_envelope_config(envelope_config(params));
        let _ = state.set_lfo_config(lfo_config(params));
        let _ = state.set_routing_matrix(routing_matrix(params));
        let _ = state.set_modulator_amplitudes(modulator_amplitudes(params));
        let _ = state.set_octave_ups(octave_ups(params));
        let _ = state.set_pitch_config(operator_pitch_config(params));
        let _ = state.set_carrier_amplitudes(carrier_amplitudes(params));

        for sample_index in 0..num_samples {
            while let Some(event) = events.get(next_event) {
                if event.sample_offset as usize > sample_index {
                    break;
                }
                state.handle_event(&event.body);
                next_event += 1;
            }

            let sample = state.next_sample() * params.master_volume.read();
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
