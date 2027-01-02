use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use orbit_fm::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams,
    OrbitFmParamsParamId as P,
};
use truce::params::Params;
use truce::prelude::{Event, EventBody, EventList};
use truce_test::BlockRunner;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
const BLOCK_SIZES: [usize; 5] = [64, 19, 257, 73, 128];

#[derive(Clone, Copy)]
enum Midi {
    NoteOn(u8, u8),
    NoteOff(u8),
}

fn event(at: usize, midi: Midi) -> (usize, Midi) {
    (at, midi)
}

fn fnv_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn note_on(note: u8, velocity: u8) -> Midi {
    Midi::NoteOn(note, velocity)
}

fn note_off(note: u8) -> Midi {
    Midi::NoteOff(note)
}

fn prepare_params(case: usize) -> OrbitFmParams {
    let params = OrbitFmParams::default();
    params.master_volume.set_value(1.0);
    params.env0_attack.set_value(0.0);
    params.env0_decay.set_value(0.0);
    params.env0_sustain.set_value(1.0);
    params.env0_release.set_value(0.08);

    match case {
        1 => {
            params.env0_op1_carrier.set_value(0.6);
            params.modulator_amplitude_0.set_value(0.5);
            params.modulator_amplitude_1.set_value(0.7);
            params.route_0_to_0_tune.set_value(3.25);
            params.route_1_to_0_tune.set_value(5.5);
        }
        2 => {
            params.env0_op1_carrier.set_value(0.8);
            params.modulator_amplitude_0.set_value(0.75);
            params.modulator_amplitude_1.set_value(0.65);
            params.route_0_to_1_tune.set_value(7.0);
            params.route_1_to_0_tune.set_value(-4.5);
            params.route_0_to_1_octave.set_value(0.35);
            params.route_1_to_0_octave.set_value(-0.2);
        }
        3 => {
            params
                .coordinate_mode_0
                .set_value(OperatorCoordinateMode::Xy);
            params
                .coordinate_mode_1
                .set_value(OperatorCoordinateMode::Xy);
            params
                .coordinate_mode_2
                .set_value(OperatorCoordinateMode::Xy);
            params
                .pitch_reference_1
                .set_value(OperatorPitchReference::Operator0);
            params
                .pitch_reference_2
                .set_value(OperatorPitchReference::Operator1);
            params.xy_x_0.set_value(44.0);
            params.xy_y_0.set_value(-31.0);
            params.xy_x_1.set_value(-16.0);
            params.xy_y_1.set_value(27.5);
            params.env0_op0_x.set_value(11.25);
            params.env0_op0_y.set_value(-8.5);
            params.route_1_to_0_x.set_value(3.75);
            params.route_2_to_1_y.set_value(-2.25);
        }
        4 => {
            params
                .pitch_reference_0
                .set_value(OperatorPitchReference::Constant60);
            params.xy_x_0.set_value(81.0);
            params.xy_y_0.set_value(-43.0);
        }
        5 => {
            params
                .pitch_reference_1
                .set_value(OperatorPitchReference::Operator0);
            params
                .pitch_reference_2
                .set_value(OperatorPitchReference::Operator1);
            params.env0_op0_tune.set_value(0.0);
            params.env0_op1_tune.set_value(6.5);
            params.env1_op0_octave.set_value(0.0);
            params.route_0_to_0_tune.set_value(1.25);
            params.route_2_to_1_tune.set_value(-2.0);
        }
        6 => {
            params.env0_op1_carrier.set_value(0.6);
            params.env0_op2_carrier.set_value(0.35);
            params.env1_op0_modulator.set_value(0.45);
            params.env2_op1_x.set_value(17.0);
            params.env3_op2_y.set_value(-21.0);
            params.route_0_to_1_x.set_value(1.5);
            params.route_2_to_2_y.set_value(-3.0);
            params.modulator_amplitude_0.set_value(0.8);
            params.modulator_amplitude_1.set_value(0.65);
        }
        7 => {
            params.modulator_amplitude_0.set_value(0.9);
            params.modulator_amplitude_1.set_value(-0.6);
            params.tune_pitch_0.set_value(42.0);
            params.route_0_to_0_tune.set_value(128.0);
            params.route_1_to_0_tune.set_value(-9.0);
            params.env0_op0_tune.set_value(-12.0);
        }
        8 => {
            params.env0_op1_carrier.set_value(0.4);
            params.modulator_amplitude_0.set_value(0.6);
        }
        9 => {
            params.modulator_amplitude_0.set_value(0.8);
            params.route_0_to_0_tune.set_value(2.0);
            params.octave_up_0.set_value(0.4);
        }
        _ => {}
    }
    params
}

