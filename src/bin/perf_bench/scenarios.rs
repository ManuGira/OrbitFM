//! Curated benchmark patches and workloads for `OrbitFM`.
//!
//! Every scenario builds on a fresh `Plugin` instance and explicitly pins the
//! parameters that define its patch so defaults changing in a future PR cannot
//! silently turn an intended modulation scenario into an unrouted one.

use orbit_fm::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFmParams, OrbitFmParamsParamId as P,
};
use truce::core::events::{EVENT_LIST_PREALLOC, Event, EventBody, EventList};

pub const SAMPLE_RATE: f64 = 48_000.0;
/// 38,400 samples (0.8 s at 48 kHz) is divisible by 64, 128, 256, and 512, so a
/// dynamic script block never straddles a period boundary.
pub const SCRIPT_PERIOD_SAMPLES: usize = 38_400;

#[derive(Clone, Copy, Debug)]
pub enum Workload {
    HeldNotes { voices: u8 },
    DynamicScript,
}

#[derive(Clone, Copy)]
pub struct ScenarioSpec {
    pub name: &'static str,
    pub block_size: usize,
    pub workload: Workload,
    pub patch: fn(&OrbitFmParams),
    pub expect_sound: bool,
}

const fn held(name: &'static str, voices: u8, block_size: usize) -> ScenarioSpec {
    ScenarioSpec {
        name,
        block_size,
        workload: Workload::HeldNotes { voices },
        patch: base_patch,
        expect_sound: voices > 0,
    }
}

pub fn scenario_specs() -> Vec<ScenarioSpec> {
    vec![
        ScenarioSpec {
            name: "idle_b64",
            block_size: 64,
            workload: Workload::HeldNotes { voices: 0 },
            patch: base_patch,
            expect_sound: false,
        },
        ScenarioSpec {
            name: "idle_b128",
            block_size: 128,
            workload: Workload::HeldNotes { voices: 0 },
            patch: base_patch,
            expect_sound: false,
        },
        ScenarioSpec {
            name: "idle_b256",
            block_size: 256,
            workload: Workload::HeldNotes { voices: 0 },
            patch: base_patch,
            expect_sound: false,
        },
        ScenarioSpec {
            name: "idle_b512",
            block_size: 512,
            workload: Workload::HeldNotes { voices: 0 },
            patch: base_patch,
            expect_sound: false,
        },
        held("voices1_b64", 1, 64),
        held("voices4_b64", 4, 64),
        held("voices8_b64", 8, 64),
        held("voices16_b64", 16, 64),
        held("voices16_b256", 16, 256),
        ScenarioSpec {
            name: "heavy_tune_feedback_16_b64",
            block_size: 64,
            workload: Workload::HeldNotes { voices: 16 },
            patch: heavy_tune_patch,
            expect_sound: true,
        },
        ScenarioSpec {
            name: "xy_modulated_16_b64",
            block_size: 64,
            workload: Workload::HeldNotes { voices: 16 },
            patch: xy_modulated_patch,
            expect_sound: true,
        },
        ScenarioSpec {
            name: "env_pitch_mod_16_b64",
            block_size: 64,
            workload: Workload::HeldNotes { voices: 16 },
            patch: env_pitch_mod_patch,
            expect_sound: true,
        },
        ScenarioSpec {
            name: "midi_automation_stress_b64",
            block_size: 64,
            workload: Workload::DynamicScript,
            patch: dynamic_stress_patch,
            expect_sound: true,
        },
    ]
}

