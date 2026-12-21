use std::sync::{Arc, Mutex};

use truce::prelude::{EnumParam, FloatParam, ParamEnum, Params};

use crate::visualization::{PitchSnapshot, ScopeBuffer};

#[cfg(debug_assertions)]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(debug_assertions)]
// Truce constructs parameters inside its standalone host, after the entry point sets this default.
static STANDALONE_SEQUENCER_ENABLED: AtomicBool = AtomicBool::new(false);

#[cfg(all(debug_assertions, feature = "standalone", feature = "debug-sequencer"))]
pub fn enable_standalone_debug_sequencer() {
    STANDALONE_SEQUENCER_ENABLED.store(true, Ordering::Relaxed);
}

#[cfg(debug_assertions)]
pub struct DebugSequencerControl(AtomicBool);

#[cfg(debug_assertions)]
impl Default for DebugSequencerControl {
    fn default() -> Self {
        Self(AtomicBool::new(
            STANDALONE_SEQUENCER_ENABLED.load(Ordering::Relaxed),
        ))
    }
}

#[cfg(debug_assertions)]
impl DebugSequencerControl {
    pub fn load(&self, order: Ordering) -> bool {
        self.0.load(order)
    }

    pub fn store(&self, value: bool, order: Ordering) {
        self.0.store(value, order);
    }
}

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
    #[name = "Spiral center"]
    Center,
}

#[derive(Debug, ParamEnum)]
pub enum OperatorCoordinateMode {
    #[name = "Tune / Octave"]
    TuneOctave,
    #[name = "X / Y"]
    Xy,
}

const ENVELOPE_COUNT: usize = 4;
const OPERATOR_COUNT: usize = 4;
/// Carrier, modulator, Tune, Octave, X, Y.
const ASSIGNMENT_DESTINATIONS: usize = 6;
/// Tune, Octave, X, Y.
const OPERATOR_ASSIGNMENT_DESTINATIONS: usize = 4;

fn assignment_bit(envelope: usize, operator: usize, destination: usize) -> u64 {
    assert!(
        envelope < ENVELOPE_COUNT
            && operator < OPERATOR_COUNT
            && destination < ASSIGNMENT_DESTINATIONS,
        "assignment index is out of range"
    );
    1 << ((envelope % 2) * OPERATOR_COUNT * ASSIGNMENT_DESTINATIONS
        + operator * ASSIGNMENT_DESTINATIONS
        + destination)
}

impl OrbitFmParams {
    /// Whether the editor marked this assignment, independent of its amount.
    pub fn assignment_flag(&self, envelope: usize, operator: usize, destination: usize) -> bool {
        let bit = assignment_bit(envelope, operator, destination);
        let flags = if envelope < 2 {
            &self.envelope_assignments
        } else {
            &self.envelope_assignments_extra
        };
        flags.lock().is_ok_and(|flags| *flags & bit != 0)
    }

    pub fn set_assignment_flag(
        &self,
        envelope: usize,
        operator: usize,
        destination: usize,
        assigned: bool,
    ) {
        let bit = assignment_bit(envelope, operator, destination);
        let flags = if envelope < 2 {
            &self.envelope_assignments
        } else {
            &self.envelope_assignments_extra
        };
        if let Ok(mut flags) = flags.lock() {
            if assigned {
                *flags |= bit;
            } else {
                *flags &= !bit;
            }
        }
    }

    pub fn operator_assignment_flag(
        &self,
        source: usize,
        operator: usize,
        destination: usize,
    ) -> bool {
        let bit = operator_assignment_bit(source, operator, destination);
        *self
            .operator_assignments
            .lock()
            .expect("operator assignment state poisoned")
            & bit
            != 0
    }

    pub fn set_operator_assignment_flag(
        &self,
        source: usize,
        operator: usize,
        destination: usize,
        assigned: bool,
    ) {
        let bit = operator_assignment_bit(source, operator, destination);
        let mut flags = self
            .operator_assignments
            .lock()
            .expect("operator assignment state poisoned");
        if assigned {
            *flags |= bit;
        } else {
            *flags &= !bit;
        }
    }
}