fn schedule(case: usize) -> Vec<(usize, Midi)> {
    match case {
        0 => vec![event(0, note_on(69, 127)), event(12_000, note_off(69))],
        1 => vec![event(0, note_on(60, 127)), event(19_000, note_off(60))],
        2 => vec![event(0, note_on(64, 127)), event(18_000, note_off(64))],
        3 => vec![event(0, note_on(69, 120)), event(18_000, note_off(69))],
        4 => vec![event(0, note_on(62, 127)), event(18_000, note_off(62))],
        5 => vec![event(0, note_on(67, 127)), event(19_000, note_off(67))],
        6 => {
            let mut events = (48..64)
                .map(|note| event(0, note_on(note, 108)))
                .collect::<Vec<_>>();
            events.extend([
                event(1_024, note_on(76, 127)),
                event(2_048, note_on(79, 120)),
                event(9_000, note_off(60)),
                event(9_100, note_off(61)),
                event(9_200, note_off(62)),
                event(9_300, note_off(63)),
            ]);
            events
        }
        7 => vec![
            event(0, note_on(127, 127)),
            event(9_000, note_off(127)),
            event(10_000, note_on(24, 127)),
            event(19_000, note_off(24)),
        ],
        8 => vec![event(0, note_on(57, 127)), event(3_000, note_off(57))],
        _ => vec![event(0, note_on(72, 127)), event(19_000, note_off(72))],
    }
}

fn update_at_block(params: &OrbitFmParams, case: usize, start: usize) {
    match case {
        4 => {
            let (mode, reference) = if start < 4_000 {
                (
                    OperatorCoordinateMode::TuneOctave,
                    OperatorPitchReference::MidiNote,
                )
            } else if start < 8_000 {
                (OperatorCoordinateMode::Xy, OperatorPitchReference::Center)
            } else if start < 12_000 {
                (
                    OperatorCoordinateMode::TuneOctave,
                    OperatorPitchReference::Constant60,
                )
            } else {
                (
                    OperatorCoordinateMode::Xy,
                    OperatorPitchReference::Constant60,
                )
            };
            params.coordinate_mode_0.set_value(mode);
            params.pitch_reference_0.set_value(reference);
        }
        9 if (4_000..8_000).contains(&start) => {
            params.tune_pitch_0.set_value(-11.5);
            params.octave_up_0.set_value(0.85);
            params.route_0_to_0_tune.set_value(-6.0);
            params.modulator_amplitude_0.set_value(0.35);
            params.env0_op0_tune.set_value(3.0);
        }
        9 if start >= 8_000 => {
            params.route_0_to_0_tune.set_value(9.0);
            params.env0_op0_octave.set_value(0.45);
        }
        _ => {}
    }
}

