use crate::dsp::destination::{DestinationId, ModulationSource};
use crate::dsp::envelope::EnvParam;
#[cfg(test)]
use crate::dsp::envelope_config::ENVELOPE_COUNT;
use crate::dsp::envelope_config::EnvelopeConfig;
use crate::dsp::operator_pitch::OPERATOR_COUNT;
use crate::dsp::operator_routing::OperatorRoutingMatrix;

use super::parameters::{OrbitFmParams, OrbitFmParamsParamId as P};
use truce::params::{FloatParamReadF32, ParamUnit};
use truce::prelude::FloatParam;

macro_rules! grid {
    ($(($a:ident, $b:ident, $c:ident, $d:ident)),+ $(,)?) => {
        [$( [P::$a, P::$b, P::$c, P::$d] ),+]
    };
}

macro_rules! set_envelope_amounts {
    ($config:ident, $params:ident; $((
        $envelope:literal,
        $operator:literal,
        $carrier:ident,
        $modulator:ident,
        $tune:ident,
        $octave:ident,
        $x:ident,
        $y:ident
    )),+ $(,)?) => {
        $(
            $config.set_amount($envelope, $operator, DestinationId::Carrier, $params.$carrier.read());
            $config.set_amount($envelope, $operator, DestinationId::Modulator, $params.$modulator.read());
            $config.set_amount($envelope, $operator, DestinationId::Tune, $params.$tune.read());
            $config.set_amount($envelope, $operator, DestinationId::Octave, $params.$octave.read());
            $config.set_amount($envelope, $operator, DestinationId::X, $params.$x.read());
            $config.set_amount($envelope, $operator, DestinationId::Y, $params.$y.read());
        )+
    };
}

macro_rules! set_routing_amounts {
    ($matrix:ident, $params:ident; $((
        $source:literal,
        $operator:literal,
        $tune:ident,
        $octave:ident,
        $x:ident,
        $y:ident
    )),+ $(,)?) => {
        $(
            $matrix.set_amount($source, $operator, DestinationId::Tune, $params.$tune.read());
            $matrix.set_amount($source, $operator, DestinationId::Octave, $params.$octave.read());
            $matrix.set_amount($source, $operator, DestinationId::X, $params.$x.read());
            $matrix.set_amount($source, $operator, DestinationId::Y, $params.$y.read());
        )+
    };
}

