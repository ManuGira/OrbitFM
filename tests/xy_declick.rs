use std::{f32::consts::TAU, sync::OnceLock};

use orbit_fm::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams,
    operator_coordinates::CoordinateMode, spiral::SPIRAL_MAX_RADIUS,
};
use truce::prelude::{Event, EventBody, EventList};
use truce_test::BlockRunner;

const SETTLE_SECONDS: f32 = 0.1;
const CLICK_HZ: f32 = 7_000.0;

fn xy_params(reference: OperatorPitchReference) -> OrbitFmParams {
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
    params.pitch_reference_0.set_value(reference);
    params
}

fn note_on(note: u8) -> EventList {
    let mut events = EventList::with_capacity(1);
    events.push(Event::new(
        0,
        EventBody::NoteOn {
            group: 0,
            channel: 0,
            note,
            velocity: 127,
        },
    ));
    events
}

fn empty_events() -> EventList {
    EventList::with_capacity(0)
}

fn slot(value: f32) -> f32 {
    (value + SPIRAL_MAX_RADIUS) / (2.0 * SPIRAL_MAX_RADIUS)
}

fn resolve_xy(x: f32, y: f32, reference_pitch: f32) -> (f32, f32) {
    let resolved = CoordinateMode::Xy
        .resolve([slot(x), slot(y)], [0.0; 2], reference_pitch)
        .expect("finite X/Y coordinate");
    (resolved.pitch, resolved.octave_up)
}

fn test_pitch_to_frequency(pitch: f32) -> f32 {
    let frequency_pitch = pitch.min(123.0);
    let offset = frequency_pitch - 69.0;
    if (-64.0..=64.0).contains(&offset) {
        static LUT: OnceLock<[f32; 129]> = OnceLock::new();
        static FRACTIONAL_SEMITONE_C: f32 = 0.059_454_83;
        let lut = LUT.get_or_init(|| {
            std::array::from_fn(|index| 440.0 * 2.0_f32.powf((index as f32 - 64.0) / 12.0))
        });
        let integer_offset = offset.floor();
        let fractional_semitone = offset - integer_offset;
        let index = (integer_offset + 64.0) as usize;
        lut[index] * (1.0 + fractional_semitone * FRACTIONAL_SEMITONE_C)
    } else {
        440.0 * 2.0_f32.powf(offset / 12.0)
    }
}

#[derive(Clone, Copy)]
struct TestSineOscillator {
    phase: f32,
    frequency_hz: f32,
    sample_rate_hz: f32,
}

impl TestSineOscillator {
    const LUT_SIZE: usize = 2048;

    fn lut() -> &'static [(f32, f32); Self::LUT_SIZE] {
        static LUT: OnceLock<[(f32, f32); TestSineOscillator::LUT_SIZE]> = OnceLock::new();
        LUT.get_or_init(|| {
            std::array::from_fn(|index| {
                let phase = index as f32 / TestSineOscillator::LUT_SIZE as f32;
                let (lower, cosine) = (TAU * phase).sin_cos();
                (lower, 2.0 * cosine * lower)
            })
        })
    }

    fn new(sample_rate_hz: f32) -> Self {
        Self {
            phase: 0.0,
            frequency_hz: 0.0,
            sample_rate_hz: sample_rate_hz.max(1.0),
        }
    }

    fn set_pitch(&mut self, pitch: f32) {
        self.frequency_hz = test_pitch_to_frequency(pitch).clamp(0.0, self.sample_rate_hz * 0.245);
    }

    fn remap_phase_for_turns(&mut self, turns: i32) {
        if turns != 0 {
            self.phase = (f64::from(self.phase) * 2.0_f64.powi(turns)).fract() as f32;
        }
    }

    fn next_sample(&mut self, octave_up: f32) -> f32 {
        let table = Self::lut();
        let position = self.phase * Self::LUT_SIZE as f32;
        let index = position as usize;
        let fraction = position - index as f32;
        let (lower0, upper0) = table[index];
        let (lower1, upper1) = table[(index + 1) % Self::LUT_SIZE];
        self.phase = (self.phase + self.frequency_hz / self.sample_rate_hz).fract();
        let lower = lower0 + fraction * (lower1 - lower0);
        let upper = upper0 + fraction * (upper1 - upper0);
        lower + octave_up * (upper - lower)
    }
}