/// Quiet carrier baseline: envelope 0 drives carrier op 0 only, all operator
/// routes are zero, modulator knobs are zero, and all operators stay in default
/// Tune/Octave mode with MIDI-note pitch reference.
pub fn base_patch(params: &OrbitFmParams) {
    params.master_volume.set_value(0.7);
    params.env0_attack.set_value(0.005);
    params.env0_decay.set_value(0.1);
    params.env0_sustain.set_value(0.7);
    params.env0_release.set_value(0.1);

    params.env0_op0_carrier.set_value(1.0);
    params.modulator_amplitude_0.set_value(0.0);
    params.modulator_amplitude_1.set_value(0.0);
    params.modulator_amplitude_2.set_value(0.0);
    params.modulator_amplitude_3.set_value(0.0);

    for mode in [
        &params.coordinate_mode_0,
        &params.coordinate_mode_1,
        &params.coordinate_mode_2,
        &params.coordinate_mode_3,
    ] {
        mode.set_value(OperatorCoordinateMode::TuneOctave);
    }
}

/// Four carriers, three self-feedback routes, Tune/Octave cross-cycles, non-zero
/// octave blend, and strong modulator signals from both knobs and envelope 1.
pub fn heavy_tune_patch(params: &OrbitFmParams) {
    base_patch(params);
    params.env0_op0_carrier.set_value(0.8);
    params.env0_op1_carrier.set_value(0.7);
    params.env0_op2_carrier.set_value(0.6);
    params.env0_op3_carrier.set_value(0.5);

    params.env1_attack.set_value(0.002);
    params.env1_decay.set_value(0.15);
    params.env1_sustain.set_value(0.8);
    params.env1_release.set_value(0.05);
    for assign in [
        &params.env1_op0_modulator,
        &params.env1_op1_modulator,
        &params.env1_op2_modulator,
        &params.env1_op3_modulator,
    ] {
        assign.set_value(0.5);
    }

    params.modulator_amplitude_0.set_value(0.6);
    params.modulator_amplitude_1.set_value(0.5);
    params.modulator_amplitude_2.set_value(0.4);
    params.modulator_amplitude_3.set_value(0.7);

    params.route_0_to_0_tune.set_value(6.0);
    params.route_1_to_1_tune.set_value(5.0);
    params.route_2_to_2_tune.set_value(3.0);
    params.route_0_to_1_tune.set_value(18.0);
    params.route_1_to_2_tune.set_value(14.0);
    params.route_2_to_0_tune.set_value(-9.0);
    params.route_2_to_3_tune.set_value(11.0);
    params.route_3_to_0_tune.set_value(-7.0);
    params.route_1_to_3_tune.set_value(-4.0);
    params.route_0_to_2_octave.set_value(0.25);
    params.route_2_to_3_octave.set_value(-0.2);

    params.octave_up_0.set_value(0.2);
    params.octave_up_1.set_value(0.3);
    params.octave_up_2.set_value(0.1);
    params.octave_up_3.set_value(0.4);
}

/// All four operators in X/Y coordinate mode with operator pitch references,
/// X and Y routes, and envelope X/Y assignments. Displacements are bounded so
/// spiral points stay well above the unmappable pitch -64 center.
pub fn xy_modulated_patch(params: &OrbitFmParams) {
    base_patch(params);
    for mode in [
        &params.coordinate_mode_0,
        &params.coordinate_mode_1,
        &params.coordinate_mode_2,
        &params.coordinate_mode_3,
    ] {
        mode.set_value(OperatorCoordinateMode::Xy);
    }

    params
        .pitch_reference_0
        .set_value(OperatorPitchReference::MidiNote);
    params
        .pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    params
        .pitch_reference_2
        .set_value(OperatorPitchReference::Constant60);
    params
        .pitch_reference_3
        .set_value(OperatorPitchReference::Operator2);

    params.env0_op0_carrier.set_value(0.8);
    params.env0_op1_carrier.set_value(0.6);
    params.env0_op2_carrier.set_value(0.7);
    params.env0_op3_carrier.set_value(0.5);

    params.modulator_amplitude_0.set_value(0.4);
    params.modulator_amplitude_1.set_value(0.35);
    params.modulator_amplitude_2.set_value(0.3);
    params.modulator_amplitude_3.set_value(0.4);

    params.xy_x_0.set_value(20.0);
    params.xy_x_1.set_value(-30.0);
    params.xy_x_2.set_value(15.0);
    params.xy_x_3.set_value(-20.0);
    params.xy_y_0.set_value(10.0);
    params.xy_y_1.set_value(20.0);
    params.xy_y_2.set_value(-15.0);
    params.xy_y_3.set_value(25.0);

    params.route_0_to_1_x.set_value(45.0);
    params.route_1_to_0_x.set_value(-40.0);
    params.route_2_to_3_x.set_value(42.0);
    params.route_3_to_2_x.set_value(-35.0);
    params.route_0_to_2_x.set_value(25.0);
    params.route_1_to_1_x.set_value(20.0);

    params.route_0_to_1_y.set_value(-42.0);
    params.route_2_to_1_y.set_value(35.0);
    params.route_3_to_0_y.set_value(-30.0);
    params.route_2_to_2_y.set_value(20.0);

    params.env1_op0_x.set_value(15.0);
    params.env1_op1_x.set_value(-12.0);
    params.env1_op2_y.set_value(10.0);
    params.env1_op3_y.set_value(-10.0);
}

