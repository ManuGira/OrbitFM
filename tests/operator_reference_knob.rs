//! Increment 13 regressions: operator pitch references read the referenced
//! operator's pre-assignment knob pitch (the spiral's empty-circle pitch).

use orbit_fm::{OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams};
use truce::prelude::{Event, EventBody, EventList};
use truce_test::BlockRunner;

const SAMPLE_RATE: f64 = 48_000.0;
const BLOCK_SIZES: [usize; 5] = [64, 19, 257, 73, 128];

#[derive(Debug)]
struct Capture {
    audio_bits: Vec<u32>,
    result_bits: Vec<[u32; 64]>,
    base_bits: Vec<[u32; 4]>,
    first_mod: Vec<[f32; 4]>,
    effective_references: Vec<[u32; 4]>,
    displayed_voices: Vec<Option<usize>>,
    peak: f32,
}

fn note_on_event(note: u8, velocity: u8) -> EventBody {
    EventBody::NoteOn {
        group: 0,
        channel: 0,
        note,
        velocity,
    }
}

fn note_off_event(note: u8) -> EventBody {
    EventBody::NoteOff {
        group: 0,
        channel: 0,
        note,
        velocity: 0,
    }
}

fn base_patch() -> OrbitFmParams {
    let params = OrbitFmParams::default();
    params.master_volume.set_value(0.8);
    params.env0_attack.set_value(0.015);
    params.env0_decay.set_value(0.2);
    params.env0_sustain.set_value(0.35);
    params.env0_release.set_value(0.08);
    params.env1_attack.set_value(0.004);
    params.env1_decay.set_value(0.1);
    params.env1_sustain.set_value(0.7);
    params.env1_release.set_value(0.06);
    params.env0_op1_carrier.set_value(0.6);
    params.env0_op2_carrier.set_value(0.5);
    params.env0_op3_carrier.set_value(0.4);
    params.modulator_amplitude_0.set_value(0.75);
    params.modulator_amplitude_1.set_value(0.65);
    params.modulator_amplitude_2.set_value(0.5);
    params.modulator_amplitude_3.set_value(0.7);
    params
}

/// Renders variable-sized blocks with non-zero event offsets and block-boundary
/// parameter updates, capturing f32 bits of all audio and per-block snapshots.
fn render_capture(
    params: &OrbitFmParams,
    total_frames: usize,
    schedule: &[(usize, EventBody)],
    update_at_block: &dyn Fn(&OrbitFmParams, usize),
) -> Capture {
    let mut runner = BlockRunner::<OrbitFm>::new(params).sample_rate(SAMPLE_RATE);
    let mut capture = Capture {
        audio_bits: Vec::new(),
        result_bits: Vec::new(),
        base_bits: Vec::new(),
        first_mod: Vec::new(),
        effective_references: Vec::new(),
        displayed_voices: Vec::new(),
        peak: 0.0,
    };
    let mut start = 0_usize;
    let mut block_index = 0_usize;
    while start < total_frames {
        update_at_block(params, start);
        let frames = BLOCK_SIZES[block_index % BLOCK_SIZES.len()].min(total_frames - start);
        let input = vec![0.0_f32; frames];
        let inputs = vec![input.as_slice(), input.as_slice()];
        let mut events = EventList::with_capacity(schedule.len());
        for (at, body) in schedule {
            if (*at >= start) && (*at < start + frames) {
                events.push(Event::new((*at - start) as u32, *body));
            }
        }
        let output = runner.run(params, &inputs, &events);
        for channel in &output.audio {
            for sample in channel {
                assert!(sample.is_finite());
                capture.peak = capture.peak.max(sample.abs());
                capture.audio_bits.push(sample.to_bits());
            }
        }
        let frame = params.pitch_snapshot.read_latest().unwrap();
        let mut result = [0_u32; 64];
        for (slot, pitch) in frame.result_pitches.iter().flatten().enumerate() {
            result[slot] = pitch.to_bits();
        }
        capture.result_bits.push(result);
        capture.base_bits.push(frame.base_pitches.map(f32::to_bits));
        capture.first_mod.push(frame.first_coordinate_modulations);
        capture
            .effective_references
            .push(frame.effective_references);
        capture.displayed_voices.push(frame.displayed_voice);
        start += frames;
        block_index += 1;
    }
    capture
}

