use truce::prelude::{BoolParam, FloatParam, Params};

#[derive(Params)]
pub struct OrbitFmParams {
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
        range = "linear(0, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env0_attack: FloatParam,

    #[param(
        name = "Envelope 0 Decay",
        short_name = "Env0 D",
        range = "linear(0, 10)",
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
        range = "linear(0, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env0_release: FloatParam,

    // Envelope 1 parameters
    #[param(
        name = "Envelope 1 Attack",
        short_name = "Env1 A",
        range = "linear(0, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env1_attack: FloatParam,

    #[param(
        name = "Envelope 1 Decay",
        short_name = "Env1 D",
        range = "linear(0, 10)",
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
        range = "linear(0, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env1_release: FloatParam,

    // Envelope-to-operator assignment matrix: one toggle per (envelope, operator) pair.
    #[param(
        name = "Envelope 0 to Operator 0",
        short_name = "E0>Op0",
        default = false
    )]
    pub env0_op0: BoolParam,

    #[param(
        name = "Envelope 0 to Operator 1",
        short_name = "E0>Op1",
        default = false
    )]
    pub env0_op1: BoolParam,

    #[param(
        name = "Envelope 0 to Operator 2",
        short_name = "E0>Op2",
        default = false
    )]
    pub env0_op2: BoolParam,

    #[param(
        name = "Envelope 0 to Operator 3",
        short_name = "E0>Op3",
        default = false
    )]
    pub env0_op3: BoolParam,

    #[param(
        name = "Envelope 1 to Operator 0",
        short_name = "E1>Op0",
        default = false
    )]
    pub env1_op0: BoolParam,

    #[param(
        name = "Envelope 1 to Operator 1",
        short_name = "E1>Op1",
        default = false
    )]
    pub env1_op1: BoolParam,

    #[param(
        name = "Envelope 1 to Operator 2",
        short_name = "E1>Op2",
        default = false
    )]
    pub env1_op2: BoolParam,

    #[param(
        name = "Envelope 1 to Operator 3",
        short_name = "E1>Op3",
        default = false
    )]
    pub env1_op3: BoolParam,
}