/// Tune/Octave mode with envelope Tune and Octave assignments but no operator
/// routes, forcing per-sample modulated pitch resolution from envelopes alone.
pub fn env_pitch_mod_patch(params: &OrbitFmParams) {
    base_patch(params);
    params.env0_op1_carrier.set_value(0.5);
    params.env0_op2_carrier.set_value(0.5);
    params.env1_sustain.set_value(0.4);

    params.tune_pitch_0.set_value(-3.0);
    params.tune_pitch_1.set_value(2.0);
    params.tune_pitch_2.set_value(5.0);
    params.tune_pitch_3.set_value(-2.0);

    params.env0_op0_tune.set_value(6.0);
    params.env0_op1_tune.set_value(-5.0);
    params.env0_op2_tune.set_value(4.0);
    params.env1_op3_tune.set_value(-6.0);
    params.env0_op0_octave.set_value(0.2);
    params.env1_op2_octave.set_value(0.15);
}

/// Short release and active modulation for the MIDI + parameter automation
/// stress script, which keeps the 16-voice pool saturated and stealing.
pub fn dynamic_stress_patch(params: &OrbitFmParams) {
    heavy_tune_patch(params);
    params.env0_release.set_value(0.05);
}

/// Prebuilt MIDI note-on list (offsets all zero) for held-note scenarios.
pub fn held_note_events(voices: u8) -> EventList {
    let mut events = EventList::with_capacity(EVENT_LIST_PREALLOC);
    for index in 0..voices {
        let note = 48_u8.saturating_add(index);
        events.push(Event::new(
            0,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note,
                velocity: 110,
            },
        ));
    }
    events
}