fn modulated_source_patch(reference_0: OperatorPitchReference) -> OrbitFmParams {
    let params = base_patch();
    params.pitch_reference_0.set_value(reference_0);
    params.env0_op0_tune.set_value(18.0);
    params.route_3_to_0_tune.set_value(6.0);
    // Op 1 routes to op 2 Tune as specified by the increment 13 acceptance test.
    params.route_1_to_2_tune.set_value(5.0);
    params
}

fn standard_schedule() -> Vec<(usize, EventBody)> {
    vec![
        (0, note_on_event(67, 110)),
        (3_100, note_on_event(62, 96)),
        (9_200, note_on_event(74, 127)),
        (14_700, note_off_event(67)),
        (18_900, note_off_event(62)),
        (
            21_000,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 74,
                velocity: 0,
            },
        ),
    ]
}

fn first_vec_diff<T: PartialEq>(a: &[T], b: &[T]) -> Option<usize> {
    assert_eq!(a.len(), b.len(), "lengths differ");
    a.iter().zip(b).position(|(x, y)| x != y)
}

#[test]
fn tune_case_a_and_case_b_match_bit_exactly_with_modulated_source() {
    let schedule = standard_schedule();
    for reference in [
        OperatorPitchReference::MidiNote,
        OperatorPitchReference::Constant60,
    ] {
        // Identical knobs in both runs (tune_pitch_0 = 0); only pitch_reference_1 differs.
        for tune1 in [0.0, 5.25, -3.75] {
            let params_a = modulated_source_patch(reference);
            params_a.tune_pitch_0.set_value(0.0);
            params_a.tune_pitch_1.set_value(tune1);
            params_a.pitch_reference_1.set_value(reference);

            let params_b = modulated_source_patch(reference);
            params_b.tune_pitch_0.set_value(0.0);
            params_b.tune_pitch_1.set_value(tune1);
            params_b
                .pitch_reference_1
                .set_value(OperatorPitchReference::Operator0);

            let update = |p: &OrbitFmParams, start: usize| {
                if start >= 8_000 {
                    p.env0_op0_tune.set_value(-11.5);
                    p.route_3_to_0_tune.set_value(-4.0);
                }
            };
            let ca = render_capture(&params_a, 24_000, &schedule, &update);
            let cb = render_capture(&params_b, 24_000, &schedule, &update);

            assert!(ca.peak > 0.05, "expected sounding output");
            assert_eq!(
                first_vec_diff(&ca.audio_bits, &cb.audio_bits),
                None,
                "audio differs for {reference:?} tune1={tune1}"
            );
            assert_eq!(
                first_vec_diff(&ca.result_bits, &cb.result_bits),
                None,
                "per-block result_pitch differs for {reference:?} tune1={tune1}"
            );
            assert_eq!(
                first_vec_diff(&ca.base_bits, &cb.base_bits),
                None,
                "knob base pitches differ for {reference:?} tune1={tune1}"
            );
            assert!(
                ca.first_mod.iter().any(|m| m[0].abs() > 1.0),
                "source operator 0 pitch modulation must be active (non-vacuous test)"
            );
            assert!(ca.displayed_voices.iter().enumerate().any(|(i, voice)| {
                voice.is_some_and(|v| {
                    let b0 = f32::from_bits(ca.base_bits[i][0]);
                    let r0 = f32::from_bits(ca.result_bits[i][v * 4]);
                    (r0 - b0).abs() > 1.0
                })
            }));
            for (i, voice) in ca.displayed_voices.iter().enumerate() {
                if let Some(v) = voice {
                    let r1 = f32::from_bits(ca.result_bits[i][v * 4 + 1]);
                    let b1 = f32::from_bits(ca.base_bits[i][1]);
                    let m1 = ca.first_mod[i][1];
                    assert!((r1 - (b1 + m1)).abs() < 1e-5);
                }
            }
        }
    }
}