fn render_scenario(case: usize) -> String {
    let params = prepare_params(case);
    let sample_rate = if case == 8 { 8_000.0 } else { 48_000.0 };
    let stereo = case == 0;
    let total_frames = if case == 8 { 4_000 } else { 24_000 };
    let events = schedule(case);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(sample_rate);
    let mut audio_hash = FNV_OFFSET_BASIS;
    let mut output_samples = 0_usize;
    let mut start = 0_usize;
    let mut block_index = 0_usize;

    while start < total_frames {
        update_at_block(&params, case, start);
        let frames = BLOCK_SIZES[block_index % BLOCK_SIZES.len()].min(total_frames - start);
        let input = vec![0.0_f32; frames];
        let inputs = if stereo {
            vec![input.as_slice(), input.as_slice()]
        } else {
            vec![input.as_slice()]
        };
        let mut block_events = EventList::with_capacity(events.len());
        for &(at, midi) in &events {
            if (start..start + frames).contains(&at) {
                let body = match midi {
                    Midi::NoteOn(note, velocity) => EventBody::NoteOn {
                        group: 0,
                        channel: 0,
                        note,
                        velocity,
                    },
                    Midi::NoteOff(note) => EventBody::NoteOff {
                        group: 0,
                        channel: 0,
                        note,
                        velocity: 0,
                    },
                };
                block_events.push(Event::new((at - start) as u32, body));
            }
        }

        let output = runner.run(&params, &inputs, &block_events);
        for frame in 0..frames {
            for channel in &output.audio {
                audio_hash = fnv_update(audio_hash, &channel[frame].to_bits().to_le_bytes());
                output_samples += 1;
            }
        }
        start += frames;
        block_index += 1;
    }

    let frame = params.pitch_snapshot.read_latest().unwrap();
    let mut pitch_hash = fnv_update(
        FNV_OFFSET_BASIS,
        &frame
            .displayed_voice
            .map_or(u64::MAX, |voice| voice as u64)
            .to_le_bytes(),
    );
    for voice_pitches in frame.result_pitches {
        for pitch in voice_pitches {
            pitch_hash = fnv_update(pitch_hash, &pitch.to_bits().to_le_bytes());
        }
    }
    format!(
        "scenario_{case}: frames={total_frames} output_samples={output_samples} audio_fnv64={audio_hash:016x} pitch_fnv64={pitch_hash:016x} displayed_voice={:?}\n",
        frame.displayed_voice
    )
}

fn host_parameter_fingerprint() -> String {
    let params = OrbitFmParams::default();
    let infos = params.param_infos();
    assert_eq!(infos.len(), 205);
    let mut hash = FNV_OFFSET_BASIS;
    for info in &infos {
        let param_id = P::from_u32(info.id).expect("every host parameter ID has a variant");
        assert_eq!(param_id.as_u32(), info.id);
        let record = format!(
            "{}|{}|{:016x}|{:016x}|{:016x}|{:?}\n",
            info.id,
            info.name,
            info.range.min().to_bits(),
            info.range.max().to_bits(),
            info.default_plain.to_bits(),
            info.unit
        );
        hash = fnv_update(hash, record.as_bytes());
    }
    assert_eq!(u32::from(P::MasterVolume), 10_113_430);
    assert_eq!(u32::from(P::Route0To1Tune), 8_947_978);
    assert_eq!(u32::from(P::Env0Op0Carrier), 15_854_093);
    format!(
        "host_params: count={} fingerprint_fnv64={hash:016x}\n",
        infos.len()
    )
}

/// Scenario cases whose renders intentionally change in Increment 13 because
/// they combine `PitchReference::Operator` with pitch modulation on the source.
/// Every other scenario must stay bit-identical to `baseline_c8e1fec.txt`,
/// except for the later X/Y phase-handoff change pinned by Increment 14.
const EXPECTED_INC13_CHANGED_CASES: [usize; 2] = [3, 5];

/// Increment 14 deliberately changes audio only for scenario 3 due to the
/// phase-continuous X/Y spire handoff; pitch hashes stay identical. Keep this
/// change in its own versioned fixture so historical fixtures remain frozen.
const EXPECTED_INC14_CHANGED_CASES: [usize; 1] = [3];

/// Increment 15 changes only the audible blend splice for scenario 3.
const EXPECTED_INC15_CHANGED_CASES: [usize; 1] = [3];

fn c8e1fec_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("baseline_c8e1fec.txt")
}

fn inc13_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("reference_knob_inc13.txt")
}

fn inc14_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("xy_spire_inc14.txt")
}

fn inc15_fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("xy_declick_inc15.txt")
}

fn parse_fixture_lines(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, _) = line.split_once(':').expect("fixture line has key:");
        map.insert(key.to_string(), line.to_string());
    }
    map
}

fn scenario_key(case: usize) -> String {
    format!("scenario_{case}")
}

fn fixture_without_audio_hash(line: &str) -> Vec<&str> {
    line.split_whitespace()
        .filter(|token| !token.starts_with("audio_fnv64="))
        .collect()
}

