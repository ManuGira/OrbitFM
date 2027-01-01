use orbit_fm::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams,
    operator_coordinates::CoordinateMode,
    spiral::{SPIRAL_MAX_RADIUS, SpiralPoint, point_to_pitch},
};
use truce::params::{FloatParamReadF32, Params};
use truce::prelude::{Event, EventBody, EventList};
use truce_test::BlockRunner;

const SAMPLE_RATE: f64 = 44_100.0;

fn xy_params(x: f64, y: f64) -> OrbitFmParams {
    let params = OrbitFmParams::default();
    params.master_volume.set_value(1.0);
    params.env0_attack.set_value(0.001);
    params.env0_decay.set_value(0.0);
    params.env0_sustain.set_value(1.0);
    params.env0_op0_carrier.set_value(1.0);
    for amplitude in [
        &params.modulator_amplitude_0,
        &params.modulator_amplitude_1,
        &params.modulator_amplitude_2,
        &params.modulator_amplitude_3,
    ] {
        amplitude.set_value(0.0);
    }
    params
        .coordinate_mode_0
        .set_value(OperatorCoordinateMode::Xy);
    params
        .pitch_reference_0
        .set_value(OperatorPitchReference::Center);
    params.xy_x_0.set_value(x);
    params.xy_y_0.set_value(y);
    params
}

fn note_on() -> EventList {
    let mut events = EventList::with_capacity(1);
    events.push(Event::new(
        0,
        EventBody::NoteOn {
            group: 0,
            channel: 0,
            note: 69,
            velocity: 127,
        },
    ));
    events
}

fn render(
    runner: &mut BlockRunner<OrbitFm>,
    params: &OrbitFmParams,
    frames: usize,
    events: &EventList,
) {
    let input = [0.0_f32; 8];
    runner.run(params, &[&input[..frames]], events);
}

fn resolved_xy(x: f32, y: f32, reference_pitch: f32) -> (f32, f32) {
    let normalized = [
        (x + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
        (y + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS),
    ];
    let resolved = CoordinateMode::Xy
        .resolve(normalized, [0.0, 0.0], reference_pitch)
        .unwrap();
    (resolved.pitch, resolved.octave_up)
}

fn assert_frame_matches(params: &OrbitFmParams, x: f32, y: f32) {
    let (expected_pitch, expected_blend) = resolved_xy(x, y, -64.0);
    let frame = params.pitch_snapshot.read_latest().unwrap();
    let voice = frame.displayed_voice.expect("held MIDI note is displayed");
    assert!(frame.active_voices[voice]);
    assert!(
        (frame.result_pitches[voice][0] - expected_pitch).abs() < 1e-4,
        "target ({x}, {y}), frame {frame:?}"
    );
    assert!(
        (frame.octave_ups[0] - expected_blend).abs() < 1e-4,
        "{frame:?}"
    );
    assert!(
        (frame.base_pitches[0] - expected_pitch).abs() < 1e-4,
        "{frame:?}"
    );

    let point = SpiralPoint { x, y };
    let (geometry_pitch, geometry_blend) = point_to_pitch(point).unwrap();
    assert!((expected_pitch - geometry_pitch).abs() < 1e-4);
    assert!((expected_blend - geometry_blend).abs() < 1e-4);
}

#[test]
fn all_xy_host_parameters_are_unsmoothed_and_keep_the_205_parameter_shape() {
    let params = OrbitFmParams::default();
    assert_eq!(params.param_infos().len(), 205);

    let xy_params = [
        &params.xy_x_0,
        &params.xy_x_1,
        &params.xy_x_2,
        &params.xy_x_3,
        &params.xy_y_0,
        &params.xy_y_1,
        &params.xy_y_2,
        &params.xy_y_3,
    ];
    for (index, param) in xy_params.into_iter().enumerate() {
        let first = 11.25 + index as f64;
        let next = -73.5 - index as f64;
        param.set_value(first);
        assert_eq!(param.read(), first as f32);
        param.set_value(next);
        assert_eq!(
            param.read(),
            next as f32,
            "X/Y parameter {index} must expose its newest target immediately"
        );
    }
}

#[test]
fn xy_target_updates_are_exact_on_the_next_rendered_block() {
    let params = xy_params(-144.0, 0.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE);
    render(&mut runner, &params, 8, &note_on());
    assert_frame_matches(&params, -144.0, 0.0);

    params.xy_x_0.set_value(-140.0);
    params.xy_y_0.set_value(8.0);
    render(&mut runner, &params, 4, &EventList::with_capacity(0));
    assert_frame_matches(&params, -140.0, 8.0);

    params.xy_x_0.set_value(31.0);
    params.xy_y_0.set_value(-27.0);
    render(&mut runner, &params, 4, &EventList::with_capacity(0));
    assert_frame_matches(&params, 31.0, -27.0);
}

#[test]
fn consecutive_sawtooth_xy_jumps_have_no_previous_block_pitch_lag() {
    let params = xy_params(-40.0, 0.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE);
    render(&mut runner, &params, 8, &note_on());
    assert_frame_matches(&params, -40.0, 0.0);

    for target_x in [40.0_f32, -40.0, 40.0, -40.0] {
        params.xy_x_0.set_value(f64::from(target_x));
        render(&mut runner, &params, 4, &EventList::with_capacity(0));
        assert_frame_matches(&params, target_x, 0.0);
    }
}

#[test]
fn xy_automation_is_realtime_clean() {
    let (all_finite, audible) = truce_test::assert_realtime_clean(|| {
        let params = xy_params(-144.0, 0.0);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE);
        let mut all_finite = true;
        let mut peak = 0.0_f32;
        for block in 0..100 {
            let x = -146.0 + (block % 32) as f64 * (6.0 / 31.0);
            params.xy_x_0.set_value(x);
            params
                .xy_y_0
                .set_value(if block % 2 == 0 { -2.0 } else { 2.0 });
            let mut events = EventList::with_capacity(1);
            if block == 0 {
                events.push(Event::new(
                    0,
                    EventBody::NoteOn {
                        group: 0,
                        channel: 0,
                        note: 60,
                        velocity: 127,
                    },
                ));
            }
            let input = [0.0_f32; 64];
            let output = runner.run(&params, &[&input], &events);
            for sample in &output.audio[0] {
                all_finite &= sample.is_finite();
                peak = peak.max(sample.abs());
            }
        }
        (all_finite, peak > 0.01)
    });
    assert!(all_finite);
    assert!(audible);
}
