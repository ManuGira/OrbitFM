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

fn baseline_fixture() -> String {
    let mut fixture = String::from(
        "# OrbitFM baseline c8e1fec; FNV-1a 64-bit, offset=cbf29ce484222325, prime=00000100000001b3\n\
         # Audio is hashed in frame order, channel order (L then R), over f32 bits in little-endian bytes.\n\
         # Pitch digest hashes displayed_voice (u64::MAX for None), then all result_pitches in voice/operator order.\n",
    );
    for case in 0..10 {
        fixture.push_str(&render_scenario(case));
    }
    fixture.push_str(&host_parameter_fingerprint());
    fixture
}

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("baseline_c8e1fec.txt")
}

#[test]
fn sine_renders_match_baseline() {
    let expected = fs::read_to_string(fixture_path()).expect("read baseline fixture");
    assert_eq!(baseline_fixture(), expected);
}

#[test]
fn host_parameters_match_baseline() {
    let expected = fs::read_to_string(fixture_path()).expect("read baseline fixture");
    let actual = host_parameter_fingerprint();
    let fixture_line = expected
        .lines()
        .find(|line| line.starts_with("host_params:"))
        .expect("fixture contains the host parameter fingerprint");
    assert_eq!(actual.trim_end(), fixture_line);
}

#[test]
#[ignore]
fn write_baseline_fixture() {
    let path = fixture_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut fixture = String::new();
    fixture
        .write_str(&baseline_fixture())
        .expect("write fixture contents");
    fs::write(path, fixture).expect("write baseline fixture");
}