#[test]
fn sine_renders_match_versioned_baselines() {
    let c8 = parse_fixture_lines(
        &fs::read_to_string(c8e1fec_path()).expect("read c8e1fec baseline fixture"),
    );
    let inc13 = parse_fixture_lines(
        &fs::read_to_string(inc13_fixture_path()).expect("read inc13 versioned fixture"),
    );
    let inc14 = parse_fixture_lines(
        &fs::read_to_string(inc14_fixture_path()).expect("read inc14 versioned fixture"),
    );
    let inc15 = parse_fixture_lines(
        &fs::read_to_string(inc15_fixture_path()).expect("read inc15 versioned fixture"),
    );

    let mut inc13_cases: Vec<usize> = inc13
        .keys()
        .map(|key| {
            assert!(
                key.starts_with("scenario_"),
                "unexpected key in inc13 fixture: {key}"
            );
            key["scenario_".len()..]
                .parse::<usize>()
                .expect("numeric scenario index")
        })
        .collect();
    inc13_cases.sort_unstable();
    assert_eq!(
        inc13_cases, EXPECTED_INC13_CHANGED_CASES,
        "versioned inc13 fixture scope is pinned to the deliberate reference-semantics cases"
    );

    let mut inc14_cases: Vec<usize> = inc14
        .keys()
        .map(|key| {
            assert!(
                key.starts_with("scenario_"),
                "unexpected key in inc14 fixture: {key}"
            );
            key["scenario_".len()..]
                .parse::<usize>()
                .expect("numeric scenario index")
        })
        .collect();
    inc14_cases.sort_unstable();
    assert_eq!(
        inc14_cases, EXPECTED_INC14_CHANGED_CASES,
        "versioned inc14 fixture scope is pinned to the X/Y spire phase-handoff case"
    );

    let mut inc15_cases: Vec<usize> = inc15
        .keys()
        .map(|key| {
            assert!(
                key.starts_with("scenario_"),
                "unexpected key in inc15 fixture: {key}"
            );
            key["scenario_".len()..]
                .parse::<usize>()
                .expect("numeric scenario index")
        })
        .collect();
    inc15_cases.sort_unstable();
    assert_eq!(
        inc15_cases, EXPECTED_INC15_CHANGED_CASES,
        "versioned inc15 fixture scope is pinned to abrupt X/Y blend crossfade audio"
    );

    for case in 0..10_usize {
        let key = scenario_key(case);
        let actual = render_scenario(case);
        let actual_line = actual.trim_end();
        let old_line = c8.get(&key).expect("c8e1fec fixture has scenario");
        if let Some(new_line) = inc15.get(&key) {
            let previous_line = inc14
                .get(&key)
                .or_else(|| inc13.get(&key))
                .unwrap_or(old_line);
            assert_eq!(
                actual_line, new_line,
                "scenario {case} must match its versioned Increment 15 fixture"
            );
            assert_ne!(
                new_line, previous_line,
                "scenario {case} is listed in inc15 fixture but did not change"
            );
            assert_eq!(
                fixture_without_audio_hash(new_line),
                fixture_without_audio_hash(previous_line),
                "scenario {case} Increment 15 may change only audio; frame count, output samples, pitch hash, and displayed voice must match its prior fixture"
            );
        } else if let Some(new_line) = inc14.get(&key) {
            let previous_line = inc13.get(&key).unwrap_or(old_line);
            assert_eq!(
                actual_line, new_line,
                "scenario {case} must match its versioned Increment 14 fixture"
            );
            assert_ne!(
                new_line, previous_line,
                "scenario {case} is listed in inc14 fixture but did not change"
            );
            assert_eq!(
                fixture_without_audio_hash(new_line),
                fixture_without_audio_hash(previous_line),
                "scenario {case} Increment 14 may change only audio; frame count, output samples, pitch hash, and displayed voice must match its prior fixture"
            );
        } else if inc13.contains_key(&key) {
            let new_line = inc13.get(&key).expect("checked inc13 contains key");
            assert_eq!(
                actual_line, new_line,
                "scenario {case} must match its versioned Increment 13 fixture"
            );
            assert_ne!(
                actual_line, old_line,
                "scenario {case} is listed in inc13 fixture but did not change"
            );
        } else {
            assert_eq!(
                actual_line, old_line,
                "scenario {case} has no versioned change and must stay bit-exact with c8e1fec"
            );
        }
    }
}