#[test]
fn changing_source_assignments_does_not_change_dependent_result_pitch() {
    let schedule = standard_schedule();
    let r1 = modulated_source_patch(OperatorPitchReference::MidiNote);
    r1.pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    r1.tune_pitch_0.set_value(2.5);
    r1.tune_pitch_1.set_value(-1.25);

    let r2 = modulated_source_patch(OperatorPitchReference::MidiNote);
    r2.pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    r2.tune_pitch_0.set_value(2.5);
    r2.tune_pitch_1.set_value(-1.25);
    r2.env0_op0_tune.set_value(-30.0);
    r2.route_3_to_0_tune.set_value(15.0);

    let c1 = render_capture(&r1, 24_000, &schedule, &|_, _| {});
    let c2 = render_capture(&r2, 24_000, &schedule, &|_, _| {});

    let column = |c: &Capture, op: usize| -> Vec<Vec<u32>> {
        c.result_bits
            .iter()
            .map(|row| (0..16).map(|v| row[v * 4 + op]).collect())
            .collect()
    };
    assert_ne!(
        first_vec_diff(&column(&c1, 0), &column(&c2, 0)),
        None,
        "op 0 result_pitch must differ between the two assignment runs"
    );
    assert_eq!(
        first_vec_diff(&column(&c1, 1), &column(&c2, 1)),
        None,
        "op 1 result_pitch must not inherit op 0 assignment/route modulation"
    );
}

#[test]
fn xy_case_a_and_case_b_match_bit_exactly_with_source_x_and_tune_modulation() {
    let schedule = standard_schedule();

    // Subcase 1: op 0 in TuneOctave with heavy Tune modulation, op 1 in Xy mode.
    for (xy_ref_a, ref_0) in [
        (
            OperatorPitchReference::Center,
            OperatorPitchReference::Center,
        ),
        (
            OperatorPitchReference::MidiNote,
            OperatorPitchReference::MidiNote,
        ),
    ] {
        let params_a = modulated_source_patch(ref_0);
        params_a
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::Xy);
        params_a.pitch_reference_1.set_value(xy_ref_a);
        params_a.xy_x_1.set_value(12.0);
        params_a.xy_y_1.set_value(-7.5);
        params_a.env1_op1_x.set_value(9.0);
        params_a.env1_op1_y.set_value(-5.0);

        let params_b = modulated_source_patch(ref_0);
        params_b
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::Xy);
        params_b
            .pitch_reference_1
            .set_value(OperatorPitchReference::Operator0);
        params_b.xy_x_1.set_value(12.0);
        params_b.xy_y_1.set_value(-7.5);
        params_b.env1_op1_x.set_value(9.0);
        params_b.env1_op1_y.set_value(-5.0);
        params_b.tune_pitch_0.set_value(0.0);
        params_a.tune_pitch_0.set_value(0.0);

        let ca = render_capture(&params_a, 24_000, &schedule, &|_, _| {});
        let cb = render_capture(&params_b, 24_000, &schedule, &|_, _| {});
        assert!(ca.peak > 0.05);
        assert_eq!(
            first_vec_diff(&ca.audio_bits, &cb.audio_bits),
            None,
            "X/Y audio differs ({xy_ref_a:?})"
        );
        assert_eq!(
            first_vec_diff(&ca.result_bits, &cb.result_bits),
            None,
            "X/Y result_pitch differs"
        );
    }

    // Subcase 2: op 0 itself in Xy mode at Spiral center with zero knob X/Y.
    // Its empty-circle pitch is exactly -64 st (Center), independent of X/Y modulation.
    let params_a = base_patch();
    params_a
        .coordinate_mode_0
        .set_value(OperatorCoordinateMode::Xy);
    params_a
        .coordinate_mode_1
        .set_value(OperatorCoordinateMode::Xy);
    params_a
        .pitch_reference_0
        .set_value(OperatorPitchReference::Center);
    params_a.xy_x_0.set_value(0.0);
    params_a.xy_y_0.set_value(0.0);
    params_a.env1_op0_x.set_value(22.0);
    params_a.env1_op0_y.set_value(-17.0);
    // Host Constant60 in Xy maps to Center (-64) effective reference; it must match
    // Operator(0) whose empty-circle pitch is also -64.
    params_a
        .pitch_reference_1
        .set_value(OperatorPitchReference::Constant60);
    params_a.xy_x_1.set_value(15.0);
    params_a.xy_y_1.set_value(10.0);

    let params_b = base_patch();
    params_b
        .coordinate_mode_0
        .set_value(OperatorCoordinateMode::Xy);
    params_b
        .coordinate_mode_1
        .set_value(OperatorCoordinateMode::Xy);
    params_b
        .pitch_reference_0
        .set_value(OperatorPitchReference::Center);
    params_b.xy_x_0.set_value(0.0);
    params_b.xy_y_0.set_value(0.0);
    params_b.env1_op0_x.set_value(22.0);
    params_b.env1_op0_y.set_value(-17.0);
    params_b
        .pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    params_b.xy_x_1.set_value(15.0);
    params_b.xy_y_1.set_value(10.0);

    let ca = render_capture(&params_a, 24_000, &schedule, &|_, _| {});
    let cb = render_capture(&params_b, 24_000, &schedule, &|_, _| {});
    assert!(ca.peak > 0.05);
    assert_eq!(
        first_vec_diff(&ca.audio_bits, &cb.audio_bits),
        None,
        "Xy-source X/Y audio differs"
    );
    assert_eq!(
        first_vec_diff(&ca.result_bits, &cb.result_bits),
        None,
        "Xy-source X/Y result_pitch differs"
    );
    for base in &ca.base_bits {
        assert_eq!(
            f32::from_bits(base[0]),
            -64.0,
            "op 0 knob pitch must be Center"
        );
    }
}

