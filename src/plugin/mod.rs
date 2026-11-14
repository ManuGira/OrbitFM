mod parameters;

pub use parameters::{OrbitFmParams, OrbitFmParamsParamId};

use std::sync::Arc;

use truce::params::FloatParamReadF32;
use truce::prelude::{
    AudioBuffer, AudioConfig, BusLayout, Editor, EventList, PluginLogic, ProcessContext,
    ProcessStatus,
};

use crate::dsp::{envelope::EnvParam, envelope_config::EnvelopeConfig};
use crate::dsp::{lfo::LfoParam, lfo_config::LfoConfig};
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
            [params.env0_op0.value(), params.env1_op0.value()],
            [params.env0_op1.value(), params.env1_op1.value()],
            [params.env0_op2.value(), params.env1_op2.value()],
            [params.env0_op3.value(), params.env1_op3.value()],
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
            [params.lfo0_op0.value(), params.lfo1_op0.value()],
            [params.lfo0_op1.value(), params.lfo1_op1.value()],
            [params.lfo0_op2.value(), params.lfo1_op2.value()],
            [params.lfo0_op3.value(), params.lfo1_op3.value()],
        ],
    }
}

impl PluginLogic for OrbitFm {
    type Params = OrbitFmParams;
    type DspState = SynthEngine;

    fn reset(state: &mut Self::DspState, _params: &Self::Params, config: &AudioConfig) {
        state.reset(config);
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

        ProcessStatus::Normal
    }

    fn bus_layouts() -> Vec<BusLayout> {
        BusLayout::stereo_and_mono_output()
    }

    fn editor(params: Arc<Self::Params>) -> Box<dyn Editor> {
        crate::gui::editor(params)
    }
}