/// Builds a deterministic, position-sorted script covering one period.
///
/// `EventBody::ParamChange` values are plain units: `process_chunked` applies
/// them with `params.set_plain`. Offsets `+10` coalesce into the leading
/// sub-block while offsets `+45` exceed `min_subblock_samples` (32) inside a
/// 64-sample block and force sub-block splitting.
pub fn build_stress_script() -> Vec<(usize, EventBody)> {
    const CHORD_NOTES: [[u8; 3]; 8] = [
        [48, 55, 62],
        [50, 57, 64],
        [52, 59, 67],
        [53, 60, 69],
        [55, 62, 71],
        [52, 60, 67],
        [50, 58, 65],
        [48, 55, 64],
    ];

    let mut script = Vec::with_capacity(3_000);
    for step in 0..(SCRIPT_PERIOD_SAMPLES / 128) {
        let base = step * 128;
        let chord = CHORD_NOTES[step % CHORD_NOTES.len()];
        for &note in &chord {
            script.push((
                base,
                EventBody::NoteOn {
                    group: 0,
                    channel: 0,
                    note,
                    velocity: 100,
                },
            ));
            script.push((
                base + 96,
                EventBody::NoteOff {
                    group: 0,
                    channel: 0,
                    note,
                    velocity: 0,
                },
            ));
        }
    }

    for step in 0..(SCRIPT_PERIOD_SAMPLES / 64) {
        let phase = (step % 64) as f64 / 64.0;
        let tune = -20.0 + 40.0 * (1.0 - (2.0 * phase - 1.0).abs());
        script.push((
            step * 64 + 10,
            EventBody::ParamChange {
                id: u32::from(P::Route0To1Tune),
                value: tune,
            },
        ));

        let (param_id, value) = if step % 2 == 0 {
            (
                u32::from(P::OctaveUp0),
                0.5 + 0.45 * ((step as f64 * 0.05).sin()),
            )
        } else {
            (
                u32::from(P::ModulatorAmplitude0),
                0.5 + 0.3 * ((step as f64 * 0.037).sin()),
            )
        };
        script.push((
            step * 64 + 45,
            EventBody::ParamChange {
                id: param_id,
                value,
            },
        ));
    }

    script.sort_by_key(|entry| entry.0);
    debug_assert!(
        script.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "script must be sorted by sample position"
    );
    debug_assert!(
        script
            .last()
            .is_some_and(|entry| entry.0 < SCRIPT_PERIOD_SAMPLES),
        "script events must stay within one period"
    );
    script
}

/// Appends all script events in `[block_pos, block_pos + block_size)` with
/// block-relative sample offsets into `out` (reusing `out`'s capacity).
pub fn fill_script_block_events(
    script: &[(usize, EventBody)],
    block_pos_in_period: usize,
    block_size: usize,
    out: &mut EventList,
) {
    assert_eq!(
        SCRIPT_PERIOD_SAMPLES % block_size,
        0,
        "script period must be a whole multiple of block_size"
    );
    let block_end = block_pos_in_period + block_size;
    assert!(
        block_end <= SCRIPT_PERIOD_SAMPLES,
        "block must not cross script period boundary"
    );

    out.clear();
    let first = script.partition_point(|entry| entry.0 < block_pos_in_period);
    for &(pos, body) in &script[first..] {
        if pos >= block_end {
            break;
        }
        let offset = u32::try_from(pos - block_pos_in_period).unwrap_or(0);
        out.push(Event::new(offset, body));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_script_is_sorted_bounded_and_fills_blocks_without_allocation() {
        let script = build_stress_script();
        assert!(!script.is_empty());
        let mut out = EventList::with_capacity(EVENT_LIST_PREALLOC);
        // Pre-fill once so EventList capacity is reserved before measuring.
        fill_script_block_events(&script, 0, 64, &mut out);
        let before = crate::memory::thread_alloc_counts();

        for block_index in 0..(SCRIPT_PERIOD_SAMPLES / 64) {
            fill_script_block_events(&script, block_index * 64, 64, &mut out);
            assert!(out.len() < EVENT_LIST_PREALLOC);
            assert!(out.len() >= 2, "every 64-sample block should carry events");
        }

        if let (Some(before), Some(after)) = (before, crate::memory::thread_alloc_counts()) {
            assert_eq!(
                after.calls, before.calls,
                "block event fill must not allocate"
            );
        }
    }

    #[test]
    fn scenarios_cover_unique_names_and_expected_idle_voice_counts() {
        let specs = scenario_specs();
        for (index, spec) in specs.iter().enumerate() {
            assert!(
                specs[..index].iter().all(|other| other.name != spec.name),
                "duplicate scenario name {}",
                spec.name
            );
            match spec.workload {
                Workload::HeldNotes { voices } => assert_eq!(spec.expect_sound, voices > 0),
                Workload::DynamicScript => assert!(spec.expect_sound),
            }
        }
    }
}