#[test]
fn multi_level_chain_matches_flat_knob_sum_bit_exactly() {
    let schedule = standard_schedule();

    let chain = base_patch();
    chain
        .pitch_reference_0
        .set_value(OperatorPitchReference::Constant60);
    chain.tune_pitch_0.set_value(2.0);
    chain
        .pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    chain.tune_pitch_1.set_value(-3.0);
    chain
        .pitch_reference_2
        .set_value(OperatorPitchReference::Operator1);
    chain.tune_pitch_2.set_value(4.0);
    chain
        .pitch_reference_3
        .set_value(OperatorPitchReference::Operator2);
    chain.tune_pitch_3.set_value(1.0);
    chain.env0_op0_tune.set_value(16.0);
    chain.env1_op1_tune.set_value(-12.0);
    chain.route_0_to_2_tune.set_value(7.5);
    chain.env0_op3_tune.set_value(5.0);
    chain.modulator_amplitude_0.set_value(0.8);

    let flat = base_patch();
    flat.pitch_reference_0
        .set_value(OperatorPitchReference::Constant60);
    flat.tune_pitch_0.set_value(2.0);
    flat.pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    flat.tune_pitch_1.set_value(-3.0);
    flat.pitch_reference_2
        .set_value(OperatorPitchReference::Operator1);
    flat.tune_pitch_2.set_value(4.0);
    // op 3 references Constant 60 directly with equivalent summed knob Tune.
    flat.pitch_reference_3
        .set_value(OperatorPitchReference::Constant60);
    flat.tune_pitch_3.set_value(4.0);
    flat.env0_op0_tune.set_value(16.0);
    flat.env1_op1_tune.set_value(-12.0);
    flat.route_0_to_2_tune.set_value(7.5);
    flat.env0_op3_tune.set_value(5.0);
    flat.modulator_amplitude_0.set_value(0.8);

    let cc = render_capture(&chain, 24_000, &schedule, &|_, _| {});
    let cf = render_capture(&flat, 24_000, &schedule, &|_, _| {});
    assert!(cc.peak > 0.05);
    assert_eq!(
        first_vec_diff(&cc.audio_bits, &cf.audio_bits),
        None,
        "chain vs flat audio differs"
    );
    assert_eq!(
        first_vec_diff(&cc.result_bits, &cf.result_bits),
        None,
        "chain vs flat result_pitch differs"
    );
    for base in &cc.base_bits {
        assert_eq!(
            base.map(f32::from_bits),
            [62.0, 59.0, 63.0, 64.0],
            "knob chain base pitches must ignore per-sample modulation"
        );
    }
}

