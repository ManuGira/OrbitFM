#![allow(dead_code)]

// Cargo enables cfg(test) for benches, but this executable has no test harness.
#[allow(unused_imports)]
#[path = "../src/dsp/mod.rs"]
mod dsp;
#[allow(unused_imports)]
#[path = "../src/engine/mod.rs"]
mod engine;
#[allow(unused_imports)]
#[path = "../src/visualization.rs"]
mod visualization;

use std::hint::black_box;
use std::time::Instant;

use dsp::envelope::EnvParam;
use dsp::envelope_config::{ENVELOPE_COUNT, EnvelopeConfig};
use dsp::operator_routing::OperatorRoutingMatrix;
use dsp::oscillator::SineOscillator;
use dsp::pitch::pitch_to_frequency;
use engine::SynthEngine;
use orbit_fm::{operator_coordinates, spiral};
use truce::prelude::{AudioConfig, EventBody};

const SAMPLE_RATE: usize = 48_000;
const SAMPLES: usize = 480_000;
const REPEATS: usize = 5;

fn engine(voices: u8, routed: bool) -> SynthEngine {
    let mut engine = SynthEngine::default();
    engine.reset(&AudioConfig::new(SAMPLE_RATE as f64, 256));
    let envelope = EnvParam {
        attack_s: 0.005,
        decay_s: 0.1,
        sustain: 0.7,
        release_s: 0.1,
    };
    let mut envelope_config = EnvelopeConfig::default();
    envelope_config.params = [envelope; ENVELOPE_COUNT];
    for operator in 0..3 {
        envelope_config.set_amount(0, operator, dsp::destination::DestinationId::Carrier, 0.3);
        envelope_config.set_amount(0, operator, dsp::destination::DestinationId::Modulator, 0.5);
        envelope_config.set_amount(1, operator, dsp::destination::DestinationId::Modulator, 0.5);
    }
    envelope_config.set_amount(0, 3, dsp::destination::DestinationId::Carrier, 0.0);
    engine.set_envelope_config(envelope_config).unwrap();
    let mut routing = OperatorRoutingMatrix::default();
    if routed {
        routing.set_amount(0, 1, dsp::destination::DestinationId::Tune, 0.5);
        routing.set_amount(1, 2, dsp::destination::DestinationId::Tune, 0.5);
        routing.set_amount(2, 0, dsp::destination::DestinationId::Tune, 0.2);
    }
    engine.set_routing_matrix(routing).unwrap();
    for note in 0..voices {
        engine.handle_event(&EventBody::NoteOn {
            group: 0,
            channel: 0,
            note: 48 + note,
            velocity: 100,
        });
    }
    engine
}

fn measure_engine(voices: u8, routed: bool) {
    let mut timings = Vec::new();
    for _ in 0..REPEATS {
        let mut engine = engine(voices, routed);
        for _ in 0..SAMPLE_RATE {
            black_box(engine.next_sample());
        }
        let now = Instant::now();
        let mut sum = 0.0_f32;
        for _ in 0..SAMPLES {
            sum += engine.next_sample();
        }
        black_box(sum);
        timings.push(now.elapsed().as_secs_f64() * 1e9 / SAMPLES as f64);
    }
    timings.sort_by(f64::total_cmp);
    let median = timings[REPEATS / 2];
    println!(
        "engine voices={voices} routed={routed}: median={median:.2} ns/sample range={:.2}-{:.2} ns/sample; {:.2}% of one core at 48kHz",
        timings[0],
        timings[REPEATS - 1],
        median * SAMPLE_RATE as f64 / 1e7
    );
}

fn measure_component(name: &str, mut work: impl FnMut(usize) -> f32) {
    let mut timings = Vec::new();
    for _ in 0..REPEATS {
        let now = Instant::now();
        let mut sum = 0.0_f32;
        for i in 0..SAMPLES {
            sum += work(black_box(i));
        }
        black_box(sum);
        timings.push(now.elapsed().as_secs_f64() * 1e9 / SAMPLES as f64);
    }
    timings.sort_by(f64::total_cmp);
    println!(
        "{name}: median={:.2} ns/call range={:.2}-{:.2}",
        timings[REPEATS / 2],
        timings[0],
        timings[REPEATS - 1]
    );
}

fn main() {
    // Warm up pitch_to_frequency function to avoid cold start effects (LUT initialization)
    black_box(pitch_to_frequency(69.0));

    println!("Synthetic release benchmark: 48kHz, 3 carrier operators, held voices.");
    for voices in [0, 1, 4, 8, 16] {
        measure_engine(voices, false);
        if voices > 0 {
            measure_engine(voices, true);
        }
    }
    measure_component("pitch_to_frequency", |i| {
        pitch_to_frequency(60.0 + (i % 120) as f32 * 0.01)
    });

    let mut oscillator = SineOscillator::default();
    black_box(oscillator.next_sample(0.0));
    oscillator.set_frequency(440.0);
    measure_component("oscillator_next_sample", |_| {
        oscillator.next_sample(black_box(0.5))
    });
}