const ENV_CARRIER: [[P; 4]; 4] = grid![
    (
        Env0Op0Carrier,
        Env0Op1Carrier,
        Env0Op2Carrier,
        Env0Op3Carrier
    ),
    (
        Env1Op0Carrier,
        Env1Op1Carrier,
        Env1Op2Carrier,
        Env1Op3Carrier
    ),
    (
        Env2Op0Carrier,
        Env2Op1Carrier,
        Env2Op2Carrier,
        Env2Op3Carrier
    ),
    (
        Env3Op0Carrier,
        Env3Op1Carrier,
        Env3Op2Carrier,
        Env3Op3Carrier
    ),
];
const ENV_MODULATOR: [[P; 4]; 4] = grid![
    (
        Env0Op0Modulator,
        Env0Op1Modulator,
        Env0Op2Modulator,
        Env0Op3Modulator
    ),
    (
        Env1Op0Modulator,
        Env1Op1Modulator,
        Env1Op2Modulator,
        Env1Op3Modulator
    ),
    (
        Env2Op0Modulator,
        Env2Op1Modulator,
        Env2Op2Modulator,
        Env2Op3Modulator
    ),
    (
        Env3Op0Modulator,
        Env3Op1Modulator,
        Env3Op2Modulator,
        Env3Op3Modulator
    ),
];
const ENV_TUNE: [[P; 4]; 4] = grid![
    (Env0Op0Tune, Env0Op1Tune, Env0Op2Tune, Env0Op3Tune),
    (Env1Op0Tune, Env1Op1Tune, Env1Op2Tune, Env1Op3Tune),
    (Env2Op0Tune, Env2Op1Tune, Env2Op2Tune, Env2Op3Tune),
    (Env3Op0Tune, Env3Op1Tune, Env3Op2Tune, Env3Op3Tune),
];
const ENV_OCTAVE: [[P; 4]; 4] = grid![
    (Env0Op0Octave, Env0Op1Octave, Env0Op2Octave, Env0Op3Octave),
    (Env1Op0Octave, Env1Op1Octave, Env1Op2Octave, Env1Op3Octave),
    (Env2Op0Octave, Env2Op1Octave, Env2Op2Octave, Env2Op3Octave),
    (Env3Op0Octave, Env3Op1Octave, Env3Op2Octave, Env3Op3Octave),
];
const ENV_X: [[P; 4]; 4] = grid![
    (Env0Op0X, Env0Op1X, Env0Op2X, Env0Op3X),
    (Env1Op0X, Env1Op1X, Env1Op2X, Env1Op3X),
    (Env2Op0X, Env2Op1X, Env2Op2X, Env2Op3X),
    (Env3Op0X, Env3Op1X, Env3Op2X, Env3Op3X),
];
const ENV_Y: [[P; 4]; 4] = grid![
    (Env0Op0Y, Env0Op1Y, Env0Op2Y, Env0Op3Y),
    (Env1Op0Y, Env1Op1Y, Env1Op2Y, Env1Op3Y),
    (Env2Op0Y, Env2Op1Y, Env2Op2Y, Env2Op3Y),
    (Env3Op0Y, Env3Op1Y, Env3Op2Y, Env3Op3Y),
];
const ROUTE_TUNE: [[P; 4]; 4] = grid![
    (Route0To0Tune, Route0To1Tune, Route0To2Tune, Route0To3Tune),
    (Route1To0Tune, Route1To1Tune, Route1To2Tune, Route1To3Tune),
    (Route2To0Tune, Route2To1Tune, Route2To2Tune, Route2To3Tune),
    (Route3To0Tune, Route3To1Tune, Route3To2Tune, Route3To3Tune),
];
const ROUTE_OCTAVE: [[P; 4]; 4] = grid![
    (
        Route0To0Octave,
        Route0To1Octave,
        Route0To2Octave,
        Route0To3Octave
    ),
    (
        Route1To0Octave,
        Route1To1Octave,
        Route1To2Octave,
        Route1To3Octave
    ),
    (
        Route2To0Octave,
        Route2To1Octave,
        Route2To2Octave,
        Route2To3Octave
    ),
    (
        Route3To0Octave,
        Route3To1Octave,
        Route3To2Octave,
        Route3To3Octave
    ),
];
const ROUTE_X: [[P; 4]; 4] = grid![
    (Route0To0X, Route0To1X, Route0To2X, Route0To3X),
    (Route1To0X, Route1To1X, Route1To2X, Route1To3X),
    (Route2To0X, Route2To1X, Route2To2X, Route2To3X),
    (Route3To0X, Route3To1X, Route3To2X, Route3To3X),
];
const ROUTE_Y: [[P; 4]; 4] = grid![
    (Route0To0Y, Route0To1Y, Route0To2Y, Route0To3Y),
    (Route1To0Y, Route1To1Y, Route1To2Y, Route1To3Y),
    (Route2To0Y, Route2To1Y, Route2To2Y, Route2To3Y),
    (Route3To0Y, Route3To1Y, Route3To2Y, Route3To3Y),
];

/// Looks up the unique host amount parameter for a supported source/target triple.
pub(crate) fn amount_param(
    source: ModulationSource,
    operator: usize,
    destination: DestinationId,
) -> Option<P> {
    if operator >= OPERATOR_COUNT
        || !DestinationId::HOST_DESTINATIONS.contains(&destination)
        || !source.supports(destination)
    {
        return None;
    }
    let (source_index, table) = match (source, destination) {
        (ModulationSource::Envelope(index), DestinationId::Carrier) => (index, &ENV_CARRIER),
        (ModulationSource::Envelope(index), DestinationId::Modulator) => (index, &ENV_MODULATOR),
        (ModulationSource::Envelope(index), DestinationId::Tune) => (index, &ENV_TUNE),
        (ModulationSource::Envelope(index), DestinationId::Octave) => (index, &ENV_OCTAVE),
        (ModulationSource::Envelope(index), DestinationId::X) => (index, &ENV_X),
        (ModulationSource::Envelope(index), DestinationId::Y) => (index, &ENV_Y),
        (ModulationSource::Operator(index), DestinationId::Tune) => (index, &ROUTE_TUNE),
        (ModulationSource::Operator(index), DestinationId::Octave) => (index, &ROUTE_OCTAVE),
        (ModulationSource::Operator(index), DestinationId::X) => (index, &ROUTE_X),
        (ModulationSource::Operator(index), DestinationId::Y) => (index, &ROUTE_Y),
        (ModulationSource::Operator(_), DestinationId::Carrier | DestinationId::Modulator) => {
            return None;
        }
        #[cfg(test)]
        (_, DestinationId::PulseWidth) => return None,
    };
    table.get(source_index)?.get(operator).copied()
}

