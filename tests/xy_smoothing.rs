use orbit_fm::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams,
    spiral::{SpiralPoint, point_to_pitch},
};
use truce::params::FloatParamReadF32;
use truce::prelude::{Event, EventBody, EventList};
use truce_test::BlockRunner;

const SAMPLE_RATE: usize = 44_100;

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

fn render_block(
    runner: &mut BlockRunner<OrbitFm>,
    params: &OrbitFmParams,
    frames: usize,
    events: &EventList,
) -> Vec<f32> {
    let input = vec![0.0; frames];
    runner.run(params, &[&input], events).audio[0].clone()
}

fn point_pitch(x: f32, y: f32) -> (f32, f32) {
    point_to_pitch(SpiralPoint { x, y }).unwrap()
}

#[test]
fn initial_xy_values_apply_immediately_without_startup_glide() {
    let params = xy_params(-144.0, 0.0);
    let target = point_pitch(-144.0, 0.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE as f64);
    let _ = render_block(&mut runner, &params, 64, &note_on());
    let frame = params.pitch_snapshot.read_latest().unwrap();

    assert!(
        (frame.result_pitches[0][0] - target.0).abs() < 1e-2,
        "{frame:?}"
    );
    assert!((frame.octave_ups[0] - target.1).abs() < 1e-2, "{frame:?}");
    assert!((frame.base_pitches[0] - target.0).abs() < 1e-2, "{frame:?}");
}

#[test]
fn xy_knob_change_glides_and_converges_to_exact_target() {
    let params = xy_params(-144.0, 0.0);
    let start = point_pitch(-144.0, 0.0);
    let target = point_pitch(-140.0, 8.0);
    assert!(
        (target.0 - 69.0).abs() < 6.0,
        "test target crosses a seam: {target:?}"
    );
    assert!(
        (target.1 - start.1).abs() > 0.05,
        "blend target is too close: {start:?} {target:?}"
    );
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE as f64);
    let _ = render_block(&mut runner, &params, 640, &note_on());
    let start_frame = params.pitch_snapshot.read_latest().unwrap();
    params.xy_x_0.set_value(-140.0);
    params.xy_y_0.set_value(8.0);
    let _ = render_block(&mut runner, &params, 48, &EventList::with_capacity(0));
    let glide = params.pitch_snapshot.read_latest().unwrap();

    assert_ne!(
        glide.octave_ups[0].to_bits(),
        start_frame.octave_ups[0].to_bits()
    );
    assert_ne!(glide.octave_ups[0].to_bits(), target.1.to_bits());
    assert!(
        (glide.octave_ups[0] - start_frame.octave_ups[0]) * (glide.octave_ups[0] - target.1) < 0.0
    );
    assert!((glide.base_pitches[0] - target.0).abs() < 1e-3);

    let _ = render_block(&mut runner, &params, 600, &EventList::with_capacity(0));
    let settled = params.pitch_snapshot.read_latest().unwrap();
    assert!(
        (settled.result_pitches[0][0] - target.0).abs() < 1e-3,
        "{settled:?}"
    );
    assert!(
        (settled.octave_ups[0] - target.1).abs() < 1e-3,
        "{settled:?}"
    );
    assert_eq!(params.xy_x_0.value(), -140.0);
    assert_eq!(params.xy_y_0.value(), 8.0);
    assert!((settled.base_pitches[0] - target.0).abs() < 1e-3);
}

fn render_automation(block_sizes: &[usize]) -> Vec<f32> {
    let params = xy_params(-144.0, 0.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE as f64);
    let mut output = Vec::with_capacity(6_000);
    let mut start = 0;
    let mut block_index = 0;
    let changes = [
        (1_200, -140.0, 8.0),
        (2_600, -137.0, -6.0),
        (4_100, -143.0, 3.0),
    ];
    let mut next_change = 0;

    while start < 6_000 {
        if next_change < changes.len() && start == changes[next_change].0 {
            params.xy_x_0.set_value(changes[next_change].1);
            params.xy_y_0.set_value(changes[next_change].2);
            next_change += 1;
        }
        let mut frames = block_sizes[block_index % block_sizes.len()].min(6_000 - start);
        if next_change < changes.len() {
            frames = frames.min(changes[next_change].0 - start);
        }
        let events = if start == 0 {
            note_on()
        } else {
            EventList::with_capacity(0)
        };
        output.extend(render_block(&mut runner, &params, frames, &events));
        start += frames;
        block_index += 1;
    }
    output
}

#[test]
fn xy_smoothing_is_block_size_independent() {
    let fixed = render_automation(&[64]);
    let variable = render_automation(&[19, 73, 257, 11, 128]);
    assert_eq!(fixed.len(), 6_000);
    assert_eq!(fixed.len(), variable.len());
    assert!(fixed.iter().all(|sample| sample.is_finite()));
    assert!(variable.iter().all(|sample| sample.is_finite()));
    assert!(
        fixed
            .iter()
            .zip(variable.iter())
            .all(|(left, right)| left.to_bits() == right.to_bits())
    );
}

fn max_second_difference(samples: &[f32]) -> f32 {
    samples
        .windows(3)
        .map(|window| (window[2] - 2.0 * window[1] + window[0]).abs())
        .fold(0.0, f32::max)
}

fn stepped_path(start_x: f64, end_x: f64, block_size: usize, blocks: usize) -> Vec<f32> {
    let params = xy_params(start_x, 0.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE as f64);
    let mut output = Vec::with_capacity(block_size * blocks);
    for block in 0..blocks {
        let t = (block + 1) as f64 / blocks as f64;
        params.xy_x_0.set_value(start_x + (end_x - start_x) * t);
        let events = if block == 0 {
            note_on()
        } else {
            EventList::with_capacity(0)
        };
        output.extend(render_block(&mut runner, &params, block_size, &events));
    }
    output
}

#[test]
fn xy_knob_movement_is_click_free_inside_turn_and_across_spire() {
    let seam_samples = stepped_path(-144.0, -146.0, 256, 52);
    let seam_peak = max_second_difference(&seam_samples[1_000..]);
    assert!(seam_peak < 0.12, "spire max second difference: {seam_peak}");

    let inside_samples = stepped_path(-138.0, -142.0, 512, 26);
    let inside_peak = max_second_difference(&inside_samples[1_000..]);
    assert!(
        inside_peak < 0.08,
        "inside-turn max second difference: {inside_peak}"
    );
    let mut previous_pitch = point_pitch(-138.0, 0.0).0;
    for step in 0..=100 {
        let x = -138.0 - 4.0 * step as f32 / 100.0;
        let pitch = point_pitch(x, 0.0).0;
        assert!((pitch - 69.0).abs() < 6.0);
        assert!((pitch - previous_pitch).abs() < 6.0);
        previous_pitch = pitch;
    }
}

#[test]
fn xy_smoothing_automation_is_realtime_clean() {
    let (all_finite, audible) = truce_test::assert_realtime_clean(|| {
        let params = xy_params(-144.0, 0.0);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(SAMPLE_RATE as f64);
        let mut all_finite = true;
        let mut peak = 0.0_f32;
        for block in 0..100 {
            let x = -146.0 + (block % 32) as f64 * (6.0 / 31.0);
            params.xy_x_0.set_value(x);
            params
                .xy_y_0
                .set_value(if block % 2 == 0 { -2.0 } else { 2.0 });
            let mut events = EventList::with_capacity(16);
            if block == 0 {
                for note in 48..64 {
                    events.push(Event::new(
                        0,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note,
                            velocity: 127,
                        },
                    ));
                }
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