fn operator_assignment_bit(source: usize, operator: usize, destination: usize) -> u64 {
    assert!(
        source < OPERATOR_COUNT
            && operator < OPERATOR_COUNT
            && destination < OPERATOR_ASSIGNMENT_DESTINATIONS,
        "operator assignment index is out of range"
    );
    1 << (source * OPERATOR_COUNT * OPERATOR_ASSIGNMENT_DESTINATIONS
        + operator * OPERATOR_ASSIGNMENT_DESTINATIONS
        + destination)
}

#[derive(Params)]
pub struct OrbitFmParams {
    #[skip]
    pub pitch_snapshot: Arc<PitchSnapshot>,

    #[skip]
    pub scope: Arc<ScopeBuffer>,

    #[cfg(debug_assertions)]
    #[skip]
    pub debug_sequencer_enabled: DebugSequencerControl,

    /// Two groups of 48 bits retain editor assignments for envelope pairs 0-1 and 2-3.
    /// Destinations are carrier, modulator, Tune, Octave, X, Y.
    /// It is GUI state only: DSP reads amounts.
    #[persist]
    pub envelope_assignments: Mutex<u64>,

    #[persist]
    pub envelope_assignments_extra: Mutex<u64>,

    /// GUI-only assignment bits indexed by source, destination operator, and Tune/Octave/X/Y.
    #[persist]
    pub operator_assignments: Mutex<u64>,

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