#[test]
fn cyclic_and_self_references_are_rejected_and_last_valid_config_keeps_sounding() {
    let params = base_patch();
    params
        .pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE);
    let input = [0.0_f32; 128];
    let mut events = EventList::with_capacity(1);
    events.push(Event::new(0, note_on_event(64, 120)));
    let first = runner.run(&params, &[&input], &events);
    assert!(first.audio.iter().flatten().any(|s| *s != 0.0));
    let valid_frame = params.pitch_snapshot.read_latest().unwrap();
    assert_eq!(valid_frame.effective_references[1], 2); // Operator(0)

    // Cycle: op 0 references op 1 while op 1 references op 0.
    params
        .pitch_reference_0
        .set_value(OperatorPitchReference::Operator1);
    let empty = EventList::with_capacity(0);
    let out_cycle = runner.run(&params, &[&input], &empty);
    assert!(out_cycle.audio.iter().flatten().all(|s| s.is_finite()));
    let cycle_frame = params.pitch_snapshot.read_latest().unwrap();
    assert_eq!(
        cycle_frame.effective_references,
        valid_frame.effective_references
    );

    // Self reference on op 2 is also rejected.
    params
        .pitch_reference_2
        .set_value(OperatorPitchReference::Operator2);
    let out_self = runner.run(&params, &[&input], &empty);
    assert!(out_self.audio.iter().flatten().all(|s| s.is_finite()));
    let self_frame = params.pitch_snapshot.read_latest().unwrap();
    assert_eq!(
        self_frame.effective_references,
        valid_frame.effective_references
    );
}

#[test]
fn modulated_operator_references_render_realtime_clean_under_polyphony() {
    let params = OrbitFmParams::default();
    params.env0_op0_carrier.set_value(1.0);
    params.env0_op1_carrier.set_value(1.0);
    params.env0_op2_carrier.set_value(0.8);
    params.env0_op0_modulator.set_value(0.8);
    params.env0_op1_modulator.set_value(0.8);
    params.modulator_amplitude_0.set_value(0.7);
    params.modulator_amplitude_1.set_value(0.6);
    params.env0_op0_tune.set_value(14.0);
    params.env1_op1_tune.set_value(-9.0);
    params.env1_op2_x.set_value(20.0);
    params
        .pitch_reference_1
        .set_value(OperatorPitchReference::Operator0);
    params
        .pitch_reference_2
        .set_value(OperatorPitchReference::Operator1);
    params
        .pitch_reference_3
        .set_value(OperatorPitchReference::Operator2);
    params.route_0_to_3_tune.set_value(5.0);
    params.route_3_to_1_tune.set_value(-4.0);

    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE);
    let input = [0.0_f32; 128];
    let mut blocks = Vec::new();
    for b in 0..120_usize {
        let mut events = EventList::with_capacity(4);
        if b == 0 || b == 30 || b == 60 {
            for note in 48..60 {
                events.push(Event::new(0, note_on_event(note, 110)));
            }
        }
        if b == 45 || b == 90 {
            for note in 48..54 {
                events.push(Event::new(37, note_off_event(note)));
            }
        }
        blocks.push(events);
    }

    let peak = truce_test::assert_realtime_clean(|| {
        let mut peak = 0.0_f32;
        for events in &blocks {
            let out = runner.run(&params, &[&input, &input], events);
            for sample in out.audio.iter().flatten() {
                if !sample.is_finite() {
                    peak = f32::NAN;
                } else {
                    peak = peak.max(sample.abs());
                }
            }
        }
        peak
    });
    assert!(peak.is_finite() && peak > 0.05);
}