#[test]
fn one_sample_xy_block_jump_publishes_exact_target_pitch_blend_and_base() {
    let params = xy_params(OperatorPitchReference::Center);
    params.xy_x_0.set_value(-144.0);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(44_100.0);
    let input = [0.0_f32; 1];
    runner.run(&params, &[&input], &note_on(69));

    for (x, y) in [(-146.1_f64, 0.0_f64), (-120.0, 42.0)] {
        params.xy_x_0.set_value(x);
        params.xy_y_0.set_value(y);
        runner.run(&params, &[&input], &empty_events());
        let frame = params.pitch_snapshot.read_latest().unwrap();
        let voice = frame.displayed_voice.expect("held note is displayed");
        let (pitch, blend) = resolve_xy(x as f32, y as f32, -64.0);
        assert_eq!(frame.result_pitches[voice][0], pitch);
        assert!((frame.octave_ups[0] - blend).abs() < 1e-6);
        assert_eq!(frame.base_pitches[0], pitch);
    }
}

#[derive(Clone, Copy)]
struct ClickMetrics {
    dbfs: f32,
    second_difference_peak: f32,
}

fn click_metrics(samples: &[f32], sample_rate: f32) -> ClickMetrics {
    let alpha = (-TAU * CLICK_HZ / sample_rate).exp();
    let settle_samples = (SETTLE_SECONDS * sample_rate) as usize;
    let mut previous_input = [0.0_f32; 6];
    let mut previous_output = [0.0_f32; 6];
    let mut sum_squares = 0.0_f64;
    let mut count = 0usize;
    let mut max_second_difference = 0.0_f32;

    for (index, sample) in samples.iter().copied().enumerate() {
        let mut stage_input = sample;
        for stage in 0..6 {
            // Six cascaded one-pole high-pass sections:
            // y[n] = alpha * (y[n-1] + x[n] - x[n-1]).
            let output = alpha * (previous_output[stage] + stage_input - previous_input[stage]);
            previous_input[stage] = stage_input;
            previous_output[stage] = output;
            stage_input = output;
        }
        if index >= settle_samples {
            sum_squares += f64::from(stage_input) * f64::from(stage_input);
            count += 1;
        }
        if index >= 2 {
            max_second_difference = max_second_difference
                .max((samples[index] - 2.0 * samples[index - 1] + samples[index - 2]).abs());
        }
    }
    let rms = (sum_squares / count as f64).sqrt() as f32;
    ClickMetrics {
        dbfs: 20.0 * rms.max(f32::MIN_POSITIVE).log10(),
        second_difference_peak: max_second_difference,
    }
}

fn render_trajectory(
    sample_rate: f64,
    note: u8,
    block_size: usize,
    trajectory: &[(f32, f32)],
) -> (Vec<f32>, Vec<f32>) {
    let params = xy_params(OperatorPitchReference::MidiNote);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(sample_rate);
    let mut candidate = Vec::new();
    let mut reference = Vec::new();
    let mut oscillator = TestSineOscillator::new(sample_rate as f32);
    let mut previous_pitch = f32::from(note);
    let mut previous_blend = 0.0;
    let mut was_xy = false;
    let input = vec![0.0_f32; block_size];

    for (block, &(x, y)) in trajectory.iter().enumerate() {
        params.xy_x_0.set_value(f64::from(x));
        params.xy_y_0.set_value(f64::from(y));
        let events = if block == 0 {
            note_on(note)
        } else {
            empty_events()
        };
        let output = runner.run(&params, &[&input], &events);
        candidate.extend_from_slice(&output.audio[0]);

        let frame = params.pitch_snapshot.read_latest().unwrap();
        let voice = frame.displayed_voice.expect("held MIDI note is displayed");
        let pitch = frame.result_pitches[voice][0];
        let blend = frame.octave_ups[0];
        for _ in 0..block_size {
            let delta_pitch = pitch - previous_pitch;
            let delta_blend = blend - previous_blend;
            oscillator.set_pitch(pitch);
            if was_xy && delta_pitch.abs() > 6.0 && delta_pitch * delta_blend < 0.0 {
                let turns = (delta_pitch / 12.0).round() as i32;
                if turns != 0 {
                    oscillator.remap_phase_for_turns(turns);
                }
            }
            let phase_only_sample = oscillator.next_sample(blend);
            reference.push(phase_only_sample);
            previous_pitch = pitch;
            previous_blend = blend;
            was_xy = true;
        }
    }
    (candidate, reference)
}

fn circle_trajectory(sample_rate: f32, block_size: usize) -> Vec<(f32, f32)> {
    let frames = (sample_rate * 0.3) as usize;
    let blocks = frames.div_ceil(block_size);
    (0..blocks)
        .map(|block| {
            let time = block as f32 * block_size as f32 / sample_rate;
            let angle = TAU * time / 0.3;
            (30.0 * angle.cos(), 20.0 * angle.sin())
        })
        .collect()
}