#[allow(dead_code)]
pub(crate) fn amount_param_ref(
    params: &OrbitFmParams,
    source: ModulationSource,
    operator: usize,
    destination: DestinationId,
) -> Option<&FloatParam> {
    let id = amount_param(source, operator, destination)?;
    Some(param_ref_by_id(params, id))
}

fn param_ref_by_id(params: &OrbitFmParams, id: P) -> &FloatParam {
    match id {
        P::Env0Op0Carrier => &params.env0_op0_carrier,
        P::Env0Op1Carrier => &params.env0_op1_carrier,
        P::Env0Op2Carrier => &params.env0_op2_carrier,
        P::Env0Op3Carrier => &params.env0_op3_carrier,
        P::Env1Op0Carrier => &params.env1_op0_carrier,
        P::Env1Op1Carrier => &params.env1_op1_carrier,
        P::Env1Op2Carrier => &params.env1_op2_carrier,
        P::Env1Op3Carrier => &params.env1_op3_carrier,
        P::Env2Op0Carrier => &params.env2_op0_carrier,
        P::Env2Op1Carrier => &params.env2_op1_carrier,
        P::Env2Op2Carrier => &params.env2_op2_carrier,
        P::Env2Op3Carrier => &params.env2_op3_carrier,
        P::Env3Op0Carrier => &params.env3_op0_carrier,
        P::Env3Op1Carrier => &params.env3_op1_carrier,
        P::Env3Op2Carrier => &params.env3_op2_carrier,
        P::Env3Op3Carrier => &params.env3_op3_carrier,
        P::Env0Op0Modulator => &params.env0_op0_modulator,
        P::Env0Op1Modulator => &params.env0_op1_modulator,
        P::Env0Op2Modulator => &params.env0_op2_modulator,
        P::Env0Op3Modulator => &params.env0_op3_modulator,
        P::Env1Op0Modulator => &params.env1_op0_modulator,
        P::Env1Op1Modulator => &params.env1_op1_modulator,
        P::Env1Op2Modulator => &params.env1_op2_modulator,
        P::Env1Op3Modulator => &params.env1_op3_modulator,
        P::Env2Op0Modulator => &params.env2_op0_modulator,
        P::Env2Op1Modulator => &params.env2_op1_modulator,
        P::Env2Op2Modulator => &params.env2_op2_modulator,
        P::Env2Op3Modulator => &params.env2_op3_modulator,
        P::Env3Op0Modulator => &params.env3_op0_modulator,
        P::Env3Op1Modulator => &params.env3_op1_modulator,
        P::Env3Op2Modulator => &params.env3_op2_modulator,
        P::Env3Op3Modulator => &params.env3_op3_modulator,
        P::Env0Op0Tune => &params.env0_op0_tune,
        P::Env0Op1Tune => &params.env0_op1_tune,
        P::Env0Op2Tune => &params.env0_op2_tune,
        P::Env0Op3Tune => &params.env0_op3_tune,
        P::Env1Op0Tune => &params.env1_op0_tune,
        P::Env1Op1Tune => &params.env1_op1_tune,
        P::Env1Op2Tune => &params.env1_op2_tune,
        P::Env1Op3Tune => &params.env1_op3_tune,
        P::Env2Op0Tune => &params.env2_op0_tune,
        P::Env2Op1Tune => &params.env2_op1_tune,
        P::Env2Op2Tune => &params.env2_op2_tune,
        P::Env2Op3Tune => &params.env2_op3_tune,
        P::Env3Op0Tune => &params.env3_op0_tune,
        P::Env3Op1Tune => &params.env3_op1_tune,
        P::Env3Op2Tune => &params.env3_op2_tune,
        P::Env3Op3Tune => &params.env3_op3_tune,
        P::Env0Op0Octave => &params.env0_op0_octave,
        P::Env0Op1Octave => &params.env0_op1_octave,
        P::Env0Op2Octave => &params.env0_op2_octave,
        P::Env0Op3Octave => &params.env0_op3_octave,
        P::Env1Op0Octave => &params.env1_op0_octave,
        P::Env1Op1Octave => &params.env1_op1_octave,
        P::Env1Op2Octave => &params.env1_op2_octave,
        P::Env1Op3Octave => &params.env1_op3_octave,
        P::Env2Op0Octave => &params.env2_op0_octave,
        P::Env2Op1Octave => &params.env2_op1_octave,
        P::Env2Op2Octave => &params.env2_op2_octave,
        P::Env2Op3Octave => &params.env2_op3_octave,
        P::Env3Op0Octave => &params.env3_op0_octave,
        P::Env3Op1Octave => &params.env3_op1_octave,
        P::Env3Op2Octave => &params.env3_op2_octave,
        P::Env3Op3Octave => &params.env3_op3_octave,
        P::Env0Op0X => &params.env0_op0_x,
        P::Env0Op1X => &params.env0_op1_x,
        P::Env0Op2X => &params.env0_op2_x,
        P::Env0Op3X => &params.env0_op3_x,
        P::Env1Op0X => &params.env1_op0_x,
        P::Env1Op1X => &params.env1_op1_x,
        P::Env1Op2X => &params.env1_op2_x,
        P::Env1Op3X => &params.env1_op3_x,
        P::Env2Op0X => &params.env2_op0_x,
        P::Env2Op1X => &params.env2_op1_x,
        P::Env2Op2X => &params.env2_op2_x,
        P::Env2Op3X => &params.env2_op3_x,
        P::Env3Op0X => &params.env3_op0_x,
        P::Env3Op1X => &params.env3_op1_x,
        P::Env3Op2X => &params.env3_op2_x,
        P::Env3Op3X => &params.env3_op3_x,
        P::Env0Op0Y => &params.env0_op0_y,
        P::Env0Op1Y => &params.env0_op1_y,
        P::Env0Op2Y => &params.env0_op2_y,
        P::Env0Op3Y => &params.env0_op3_y,
        P::Env1Op0Y => &params.env1_op0_y,
        P::Env1Op1Y => &params.env1_op1_y,
        P::Env1Op2Y => &params.env1_op2_y,
        P::Env1Op3Y => &params.env1_op3_y,
        P::Env2Op0Y => &params.env2_op0_y,
        P::Env2Op1Y => &params.env2_op1_y,
        P::Env2Op2Y => &params.env2_op2_y,
        P::Env2Op3Y => &params.env2_op3_y,
        P::Env3Op0Y => &params.env3_op0_y,
        P::Env3Op1Y => &params.env3_op1_y,
        P::Env3Op2Y => &params.env3_op2_y,
        P::Env3Op3Y => &params.env3_op3_y,
        P::Route0To0Tune => &params.route_0_to_0_tune,
        P::Route0To1Tune => &params.route_0_to_1_tune,
        P::Route0To2Tune => &params.route_0_to_2_tune,
        P::Route0To3Tune => &params.route_0_to_3_tune,
        P::Route1To0Tune => &params.route_1_to_0_tune,
        P::Route1To1Tune => &params.route_1_to_1_tune,
        P::Route1To2Tune => &params.route_1_to_2_tune,
        P::Route1To3Tune => &params.route_1_to_3_tune,
        P::Route2To0Tune => &params.route_2_to_0_tune,
        P::Route2To1Tune => &params.route_2_to_1_tune,
        P::Route2To2Tune => &params.route_2_to_2_tune,
        P::Route2To3Tune => &params.route_2_to_3_tune,
        P::Route3To0Tune => &params.route_3_to_0_tune,
        P::Route3To1Tune => &params.route_3_to_1_tune,
        P::Route3To2Tune => &params.route_3_to_2_tune,
        P::Route3To3Tune => &params.route_3_to_3_tune,
        P::Route0To0Octave => &params.route_0_to_0_octave,
        P::Route0To1Octave => &params.route_0_to_1_octave,
        P::Route0To2Octave => &params.route_0_to_2_octave,
        P::Route0To3Octave => &params.route_0_to_3_octave,
        P::Route1To0Octave => &params.route_1_to_0_octave,
        P::Route1To1Octave => &params.route_1_to_1_octave,
        P::Route1To2Octave => &params.route_1_to_2_octave,
        P::Route1To3Octave => &params.route_1_to_3_octave,
        P::Route2To0Octave => &params.route_2_to_0_octave,
        P::Route2To1Octave => &params.route_2_to_1_octave,
        P::Route2To2Octave => &params.route_2_to_2_octave,
        P::Route2To3Octave => &params.route_2_to_3_octave,
        P::Route3To0Octave => &params.route_3_to_0_octave,
        P::Route3To1Octave => &params.route_3_to_1_octave,
        P::Route3To2Octave => &params.route_3_to_2_octave,
        P::Route3To3Octave => &params.route_3_to_3_octave,
        P::Route0To0X => &params.route_0_to_0_x,
        P::Route0To1X => &params.route_0_to_1_x,
        P::Route0To2X => &params.route_0_to_2_x,
        P::Route0To3X => &params.route_0_to_3_x,
        P::Route1To0X => &params.route_1_to_0_x,
        P::Route1To1X => &params.route_1_to_1_x,
        P::Route1To2X => &params.route_1_to_2_x,
        P::Route1To3X => &params.route_1_to_3_x,
        P::Route2To0X => &params.route_2_to_0_x,
        P::Route2To1X => &params.route_2_to_1_x,
        P::Route2To2X => &params.route_2_to_2_x,
        P::Route2To3X => &params.route_2_to_3_x,
        P::Route3To0X => &params.route_3_to_0_x,
        P::Route3To1X => &params.route_3_to_1_x,
        P::Route3To2X => &params.route_3_to_2_x,
        P::Route3To3X => &params.route_3_to_3_x,
        P::Route0To0Y => &params.route_0_to_0_y,
        P::Route0To1Y => &params.route_0_to_1_y,
        P::Route0To2Y => &params.route_0_to_2_y,
        P::Route0To3Y => &params.route_0_to_3_y,
        P::Route1To0Y => &params.route_1_to_0_y,
        P::Route1To1Y => &params.route_1_to_1_y,
        P::Route1To2Y => &params.route_1_to_2_y,
        P::Route1To3Y => &params.route_1_to_3_y,
        P::Route2To0Y => &params.route_2_to_0_y,
        P::Route2To1Y => &params.route_2_to_1_y,
        P::Route2To2Y => &params.route_2_to_2_y,
        P::Route2To3Y => &params.route_2_to_3_y,
        P::Route3To0Y => &params.route_3_to_0_y,
        P::Route3To1Y => &params.route_3_to_1_y,
        P::Route3To2Y => &params.route_3_to_2_y,
        P::Route3To3Y => &params.route_3_to_3_y,
        _ => unreachable!("only modulation amount ids are passed"),
    }
}

