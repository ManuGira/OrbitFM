use std::sync::Arc;

use truce::prelude::{EnumParam, FloatParam, ParamEnum, Params};

use crate::visualization::PitchSnapshot;

#[derive(Debug, ParamEnum)]
pub enum OperatorPitchReference {
    #[name = "MIDI note"]
    MidiNote,
    #[name = "Constant 60"]
    Constant60,
    #[name = "Operator 0"]
    Operator0,
    #[name = "Operator 1"]
    Operator1,
    #[name = "Operator 2"]
    Operator2,
    #[name = "Operator 3"]
    Operator3,
}

#[derive(Params)]
pub struct OrbitFmParams {
    #[skip]
    pub pitch_snapshot: Arc<PitchSnapshot>,

    #[param(
        name = "Master Volume",
        short_name = "Volume",
        range = "linear(0, 1)",
        default = 0.7,
        smooth = "exp(5)"
    )]
    pub master_volume: FloatParam,

    // Envelope 0 parameters
    #[param(
        name = "Envelope 0 Attack",
        short_name = "Env0 A",
        range = "linear(0.001, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env0_attack: FloatParam,

    #[param(
        name = "Envelope 0 Decay",
        short_name = "Env0 D",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env0_decay: FloatParam,

    #[param(
        name = "Envelope 0 Sustain",
        short_name = "Env0 S",
        range = "linear(0, 1)",
        default = 0.7
    )]
    pub env0_sustain: FloatParam,

    #[param(
        name = "Envelope 0 Release",
        short_name = "Env0 R",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env0_release: FloatParam,

    // Envelope 1 parameters
    #[param(
        name = "Envelope 1 Attack",
        short_name = "Env1 A",
        range = "linear(0.001, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env1_attack: FloatParam,

    #[param(
        name = "Envelope 1 Decay",
        short_name = "Env1 D",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env1_decay: FloatParam,

    #[param(
        name = "Envelope 1 Sustain",
        short_name = "Env1 S",
        range = "linear(0, 1)",
        default = 0.7
    )]
    pub env1_sustain: FloatParam,

    #[param(
        name = "Envelope 1 Release",
        short_name = "Env1 R",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env1_release: FloatParam,

    // LFO source controls
    #[param(
        name = "LFO 0 Rate",
        short_name = "LFO0 Rate",
        range = "linear(0.01, 20)",
        default = 1.0,
        unit = "Hz"
    )]
    pub lfo0_rate: FloatParam,

    #[param(
        name = "LFO 0 Depth",
        short_name = "LFO0 Depth",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub lfo0_depth: FloatParam,

    #[param(
        name = "LFO 1 Rate",
        short_name = "LFO1 Rate",
        range = "linear(0.01, 20)",
        default = 1.0,
        unit = "Hz"
    )]
    pub lfo1_rate: FloatParam,

    #[param(
        name = "LFO 1 Depth",
        short_name = "LFO1 Depth",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub lfo1_depth: FloatParam,

    // Envelope-to-operator assignment weights.
    #[param(
        name = "Envelope 0 to Operator 0",
        short_name = "E0>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op0: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 1",
        short_name = "E0>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op1: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 2",
        short_name = "E0>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op2: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 3",
        short_name = "E0>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op3: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 0",
        short_name = "E1>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op0: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 1",
        short_name = "E1>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op1: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 2",
        short_name = "E1>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op2: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 3",
        short_name = "E1>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op3: FloatParam,

    #[param(
        name = "LFO 0 to Operator 0",
        short_name = "L0>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo0_op0: FloatParam,

    #[param(
        name = "LFO 0 to Operator 1",
        short_name = "L0>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo0_op1: FloatParam,

    #[param(
        name = "LFO 0 to Operator 2",
        short_name = "L0>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo0_op2: FloatParam,

    #[param(
        name = "LFO 0 to Operator 3",
        short_name = "L0>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo0_op3: FloatParam,

    #[param(
        name = "LFO 1 to Operator 0",
        short_name = "L1>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo1_op0: FloatParam,

    #[param(
        name = "LFO 1 to Operator 1",
        short_name = "L1>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo1_op1: FloatParam,

    #[param(
        name = "LFO 1 to Operator 2",
        short_name = "L1>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo1_op2: FloatParam,

    #[param(
        name = "LFO 1 to Operator 3",
        short_name = "L1>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub lfo1_op3: FloatParam,

    #[param(
        name = "Operator 0 Modulator Amplitude",
        short_name = "Op0 Mod",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub modulator_amplitude_0: FloatParam,

    #[param(
        name = "Operator 1 Modulator Amplitude",
        short_name = "Op1 Mod",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub modulator_amplitude_1: FloatParam,

    #[param(
        name = "Operator 2 Modulator Amplitude",
        short_name = "Op2 Mod",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub modulator_amplitude_2: FloatParam,

    #[param(
        name = "Operator 3 Modulator Amplitude",
        short_name = "Op3 Mod",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub modulator_amplitude_3: FloatParam,

    #[param(
        name = "Operator 0 to Operator 0",
        short_name = "Op0>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_0: FloatParam,
    #[param(
        name = "Operator 0 to Operator 1",
        short_name = "Op0>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_1: FloatParam,
    #[param(
        name = "Operator 0 to Operator 2",
        short_name = "Op0>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_2: FloatParam,
    #[param(
        name = "Operator 0 to Operator 3",
        short_name = "Op0>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_3: FloatParam,
    #[param(
        name = "Operator 1 to Operator 0",
        short_name = "Op1>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_0: FloatParam,
    #[param(
        name = "Operator 1 to Operator 1",
        short_name = "Op1>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_1: FloatParam,
    #[param(
        name = "Operator 1 to Operator 2",
        short_name = "Op1>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_2: FloatParam,
    #[param(
        name = "Operator 1 to Operator 3",
        short_name = "Op1>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_3: FloatParam,
    #[param(
        name = "Operator 2 to Operator 0",
        short_name = "Op2>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_0: FloatParam,
    #[param(
        name = "Operator 2 to Operator 1",
        short_name = "Op2>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_1: FloatParam,
    #[param(
        name = "Operator 2 to Operator 2",
        short_name = "Op2>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_2: FloatParam,
    #[param(
        name = "Operator 2 to Operator 3",
        short_name = "Op2>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_3: FloatParam,
    #[param(
        name = "Operator 3 to Operator 0",
        short_name = "Op3>Op0",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_0: FloatParam,
    #[param(
        name = "Operator 3 to Operator 1",
        short_name = "Op3>Op1",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_1: FloatParam,
    #[param(
        name = "Operator 3 to Operator 2",
        short_name = "Op3>Op2",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_2: FloatParam,
    #[param(
        name = "Operator 3 to Operator 3",
        short_name = "Op3>Op3",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_3: FloatParam,

    #[param(
        name = "Operator 0 Octave Up",
        short_name = "Op0 Oct",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub octave_up_0: FloatParam,
    #[param(
        name = "Operator 1 Octave Up",
        short_name = "Op1 Oct",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub octave_up_1: FloatParam,
    #[param(
        name = "Operator 2 Octave Up",
        short_name = "Op2 Oct",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub octave_up_2: FloatParam,
    #[param(
        name = "Operator 3 Octave Up",
        short_name = "Op3 Oct",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub octave_up_3: FloatParam,

    #[param(
        name = "Operator 0 Pitch Reference",
        short_name = "Op0 Ref",
        default = 0
    )]
    pub pitch_reference_0: EnumParam<OperatorPitchReference>,
    #[param(
        name = "Operator 1 Pitch Reference",
        short_name = "Op1 Ref",
        default = 0
    )]
    pub pitch_reference_1: EnumParam<OperatorPitchReference>,
    #[param(
        name = "Operator 2 Pitch Reference",
        short_name = "Op2 Ref",
        default = 0
    )]
    pub pitch_reference_2: EnumParam<OperatorPitchReference>,
    #[param(
        name = "Operator 3 Pitch Reference",
        short_name = "Op3 Ref",
        default = 0
    )]
    pub pitch_reference_3: EnumParam<OperatorPitchReference>,

    #[param(
        name = "Operator 0 Tuning",
        short_name = "Op0 Tune",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub tune_pitch_0: FloatParam,
    #[param(
        name = "Operator 1 Tuning",
        short_name = "Op1 Tune",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub tune_pitch_1: FloatParam,
    #[param(
        name = "Operator 2 Tuning",
        short_name = "Op2 Tune",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub tune_pitch_2: FloatParam,
    #[param(
        name = "Operator 3 Tuning",
        short_name = "Op3 Tune",
        range = "linear(-64, 64)",
        default = 0.0,
        unit = "st"
    )]
    pub tune_pitch_3: FloatParam,

    #[param(
        name = "Operator 0 Carrier Amplitude",
        short_name = "Op0 Carrier",
        range = "linear(0, 1)",
        default = 1.0
    )]
    pub carrier_amplitude_0: FloatParam,
    #[param(
        name = "Operator 1 Carrier Amplitude",
        short_name = "Op1 Carrier",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub carrier_amplitude_1: FloatParam,
    #[param(
        name = "Operator 2 Carrier Amplitude",
        short_name = "Op2 Carrier",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub carrier_amplitude_2: FloatParam,
    #[param(
        name = "Operator 3 Carrier Amplitude",
        short_name = "Op3 Carrier",
        range = "linear(0, 1)",
        default = 0.0
    )]
    pub carrier_amplitude_3: FloatParam,
}