fn saw_trajectory(sample_rate: f32, block_size: usize) -> Vec<(f32, f32)> {
    let frames = sample_rate as usize;
    let blocks = frames.div_ceil(block_size);
    (0..blocks)
        .map(|block| {
            let time = block as f32 * block_size as f32 / sample_rate;
            let phase = (time * 4.0).fract();
            (-20.0 + 40.0 * phase, 0.0)
        })
        .collect()
}

fn assert_click_reduction(
    name: &str,
    sample_rate: f32,
    trajectory: &[(f32, f32)],
    block: usize,
    note: u8,
) {
    let (candidate, phase_only) =
        render_trajectory(f64::from(sample_rate), note, block, trajectory);
    let actual = click_metrics(&candidate, sample_rate);
    let baseline = click_metrics(&phase_only, sample_rate);
    assert!(
        actual.dbfs <= -122.0,
        "{name} crossfade click-band RMS {:.2} dBFS exceeds -122 dBFS",
        actual.dbfs
    );
    assert!(
        actual.dbfs <= baseline.dbfs - 40.0,
        "{name} improvement is only {:.2} dB",
        baseline.dbfs - actual.dbfs
    );
    assert!(
        actual.second_difference_peak < baseline.second_difference_peak * 0.5,
        "{name} second-difference peak was not substantially reduced"
    );
}

#[test]
fn circle_and_saw_automation_suppress_click_band_energy() {
    assert_click_reduction(
        "circle-44k1",
        44_100.0,
        &circle_trajectory(44_100.0, 128),
        128,
        60,
    );
    assert_click_reduction(
        "circle-48k",
        48_000.0,
        &circle_trajectory(48_000.0, 128),
        128,
        60,
    );
    assert_click_reduction("saw-44k1", 44_100.0, &saw_trajectory(44_100.0, 64), 64, 64);
}

#[test]
fn rapid_polyphonic_xy_automation_is_realtime_clean_and_finite() {
    let (all_finite, audible) = truce_test::assert_realtime_clean(|| {
        let params = xy_params(OperatorPitchReference::MidiNote);
        for (mode, x, y) in [
            (&params.coordinate_mode_1, &params.xy_x_1, &params.xy_y_1),
            (&params.coordinate_mode_2, &params.xy_x_2, &params.xy_y_2),
            (&params.coordinate_mode_3, &params.xy_x_3, &params.xy_y_3),
        ] {
            mode.set_value(OperatorCoordinateMode::Xy);
            x.set_value(0.0);
            y.set_value(0.0);
        }
        params.env0_op1_carrier.set_value(0.25);
        params.env0_op2_carrier.set_value(0.25);
        params.env0_op3_carrier.set_value(0.25);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(44_100.0);
        let mut finite = true;
        let mut peak = 0.0_f32;
        for block in 0..64 {
            let jump = if block % 2 == 0 { 180.0 } else { -180.0 };
            params.xy_x_0.set_value(jump);
            params
                .xy_y_0
                .set_value(if block % 2 == 0 { -90.0 } else { 90.0 });
            params.xy_x_1.set_value(-jump);
            params.xy_y_1.set_value(45.0);
            let block_size = [16, 32, 64][block % 3];
            let input = vec![0.0_f32; block_size];
            let mut events = EventList::with_capacity(4);
            if block % 4 == 0 {
                events.push(Event::new(
                    0,
                    EventBody::NoteOn {
                        group: 0,
                        channel: 0,
                        note: 48 + (block % 36) as u8,
                        velocity: 127,
                    },
                ));
            }
            let output = runner.run(&params, &[&input], &events);
            for sample in &output.audio[0] {
                finite &= sample.is_finite();
                peak = peak.max(sample.abs());
            }
        }
        (finite, peak > 0.01)
    });
    assert!(all_finite);
    assert!(audible);
}

#[test]
fn fixed_xy_and_tune_octave_output_remain_finite() {
    let stationary = vec![(0.0, 0.0); 80];
    render_trajectory(44_100.0, 60, 128, &stationary);

    let params = xy_params(OperatorPitchReference::MidiNote);
    let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(44_100.0);
    let input = [0.0_f32; 64];
    let output = runner.run(&params, &[&input], &note_on(69));
    assert!(output.audio[0].iter().all(|sample| sample.is_finite()));

    params
        .coordinate_mode_0
        .set_value(OperatorCoordinateMode::TuneOctave);
    params.tune_pitch_0.set_value(12.0);
    params.octave_up_0.set_value(0.75);
    let output = runner.run(&params, &[&input], &empty_events());
    assert!(output.audio[0].iter().all(|sample| sample.is_finite()));
}