pub(crate) fn base_param(operator: usize, destination: DestinationId) -> Option<P> {
    if operator >= OPERATOR_COUNT || !DestinationId::HOST_DESTINATIONS.contains(&destination) {
        return None;
    }
    let metadata = destination.metadata();
    let base = metadata.base?;
    assert!(
        base.range.0 < base.range.1
            && base.default >= base.range.0
            && base.default <= base.range.1
            && base.step > 0.0,
        "destination base-control metadata must define a valid stepped range"
    );
    Some(match metadata.id {
        DestinationId::Carrier => return None,
        DestinationId::Modulator => [
            P::ModulatorAmplitude0,
            P::ModulatorAmplitude1,
            P::ModulatorAmplitude2,
            P::ModulatorAmplitude3,
        ][operator],
        DestinationId::Tune => {
            [P::TunePitch0, P::TunePitch1, P::TunePitch2, P::TunePitch3][operator]
        }
        DestinationId::Octave => [P::OctaveUp0, P::OctaveUp1, P::OctaveUp2, P::OctaveUp3][operator],
        DestinationId::X => [P::XyX0, P::XyX1, P::XyX2, P::XyX3][operator],
        DestinationId::Y => [P::XyY0, P::XyY1, P::XyY2, P::XyY3][operator],
        #[cfg(test)]
        DestinationId::PulseWidth => unreachable!("test-only destination has no base parameter"),
    })
}