#[test]
fn host_parameters_match_baseline() {
    let expected = fs::read_to_string(c8e1fec_path()).expect("read baseline fixture");
    let actual = host_parameter_fingerprint();
    let fixture_line = expected
        .lines()
        .find(|line| line.starts_with("host_params:"))
        .expect("fixture contains the host parameter fingerprint");
    assert_eq!(actual.trim_end(), fixture_line);
}

/// Deliberate versioned fixture writer. Writes ONLY the Increment 13 changed
/// scenario lines to `reference_knob_inc13.txt`; never overwrites `baseline_c8e1fec.txt`.
/// Run explicitly only after reviewing which scenarios are intended to change.
#[test]
#[ignore]
fn write_inc13_changed_fixture() {
    let c8 = parse_fixture_lines(
        &fs::read_to_string(c8e1fec_path()).expect("read c8e1fec baseline fixture"),
    );
    let inc13 = parse_fixture_lines(
        &fs::read_to_string(inc13_fixture_path()).expect("read frozen inc13 versioned fixture"),
    );
    for case in EXPECTED_INC14_CHANGED_CASES {
        let key = scenario_key(case);
        assert_eq!(
            render_scenario(case).trim_end(),
            inc13
                .get(&key)
                .expect("frozen inc13 fixture contains guarded case"),
            "Increment 13 fixture is frozen historical scope; later increments must use write_inc14_changed_fixture"
        );
    }

    let mut out = String::from(
        "# OrbitFM Increment 13 versioned fixture: operator pitch reference before assignments.\n\
         # Base reference for unchanged scenarios remains baseline_c8e1fec.txt (from c8e1fec).\n\
         # Lists ONLY scenarios intentionally changed by reading knob-only base_pitch in Operator(source) references.\n\
         # Same FNV-1a 64-bit hash definition as baseline_c8e1fec.txt.\n",
    );
    for case in 0..10_usize {
        let key = scenario_key(case);
        let actual = render_scenario(case);
        if actual.trim_end() != c8[&key] {
            out.write_str(&actual)
                .expect("append changed scenario line");
        }
    }
    fs::write(inc13_fixture_path(), out).expect("write inc13 versioned fixture");
}

/// Deliberate versioned fixture writer. Writes ONLY the Increment 14 X/Y
/// phase-handoff audio changes; never overwrites either historical fixture.
/// Run explicitly only after reviewing which scenarios are intended to change.
#[test]
#[ignore]
fn write_inc14_changed_fixture() {
    let c8 = parse_fixture_lines(
        &fs::read_to_string(c8e1fec_path()).expect("read c8e1fec baseline fixture"),
    );
    let inc13 = parse_fixture_lines(
        &fs::read_to_string(inc13_fixture_path()).expect("read inc13 versioned fixture"),
    );
    let mut out = String::from(
        "# OrbitFM Increment 14 versioned fixture: X/Y spire phase-continuous handoff.\n\
         # Deliberately changed audio hashes only; pitch hashes and other render fields match the prior fixture.\n\
         # Unchanged scenarios use reference_knob_inc13.txt where present, otherwise baseline_c8e1fec.txt.\n\
         # Same FNV-1a 64-bit hash definition as baseline_c8e1fec.txt.\n",
    );
    let mut changed_cases = Vec::new();
    let mut changed_lines = Vec::new();
    for case in 0..10_usize {
        let key = scenario_key(case);
        let previous_line = inc13.get(&key).unwrap_or(&c8[&key]);
        let actual = render_scenario(case);
        if actual.trim_end() != previous_line {
            changed_cases.push(case);
            changed_lines.push(actual);
        }
    }
    assert_eq!(
        changed_cases, EXPECTED_INC14_CHANGED_CASES,
        "refusing to write inc14 fixture: changed scenario scope differs from the reviewed X/Y spire handoff"
    );
    for line in changed_lines {
        out.write_str(&line).expect("append changed scenario line");
    }
    fs::write(inc14_fixture_path(), out).expect("write inc14 versioned fixture");
}