    // Carrier assignments.
    #[param(
        name = "Envelope 0 to Operator 0 Carrier",
        short_name = "E0>Op0 C",
        range = "linear(-1, 1)",
        default = 1.0
    )]
    pub env0_op0_carrier: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 1 Carrier",
        short_name = "E0>Op1 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op1_carrier: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 2 Carrier",
        short_name = "E0>Op2 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op2_carrier: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 3 Carrier",
        short_name = "E0>Op3 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op3_carrier: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 0 Carrier",
        short_name = "E1>Op0 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op0_carrier: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 1 Carrier",
        short_name = "E1>Op1 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op1_carrier: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 2 Carrier",
        short_name = "E1>Op2 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op2_carrier: FloatParam,

    #[param(
        name = "Envelope 1 to Operator 3 Carrier",
        short_name = "E1>Op3 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op3_carrier: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 0 Modulator",
        short_name = "E0>Op0 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op0_modulator: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 1 Modulator",
        short_name = "E0>Op1 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op1_modulator: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 2 Modulator",
        short_name = "E0>Op2 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op2_modulator: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 3 Modulator",
        short_name = "E0>Op3 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op3_modulator: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 0 Modulator",
        short_name = "E1>Op0 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op0_modulator: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 1 Modulator",
        short_name = "E1>Op1 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op1_modulator: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 2 Modulator",
        short_name = "E1>Op2 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op2_modulator: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 3 Modulator",
        short_name = "E1>Op3 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op3_modulator: FloatParam,

    #[param(
        name = "Operator 0 Modulator Amplitude",
        short_name = "Op0 Mod",
        range = "linear(-1, 1)",
        default = 1.0
    )]
    pub modulator_amplitude_0: FloatParam,

    #[param(
        name = "Operator 1 Modulator Amplitude",
        short_name = "Op1 Mod",
        range = "linear(-1, 1)",
        default = 1.0
    )]
    pub modulator_amplitude_1: FloatParam,

    #[param(
        name = "Operator 2 Modulator Amplitude",
        short_name = "Op2 Mod",
        range = "linear(-1, 1)",
        default = 1.0
    )]
    pub modulator_amplitude_2: FloatParam,

    #[param(
        name = "Operator 3 Modulator Amplitude",
        short_name = "Op3 Mod",
        range = "linear(-1, 1)",
        default = 1.0
    )]
    pub modulator_amplitude_3: FloatParam,

    #[param(
        name = "Operator 0 to Operator 0 Tune",
        short_name = "O0>O0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_0_tune: FloatParam,

    #[param(
        name = "Operator 0 to Operator 0 Octave",
        short_name = "O0>O0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_0_octave: FloatParam,

    #[param(
        name = "Operator 0 to Operator 1 Tune",
        short_name = "O0>O1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_1_tune: FloatParam,

    #[param(
        name = "Operator 0 to Operator 1 Octave",
        short_name = "O0>O1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_1_octave: FloatParam,

    #[param(
        name = "Operator 0 to Operator 2 Tune",
        short_name = "O0>O2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_2_tune: FloatParam,

    #[param(
        name = "Operator 0 to Operator 2 Octave",
        short_name = "O0>O2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_2_octave: FloatParam,

    #[param(
        name = "Operator 0 to Operator 3 Tune",
        short_name = "O0>O3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_3_tune: FloatParam,

    #[param(
        name = "Operator 0 to Operator 3 Octave",
        short_name = "O0>O3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_0_to_3_octave: FloatParam,

    #[param(
        name = "Operator 1 to Operator 0 Tune",
        short_name = "O1>O0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_0_tune: FloatParam,

    #[param(
        name = "Operator 1 to Operator 0 Octave",
        short_name = "O1>O0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_0_octave: FloatParam,

    #[param(
        name = "Operator 1 to Operator 1 Tune",
        short_name = "O1>O1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_1_tune: FloatParam,

    #[param(
        name = "Operator 1 to Operator 1 Octave",
        short_name = "O1>O1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_1_octave: FloatParam,

    #[param(
        name = "Operator 1 to Operator 2 Tune",
        short_name = "O1>O2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_2_tune: FloatParam,

    #[param(
        name = "Operator 1 to Operator 2 Octave",
        short_name = "O1>O2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_2_octave: FloatParam,

    #[param(
        name = "Operator 1 to Operator 3 Tune",
        short_name = "O1>O3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_3_tune: FloatParam,

    #[param(
        name = "Operator 1 to Operator 3 Octave",
        short_name = "O1>O3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_1_to_3_octave: FloatParam,

    #[param(
        name = "Operator 2 to Operator 0 Tune",
        short_name = "O2>O0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_0_tune: FloatParam,

    #[param(
        name = "Operator 2 to Operator 0 Octave",
        short_name = "O2>O0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_0_octave: FloatParam,

    #[param(
        name = "Operator 2 to Operator 1 Tune",
        short_name = "O2>O1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_1_tune: FloatParam,

    #[param(
        name = "Operator 2 to Operator 1 Octave",
        short_name = "O2>O1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_1_octave: FloatParam,

    #[param(
        name = "Operator 2 to Operator 2 Tune",
        short_name = "O2>O2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_2_tune: FloatParam,

    #[param(
        name = "Operator 2 to Operator 2 Octave",
        short_name = "O2>O2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_2_octave: FloatParam,

    #[param(
        name = "Operator 2 to Operator 3 Tune",
        short_name = "O2>O3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_3_tune: FloatParam,

    #[param(
        name = "Operator 2 to Operator 3 Octave",
        short_name = "O2>O3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_2_to_3_octave: FloatParam,

    #[param(
        name = "Operator 3 to Operator 0 Tune",
        short_name = "O3>O0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_0_tune: FloatParam,

    #[param(
        name = "Operator 3 to Operator 0 Octave",
        short_name = "O3>O0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_0_octave: FloatParam,

    #[param(
        name = "Operator 3 to Operator 1 Tune",
        short_name = "O3>O1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_1_tune: FloatParam,

    #[param(
        name = "Operator 3 to Operator 1 Octave",
        short_name = "O3>O1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_1_octave: FloatParam,

    #[param(
        name = "Operator 3 to Operator 2 Tune",
        short_name = "O3>O2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_2_tune: FloatParam,

    #[param(
        name = "Operator 3 to Operator 2 Octave",
        short_name = "O3>O2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_2_octave: FloatParam,

    #[param(
        name = "Operator 3 to Operator 3 Tune",
        short_name = "O3>O3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_3_tune: FloatParam,

    #[param(
        name = "Operator 3 to Operator 3 Octave",
        short_name = "O3>O3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub route_3_to_3_octave: FloatParam,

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
        name = "Envelope 0 to Operator 0 Tune",
        short_name = "E0>Op0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op0_tune: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 1 Tune",
        short_name = "E0>Op1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op1_tune: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 2 Tune",
        short_name = "E0>Op2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op2_tune: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 3 Tune",
        short_name = "E0>Op3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op3_tune: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 0 Tune",
        short_name = "E1>Op0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op0_tune: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 1 Tune",
        short_name = "E1>Op1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op1_tune: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 2 Tune",
        short_name = "E1>Op2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op2_tune: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 3 Tune",
        short_name = "E1>Op3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op3_tune: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 0 Octave",
        short_name = "E0>Op0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op0_octave: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 1 Octave",
        short_name = "E0>Op1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op1_octave: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 2 Octave",
        short_name = "E0>Op2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op2_octave: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 3 Octave",
        short_name = "E0>Op3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env0_op3_octave: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 0 Octave",
        short_name = "E1>Op0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op0_octave: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 1 Octave",
        short_name = "E1>Op1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op1_octave: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 2 Octave",
        short_name = "E1>Op2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op2_octave: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 3 Octave",
        short_name = "E1>Op3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env1_op3_octave: FloatParam,

    #[param(
        name = "Envelope 2 Attack",
        short_name = "Env2 A",
        range = "linear(0.001, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env2_attack: FloatParam,
    #[param(
        name = "Envelope 2 Decay",
        short_name = "Env2 D",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env2_decay: FloatParam,
    #[param(
        name = "Envelope 2 Sustain",
        short_name = "Env2 S",
        range = "linear(0, 1)",
        default = 0.7
    )]
    pub env2_sustain: FloatParam,
    #[param(
        name = "Envelope 2 Release",
        short_name = "Env2 R",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env2_release: FloatParam,

    #[param(
        name = "Envelope 3 Attack",
        short_name = "Env3 A",
        range = "linear(0.001, 10)",
        default = 0.005,
        unit = "s"
    )]
    pub env3_attack: FloatParam,
    #[param(
        name = "Envelope 3 Decay",
        short_name = "Env3 D",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env3_decay: FloatParam,
    #[param(
        name = "Envelope 3 Sustain",
        short_name = "Env3 S",
        range = "linear(0, 1)",
        default = 0.7
    )]
    pub env3_sustain: FloatParam,
    #[param(
        name = "Envelope 3 Release",
        short_name = "Env3 R",
        range = "linear(0.001, 10)",
        default = 0.1,
        unit = "s"
    )]
    pub env3_release: FloatParam,

    #[param(
        name = "Envelope 2 to Operator 0 Carrier",
        short_name = "E2>Op0 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op0_carrier: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 Carrier",
        short_name = "E2>Op1 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op1_carrier: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 Carrier",
        short_name = "E2>Op2 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op2_carrier: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 Carrier",
        short_name = "E2>Op3 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op3_carrier: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 Carrier",
        short_name = "E3>Op0 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op0_carrier: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 Carrier",
        short_name = "E3>Op1 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op1_carrier: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 Carrier",
        short_name = "E3>Op2 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op2_carrier: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 Carrier",
        short_name = "E3>Op3 C",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op3_carrier: FloatParam,

    #[param(
        name = "Envelope 2 to Operator 0 Modulator",
        short_name = "E2>Op0 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op0_modulator: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 Modulator",
        short_name = "E2>Op1 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op1_modulator: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 Modulator",
        short_name = "E2>Op2 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op2_modulator: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 Modulator",
        short_name = "E2>Op3 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op3_modulator: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 Modulator",
        short_name = "E3>Op0 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op0_modulator: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 Modulator",
        short_name = "E3>Op1 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op1_modulator: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 Modulator",
        short_name = "E3>Op2 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op2_modulator: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 Modulator",
        short_name = "E3>Op3 M",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op3_modulator: FloatParam,

    #[param(
        name = "Envelope 2 to Operator 0 Tune",
        short_name = "E2>Op0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op0_tune: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 Tune",
        short_name = "E2>Op1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op1_tune: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 Tune",
        short_name = "E2>Op2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op2_tune: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 Tune",
        short_name = "E2>Op3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op3_tune: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 Tune",
        short_name = "E3>Op0 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op0_tune: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 Tune",
        short_name = "E3>Op1 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op1_tune: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 Tune",
        short_name = "E3>Op2 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op2_tune: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 Tune",
        short_name = "E3>Op3 T",
        range = "linear(-128, 128)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op3_tune: FloatParam,

    #[param(
        name = "Envelope 2 to Operator 0 Octave",
        short_name = "E2>Op0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op0_octave: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 Octave",
        short_name = "E2>Op1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op1_octave: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 Octave",
        short_name = "E2>Op2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op2_octave: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 Octave",
        short_name = "E2>Op3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env2_op3_octave: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 Octave",
        short_name = "E3>Op0 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op0_octave: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 Octave",
        short_name = "E3>Op1 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op1_octave: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 Octave",
        short_name = "E3>Op2 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op2_octave: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 Octave",
        short_name = "E3>Op3 O",
        range = "linear(-1, 1)",
        default = 0.0
    )]
    pub env3_op3_octave: FloatParam,

    #[param(
        name = "Operator 0 Coordinate Mode",
        short_name = "Op0 Mode",
        default = 0
    )]
    pub coordinate_mode_0: EnumParam<OperatorCoordinateMode>,
    #[param(
        name = "Operator 1 Coordinate Mode",
        short_name = "Op1 Mode",
        default = 0
    )]
    pub coordinate_mode_1: EnumParam<OperatorCoordinateMode>,
    #[param(
        name = "Operator 2 Coordinate Mode",
        short_name = "Op2 Mode",
        default = 0
    )]
    pub coordinate_mode_2: EnumParam<OperatorCoordinateMode>,
    #[param(
        name = "Operator 3 Coordinate Mode",
        short_name = "Op3 Mode",
        default = 0
    )]
    pub coordinate_mode_3: EnumParam<OperatorCoordinateMode>,

    #[param(
        name = "Operator 0 X Position",
        short_name = "Op0 X",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_x_0: FloatParam,
    #[param(
        name = "Operator 1 X Position",
        short_name = "Op1 X",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_x_1: FloatParam,
    #[param(
        name = "Operator 2 X Position",
        short_name = "Op2 X",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_x_2: FloatParam,
    #[param(
        name = "Operator 3 X Position",
        short_name = "Op3 X",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_x_3: FloatParam,
    #[param(
        name = "Operator 0 Y Position",
        short_name = "Op0 Y",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_y_0: FloatParam,
    #[param(
        name = "Operator 1 Y Position",
        short_name = "Op1 Y",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_y_1: FloatParam,
    #[param(
        name = "Operator 2 Y Position",
        short_name = "Op2 Y",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_y_2: FloatParam,
    #[param(
        name = "Operator 3 Y Position",
        short_name = "Op3 Y",
        range = "linear(-266, 266)",
        default = 0.0,
        unit = "st"
    )]
    pub xy_y_3: FloatParam,

    // X/Y mode amounts are in X/Y destination units; each mode keeps its own amounts.
    #[param(
        name = "Operator 0 to Operator 0 X",
        short_name = "O0>O0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_0_x: FloatParam,
    #[param(
        name = "Operator 0 to Operator 1 X",
        short_name = "O0>O1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_1_x: FloatParam,
    #[param(
        name = "Operator 0 to Operator 2 X",
        short_name = "O0>O2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_2_x: FloatParam,
    #[param(
        name = "Operator 0 to Operator 3 X",
        short_name = "O0>O3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_3_x: FloatParam,
    #[param(
        name = "Operator 1 to Operator 0 X",
        short_name = "O1>O0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_0_x: FloatParam,
    #[param(
        name = "Operator 1 to Operator 1 X",
        short_name = "O1>O1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_1_x: FloatParam,
    #[param(
        name = "Operator 1 to Operator 2 X",
        short_name = "O1>O2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_2_x: FloatParam,
    #[param(
        name = "Operator 1 to Operator 3 X",
        short_name = "O1>O3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_3_x: FloatParam,
    #[param(
        name = "Operator 2 to Operator 0 X",
        short_name = "O2>O0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_0_x: FloatParam,
    #[param(
        name = "Operator 2 to Operator 1 X",
        short_name = "O2>O1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_1_x: FloatParam,
    #[param(
        name = "Operator 2 to Operator 2 X",
        short_name = "O2>O2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_2_x: FloatParam,
    #[param(
        name = "Operator 2 to Operator 3 X",
        short_name = "O2>O3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_3_x: FloatParam,
    #[param(
        name = "Operator 3 to Operator 0 X",
        short_name = "O3>O0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_0_x: FloatParam,
    #[param(
        name = "Operator 3 to Operator 1 X",
        short_name = "O3>O1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_1_x: FloatParam,
    #[param(
        name = "Operator 3 to Operator 2 X",
        short_name = "O3>O2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_2_x: FloatParam,
    #[param(
        name = "Operator 3 to Operator 3 X",
        short_name = "O3>O3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_3_x: FloatParam,

    #[param(
        name = "Operator 0 to Operator 0 Y",
        short_name = "O0>O0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_0_y: FloatParam,
    #[param(
        name = "Operator 0 to Operator 1 Y",
        short_name = "O0>O1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_1_y: FloatParam,
    #[param(
        name = "Operator 0 to Operator 2 Y",
        short_name = "O0>O2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_2_y: FloatParam,
    #[param(
        name = "Operator 0 to Operator 3 Y",
        short_name = "O0>O3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_0_to_3_y: FloatParam,
    #[param(
        name = "Operator 1 to Operator 0 Y",
        short_name = "O1>O0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_0_y: FloatParam,
    #[param(
        name = "Operator 1 to Operator 1 Y",
        short_name = "O1>O1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_1_y: FloatParam,
    #[param(
        name = "Operator 1 to Operator 2 Y",
        short_name = "O1>O2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_2_y: FloatParam,
    #[param(
        name = "Operator 1 to Operator 3 Y",
        short_name = "O1>O3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_1_to_3_y: FloatParam,
    #[param(
        name = "Operator 2 to Operator 0 Y",
        short_name = "O2>O0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_0_y: FloatParam,
    #[param(
        name = "Operator 2 to Operator 1 Y",
        short_name = "O2>O1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_1_y: FloatParam,
    #[param(
        name = "Operator 2 to Operator 2 Y",
        short_name = "O2>O2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_2_y: FloatParam,
    #[param(
        name = "Operator 2 to Operator 3 Y",
        short_name = "O2>O3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_2_to_3_y: FloatParam,
    #[param(
        name = "Operator 3 to Operator 0 Y",
        short_name = "O3>O0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_0_y: FloatParam,
    #[param(
        name = "Operator 3 to Operator 1 Y",
        short_name = "O3>O1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_1_y: FloatParam,
    #[param(
        name = "Operator 3 to Operator 2 Y",
        short_name = "O3>O2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_2_y: FloatParam,
    #[param(
        name = "Operator 3 to Operator 3 Y",
        short_name = "O3>O3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub route_3_to_3_y: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 0 X",
        short_name = "E0>Op0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op0_x: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 1 X",
        short_name = "E0>Op1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op1_x: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 2 X",
        short_name = "E0>Op2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op2_x: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 3 X",
        short_name = "E0>Op3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op3_x: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 0 X",
        short_name = "E1>Op0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op0_x: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 1 X",
        short_name = "E1>Op1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op1_x: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 2 X",
        short_name = "E1>Op2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op2_x: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 3 X",
        short_name = "E1>Op3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op3_x: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 0 X",
        short_name = "E2>Op0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op0_x: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 X",
        short_name = "E2>Op1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op1_x: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 X",
        short_name = "E2>Op2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op2_x: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 X",
        short_name = "E2>Op3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op3_x: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 X",
        short_name = "E3>Op0 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op0_x: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 X",
        short_name = "E3>Op1 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op1_x: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 X",
        short_name = "E3>Op2 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op2_x: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 X",
        short_name = "E3>Op3 X",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op3_x: FloatParam,

    #[param(
        name = "Envelope 0 to Operator 0 Y",
        short_name = "E0>Op0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op0_y: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 1 Y",
        short_name = "E0>Op1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op1_y: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 2 Y",
        short_name = "E0>Op2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op2_y: FloatParam,
    #[param(
        name = "Envelope 0 to Operator 3 Y",
        short_name = "E0>Op3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env0_op3_y: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 0 Y",
        short_name = "E1>Op0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op0_y: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 1 Y",
        short_name = "E1>Op1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op1_y: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 2 Y",
        short_name = "E1>Op2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op2_y: FloatParam,
    #[param(
        name = "Envelope 1 to Operator 3 Y",
        short_name = "E1>Op3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env1_op3_y: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 0 Y",
        short_name = "E2>Op0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op0_y: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 1 Y",
        short_name = "E2>Op1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op1_y: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 2 Y",
        short_name = "E2>Op2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op2_y: FloatParam,
    #[param(
        name = "Envelope 2 to Operator 3 Y",
        short_name = "E2>Op3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env2_op3_y: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 0 Y",
        short_name = "E3>Op0 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op0_y: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 1 Y",
        short_name = "E3>Op1 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op1_y: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 2 Y",
        short_name = "E3>Op2 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op2_y: FloatParam,
    #[param(
        name = "Envelope 3 to Operator 3 Y",
        short_name = "E3>Op3 Y",
        range = "linear(-532, 532)",
        default = 0.0,
        unit = "st"
    )]
    pub env3_op3_y: FloatParam,
}