pub(crate) fn envelope_config(params: &OrbitFmParams) -> EnvelopeConfig {
    let adsr =
        |attack: &FloatParam, decay: &FloatParam, sustain: &FloatParam, release: &FloatParam| {
            EnvParam {
                attack_s: attack.read(),
                decay_s: decay.read(),
                sustain: sustain.read(),
                release_s: release.read(),
            }
        };
    let mut config = EnvelopeConfig::default();
    config.params = [
        adsr(
            &params.env0_attack,
            &params.env0_decay,
            &params.env0_sustain,
            &params.env0_release,
        ),
        adsr(
            &params.env1_attack,
            &params.env1_decay,
            &params.env1_sustain,
            &params.env1_release,
        ),
        adsr(
            &params.env2_attack,
            &params.env2_decay,
            &params.env2_sustain,
            &params.env2_release,
        ),
        adsr(
            &params.env3_attack,
            &params.env3_decay,
            &params.env3_sustain,
            &params.env3_release,
        ),
    ];
    set_envelope_amounts!(config, params;
        (0, 0, env0_op0_carrier, env0_op0_modulator, env0_op0_tune, env0_op0_octave, env0_op0_x, env0_op0_y),
        (0, 1, env0_op1_carrier, env0_op1_modulator, env0_op1_tune, env0_op1_octave, env0_op1_x, env0_op1_y),
        (0, 2, env0_op2_carrier, env0_op2_modulator, env0_op2_tune, env0_op2_octave, env0_op2_x, env0_op2_y),
        (0, 3, env0_op3_carrier, env0_op3_modulator, env0_op3_tune, env0_op3_octave, env0_op3_x, env0_op3_y),
        (1, 0, env1_op0_carrier, env1_op0_modulator, env1_op0_tune, env1_op0_octave, env1_op0_x, env1_op0_y),
        (1, 1, env1_op1_carrier, env1_op1_modulator, env1_op1_tune, env1_op1_octave, env1_op1_x, env1_op1_y),
        (1, 2, env1_op2_carrier, env1_op2_modulator, env1_op2_tune, env1_op2_octave, env1_op2_x, env1_op2_y),
        (1, 3, env1_op3_carrier, env1_op3_modulator, env1_op3_tune, env1_op3_octave, env1_op3_x, env1_op3_y),
        (2, 0, env2_op0_carrier, env2_op0_modulator, env2_op0_tune, env2_op0_octave, env2_op0_x, env2_op0_y),
        (2, 1, env2_op1_carrier, env2_op1_modulator, env2_op1_tune, env2_op1_octave, env2_op1_x, env2_op1_y),
        (2, 2, env2_op2_carrier, env2_op2_modulator, env2_op2_tune, env2_op2_octave, env2_op2_x, env2_op2_y),
        (2, 3, env2_op3_carrier, env2_op3_modulator, env2_op3_tune, env2_op3_octave, env2_op3_x, env2_op3_y),
        (3, 0, env3_op0_carrier, env3_op0_modulator, env3_op0_tune, env3_op0_octave, env3_op0_x, env3_op0_y),
        (3, 1, env3_op1_carrier, env3_op1_modulator, env3_op1_tune, env3_op1_octave, env3_op1_x, env3_op1_y),
        (3, 2, env3_op2_carrier, env3_op2_modulator, env3_op2_tune, env3_op2_octave, env3_op2_x, env3_op2_y),
        (3, 3, env3_op3_carrier, env3_op3_modulator, env3_op3_tune, env3_op3_octave, env3_op3_x, env3_op3_y),
    );
    config
}

pub(crate) fn routing_matrix(params: &OrbitFmParams) -> OperatorRoutingMatrix {
    let mut matrix = OperatorRoutingMatrix::default();
    set_routing_amounts!(matrix, params;
        (0, 0, route_0_to_0_tune, route_0_to_0_octave, route_0_to_0_x, route_0_to_0_y),
        (0, 1, route_0_to_1_tune, route_0_to_1_octave, route_0_to_1_x, route_0_to_1_y),
        (0, 2, route_0_to_2_tune, route_0_to_2_octave, route_0_to_2_x, route_0_to_2_y),
        (0, 3, route_0_to_3_tune, route_0_to_3_octave, route_0_to_3_x, route_0_to_3_y),
        (1, 0, route_1_to_0_tune, route_1_to_0_octave, route_1_to_0_x, route_1_to_0_y),
        (1, 1, route_1_to_1_tune, route_1_to_1_octave, route_1_to_1_x, route_1_to_1_y),
        (1, 2, route_1_to_2_tune, route_1_to_2_octave, route_1_to_2_x, route_1_to_2_y),
        (1, 3, route_1_to_3_tune, route_1_to_3_octave, route_1_to_3_x, route_1_to_3_y),
        (2, 0, route_2_to_0_tune, route_2_to_0_octave, route_2_to_0_x, route_2_to_0_y),
        (2, 1, route_2_to_1_tune, route_2_to_1_octave, route_2_to_1_x, route_2_to_1_y),
        (2, 2, route_2_to_2_tune, route_2_to_2_octave, route_2_to_2_x, route_2_to_2_y),
        (2, 3, route_2_to_3_tune, route_2_to_3_octave, route_2_to_3_x, route_2_to_3_y),
        (3, 0, route_3_to_0_tune, route_3_to_0_octave, route_3_to_0_x, route_3_to_0_y),
        (3, 1, route_3_to_1_tune, route_3_to_1_octave, route_3_to_1_x, route_3_to_1_y),
        (3, 2, route_3_to_2_tune, route_3_to_2_octave, route_3_to_2_x, route_3_to_2_y),
        (3, 3, route_3_to_3_tune, route_3_to_3_octave, route_3_to_3_x, route_3_to_3_y),
    );
    matrix
}

pub(crate) fn base_param_unit(destination: DestinationId) -> ParamUnit {
    match destination.metadata().unit {
        crate::dsp::destination::DestinationUnit::Semitones => ParamUnit::Semitones,
        crate::dsp::destination::DestinationUnit::Blend
        | crate::dsp::destination::DestinationUnit::Level => ParamUnit::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use truce::prelude::Params;

    #[test]
    fn test_only_destination_has_no_host_binding() {
        let params = OrbitFmParams::default();
        for source in ModulationSource::ALL {
            for operator in 0..OPERATOR_COUNT {
                assert!(amount_param(source, operator, DestinationId::PulseWidth).is_none());
                assert!(
                    amount_param_ref(&params, source, operator, DestinationId::PulseWidth)
                        .is_none()
                );
            }
        }
        for operator in 0..OPERATOR_COUNT {
            assert!(base_param(operator, DestinationId::PulseWidth).is_none());
        }
    }

    #[test]
    fn every_amount_parameter_matches_metadata_and_is_unique() {
        let params = OrbitFmParams::default();
        let infos = params.param_infos();
        let mut ids: Vec<u32> = Vec::new();
        for source in ModulationSource::ALL {
            for operator in 0..OPERATOR_COUNT {
                for destination in DestinationId::HOST_DESTINATIONS {
                    let id = amount_param(source, operator, destination);
                    assert_eq!(id.is_some(), source.supports(destination));
                    assert_eq!(
                        amount_param_ref(&params, source, operator, destination).is_some(),
                        id.is_some()
                    );
                    let Some(id) = id else { continue };
                    ids.push(id.into());
                    let metadata = destination.metadata();
                    let param_ref = amount_param_ref(&params, source, operator, destination)
                        .expect("amount id must have a matching field");
                    assert!(std::ptr::eq(param_ref, param_ref_by_id(&params, id)));
                    let info = infos.iter().find(|info| info.id == id.into()).unwrap();
                    assert_eq!(info.range.min() as f32, metadata.amount_range.0);
                    assert_eq!(info.range.max() as f32, metadata.amount_range.1);
                    let expected = if source == ModulationSource::Envelope(0)
                        && operator == 0
                        && destination == DestinationId::Carrier
                    {
                        1.0
                    } else {
                        0.0
                    };
                    assert_eq!(info.default_plain as f32, expected);
                    assert_eq!(
                        info.unit,
                        match metadata.unit {
                            crate::dsp::destination::DestinationUnit::Semitones =>
                                ParamUnit::Semitones,
                            _ => ParamUnit::None,
                        }
                    );
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 160);
        for invalid_source in [ModulationSource::Envelope(4), ModulationSource::Operator(4)] {
            assert!(
                DestinationId::HOST_DESTINATIONS
                    .into_iter()
                    .all(|destination| amount_param(invalid_source, 0, destination).is_none())
            );
        }
        assert!(
            DestinationId::HOST_DESTINATIONS
                .into_iter()
                .all(|destination| amount_param(
                    ModulationSource::Envelope(0),
                    OPERATOR_COUNT,
                    destination
                )
                .is_none())
        );
    }

    #[test]
    fn base_parameters_match_destination_metadata() {
        let params = OrbitFmParams::default();
        let infos = params.param_infos();
        for operator in 0..OPERATOR_COUNT {
            for destination in DestinationId::HOST_DESTINATIONS {
                let id = base_param(operator, destination);
                let base = destination.metadata().base;
                assert_eq!(id.is_some(), base.is_some());
                if let (Some(id), Some(base)) = (id, base) {
                    let info = infos.iter().find(|info| info.id == id.into()).unwrap();
                    assert_eq!(info.range.min() as f32, base.range.0);
                    assert_eq!(info.range.max() as f32, base.range.1);
                    assert_eq!(info.default_plain as f32, base.default);
                    assert_eq!(info.unit, base_param_unit(destination));
                }
            }
        }
    }

    #[test]
    fn host_amount_values_reach_dsp_configs() {
        let params = OrbitFmParams::default();
        params.env3_op2_y.set_value(-123.4);
        params.route_1_to_3_x.set_value(210.0);
        let envelopes = envelope_config(&params);
        let routes = routing_matrix(&params);
        assert_eq!(envelopes.amount(3, 2, DestinationId::Y), -123.4);
        assert_eq!(routes.amount(1, 3, DestinationId::X), 210.0);
    }

    #[test]
    fn straight_line_readers_match_all_amount_parameter_bindings() {
        fn distinct_amount(
            source: ModulationSource,
            operator: usize,
            destination: DestinationId,
        ) -> f32 {
            let source_slot = source.slot_index().unwrap();
            let destination_count = DestinationId::HOST_DESTINATIONS.len();
            let index = source_slot * OPERATOR_COUNT * destination_count
                + operator * destination_count
                + destination.index();
            (index + 1) as f32 / 1_000.0
        }

        let params = OrbitFmParams::default();
        for source in ModulationSource::ALL {
            for operator in 0..OPERATOR_COUNT {
                for destination in DestinationId::HOST_DESTINATIONS {
                    if let Some(id) = amount_param(source, operator, destination) {
                        param_ref_by_id(&params, id).set_value(distinct_amount(
                            source,
                            operator,
                            destination,
                        ) as f64);
                    }
                }
            }
        }

        let envelopes = envelope_config(&params);
        for envelope in 0..ENVELOPE_COUNT {
            for operator in 0..OPERATOR_COUNT {
                for destination in DestinationId::HOST_DESTINATIONS {
                    assert_eq!(
                        envelopes.amount(envelope, operator, destination),
                        distinct_amount(
                            ModulationSource::Envelope(envelope),
                            operator,
                            destination
                        ),
                        "envelope {envelope}, operator {operator}, destination {destination:?}"
                    );
                }
            }
        }

        let routing = routing_matrix(&params);
        for source in 0..OPERATOR_COUNT {
            for operator in 0..OPERATOR_COUNT {
                for destination in DestinationId::HOST_DESTINATIONS {
                    let modulator = ModulationSource::Operator(source);
                    let expected = if amount_param(modulator, operator, destination).is_some() {
                        distinct_amount(modulator, operator, destination)
                    } else {
                        0.0
                    };
                    assert_eq!(
                        routing.amount(source, operator, destination),
                        expected,
                        "source {source}, operator {operator}, destination {destination:?}"
                    );
                }
            }
        }
    }
}
