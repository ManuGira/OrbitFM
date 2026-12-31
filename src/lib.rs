use std::sync::Arc;

use truce::prelude::Sample;

mod dsp;
mod engine;
mod gui;
#[cfg(feature = "standalone")]
mod knob_playground;
pub mod operator_coordinates;
mod plugin;
pub mod spiral;
mod visualization;

#[cfg(feature = "standalone")]
pub use knob_playground::PlaygroundPlugin;
#[cfg(all(debug_assertions, feature = "standalone", feature = "debug-sequencer"))]
pub use plugin::enable_standalone_debug_sequencer;
pub use plugin::{
    OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams, OrbitFmParamsParamId,
};

truce::plugin! {
    logic: OrbitFm,
    params: OrbitFmParams,
}

truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Plugin;
    use super::plugin::{
        OperatorCoordinateMode, OperatorPitchReference, OrbitFm, OrbitFmParams,
        OrbitFmParamsParamId as P,
    };
    use crate::dsp::destination::{DestinationId, ModulationSource};
    use truce::params::FloatParamReadF32;
    use truce::prelude::PluginExport;
    use truce::prelude::{Event, EventBody, EventList};
    use truce_test::BlockRunner;
    use truce_test::{InputSource, assertions, driver};

    fn routed_params() -> OrbitFmParams {
        let params = OrbitFmParams::default();
        params.master_volume.set_value(1.0);
        params.env0_attack.set_value(0.0);
        params.env0_decay.set_value(0.0);
        params.env0_sustain.set_value(1.0);
        params.env0_op0_carrier.set_value(1.0);
        params.env0_op1_carrier.set_value(1.0);
        params.modulator_amplitude_0.set_value(0.5);
        params.modulator_amplitude_1.set_value(0.5);
        params
    }

    fn normalize(value: f64, min: f64, max: f64) -> f64 {
        (value - min) / (max - min)
    }

    fn render_routes(route_0_to_0: f64, route_1_to_0: f64) -> Vec<f32> {
        let params = routed_params();
        params.route_0_to_0_tune.set_value(route_0_to_0);
        params.route_1_to_0_tune.set_value(route_1_to_0);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
        let mut events = EventList::with_capacity(1);
        events.push(Event::new(
            7,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 69,
                velocity: 127,
            },
        ));
        let input = vec![0.0; 1_024];
        runner.run(&params, &[&input], &events).audio[0].clone()
    }

    #[test]
    fn plugin_metadata_is_valid() {
        truce_test::assert_valid_info::<Plugin>();
    }

    #[test]
    fn plugin_has_editor() {
        truce_test::assert_has_editor::<Plugin>();
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_sequencer_drives_audio_and_releases_when_disabled() {
        use std::sync::atomic::Ordering;

        let params = OrbitFmParams::default();
        params.env0_release.set_value(0.001);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
        let input = [0.0; 128];
        let events = EventList::with_capacity(0);
        let silent = runner.run(&params, &[&input], &events);
        assert!(silent.audio[0].iter().all(|sample| *sample == 0.0));

        params
            .debug_sequencer_enabled
            .store(true, Ordering::Relaxed);
        let playing = runner.run(&params, &[&input], &events);
        assert!(playing.audio[0].iter().any(|sample| *sample != 0.0));
        assert_eq!(
            params.pitch_snapshot.read_latest().unwrap().result_pitches[0][0],
            60.0
        );

        params
            .debug_sequencer_enabled
            .store(false, Ordering::Relaxed);
        let released = runner.run(&params, &[&input], &events);
        assert!(released.audio[0][100..].iter().all(|sample| *sample == 0.0));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn debug_sequencer_matches_host_midi_across_block_boundaries() {
        use std::sync::atomic::Ordering;

        truce_test::assert_realtime_clean(|| {
            let params = OrbitFmParams::default();
            let reference_params = OrbitFmParams::default();
            params
                .debug_sequencer_enabled
                .store(true, Ordering::Relaxed);
            let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(44_100.0);
            let mut reference =
                BlockRunner::<OrbitFm>::new(&reference_params).sample_rate(44_100.0);
            for (index, length) in [10_000, 12_000, 200].into_iter().enumerate() {
                let mut events = EventList::with_capacity(2);
                if index == 0 {
                    events.push(Event::new(
                        0,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 60,
                            velocity: 120,
                        },
                    ));
                }
                if index == 2 {
                    events.push(Event::new(
                        50,
                        EventBody::NoteOff {
                            group: 0,
                            channel: 0,
                            note: 60,
                            velocity: 0,
                        },
                    ));
                    events.push(Event::new(
                        50,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 64,
                            velocity: 120,
                        },
                    ));
                }
                let input = vec![0.0; length];
                let actual = runner.run(&params, &[&input], &EventList::with_capacity(0));
                let expected = reference.run(&reference_params, &[&input], &events);
                assert!(
                    actual.audio[0] == expected.audio[0],
                    "audio differed in block {index}"
                );
            }
        });
    }

    #[test]
    fn routing_parameters_and_modulator_defaults_keep_their_full_ranges() {
        let params = OrbitFmParams::default();
        let routes = [
            &params.route_0_to_0_tune,
            &params.route_0_to_1_tune,
            &params.route_0_to_2_tune,
            &params.route_0_to_3_tune,
            &params.route_1_to_0_tune,
            &params.route_1_to_1_tune,
            &params.route_1_to_2_tune,
            &params.route_1_to_3_tune,
            &params.route_2_to_0_tune,
            &params.route_2_to_1_tune,
            &params.route_2_to_2_tune,
            &params.route_2_to_3_tune,
            &params.route_3_to_0_tune,
            &params.route_3_to_1_tune,
            &params.route_3_to_2_tune,
            &params.route_3_to_3_tune,
        ];
        let modulator_amplitudes = [
            &params.modulator_amplitude_0,
            &params.modulator_amplitude_1,
            &params.modulator_amplitude_2,
            &params.modulator_amplitude_3,
        ];
        let octave_routes = [
            &params.route_0_to_0_octave,
            &params.route_0_to_1_octave,
            &params.route_0_to_2_octave,
            &params.route_0_to_3_octave,
            &params.route_1_to_0_octave,
            &params.route_1_to_1_octave,
            &params.route_1_to_2_octave,
            &params.route_1_to_3_octave,
            &params.route_2_to_0_octave,
            &params.route_2_to_1_octave,
            &params.route_2_to_2_octave,
            &params.route_2_to_3_octave,
            &params.route_3_to_0_octave,
            &params.route_3_to_1_octave,
            &params.route_3_to_2_octave,
            &params.route_3_to_3_octave,
        ];

        assert!(routes.iter().all(|route| route.read() == 0.0));
        assert!(
            routes
                .iter()
                .all(|route| route.info.range.min() == -128.0 && route.info.range.max() == 128.0)
        );
        assert!(octave_routes.iter().all(|route| route.read() == 0.0
            && route.info.range.min() == -1.0
            && route.info.range.max() == 1.0));
        assert!(
            modulator_amplitudes
                .iter()
                .all(|amplitude| amplitude.read() == 1.0)
        );
        assert!(modulator_amplitudes.iter().all(
            |amplitude| amplitude.info.range.min() == -1.0 && amplitude.info.range.max() == 1.0
        ));

        params.route_0_to_0_tune.set_value(-128.0);
        params.route_3_to_3_tune.set_value(128.0);
        params.modulator_amplitude_0.set_value(-1.0);
        params.modulator_amplitude_3.set_value(1.0);
        assert_eq!(params.route_0_to_0_tune.read(), -128.0);
        assert_eq!(params.route_3_to_3_tune.read(), 128.0);
        assert_eq!(params.modulator_amplitude_0.read(), -1.0);
        assert_eq!(params.modulator_amplitude_3.read(), 1.0);
    }

    #[test]
    fn octave_up_parameters_default_to_zero_and_keep_their_unit_ranges() {
        let params = OrbitFmParams::default();
        let octave_ups = [
            &params.octave_up_0,
            &params.octave_up_1,
            &params.octave_up_2,
            &params.octave_up_3,
        ];
        assert!(octave_ups.iter().all(|octave_up| octave_up.read() == 0.0));

        params.octave_up_0.set_value(0.25);
        params.octave_up_3.set_value(1.0);
        assert_eq!(params.octave_up_0.read(), 0.25);
        assert_eq!(params.octave_up_3.read(), 1.0);
    }

    #[test]
    fn envelope_time_host_parameters_use_the_one_millisecond_minimum() {
        let params = OrbitFmParams::default();
        for param in [
            &params.env0_attack,
            &params.env0_decay,
            &params.env0_release,
            &params.env1_attack,
            &params.env1_decay,
            &params.env1_release,
            &params.env2_attack,
            &params.env2_decay,
            &params.env2_release,
            &params.env3_attack,
            &params.env3_decay,
            &params.env3_release,
        ] {
            assert_eq!(param.info.range.min(), 0.001);
            assert_eq!(param.info.range.max(), 10.0);
            param.set_value(0.0);
            assert!((param.read() - 0.001).abs() < 1e-7);
        }
    }

    #[test]
    fn operator_control_parameters_have_expected_defaults_and_ranges() {
        let params = OrbitFmParams::default();
        let carrier_assignments = [
            &params.env0_op0_carrier,
            &params.env0_op1_carrier,
            &params.env0_op2_carrier,
            &params.env0_op3_carrier,
            &params.env1_op0_carrier,
            &params.env1_op1_carrier,
            &params.env1_op2_carrier,
            &params.env1_op3_carrier,
            &params.env2_op0_carrier,
            &params.env2_op1_carrier,
            &params.env2_op2_carrier,
            &params.env2_op3_carrier,
            &params.env3_op0_carrier,
            &params.env3_op1_carrier,
            &params.env3_op2_carrier,
            &params.env3_op3_carrier,
        ];
        let modulator_assignments = [
            &params.env0_op0_modulator,
            &params.env0_op1_modulator,
            &params.env0_op2_modulator,
            &params.env0_op3_modulator,
            &params.env1_op0_modulator,
            &params.env1_op1_modulator,
            &params.env1_op2_modulator,
            &params.env1_op3_modulator,
            &params.env2_op0_modulator,
            &params.env2_op1_modulator,
            &params.env2_op2_modulator,
            &params.env2_op3_modulator,
            &params.env3_op0_modulator,
            &params.env3_op1_modulator,
            &params.env3_op2_modulator,
            &params.env3_op3_modulator,
        ];
        assert_eq!(carrier_assignments[0].read(), 1.0);
        assert!(
            carrier_assignments[1..]
                .iter()
                .all(|param| param.read() == 0.0)
        );
        assert!(
            carrier_assignments
                .iter()
                .all(|param| param.info.range.min() == -1.0 && param.info.range.max() == 1.0)
        );
        assert!(modulator_assignments.iter().all(|param| param.read() == 0.0
            && param.info.range.min() == -1.0
            && param.info.range.max() == 1.0));
        assert_eq!(
            [
                params.pitch_reference_0.value(),
                params.pitch_reference_1.value(),
                params.pitch_reference_2.value(),
                params.pitch_reference_3.value(),
            ],
            [OperatorPitchReference::MidiNote; 4]
        );
        assert_eq!(
            [
                params.tune_pitch_0.read(),
                params.tune_pitch_1.read(),
                params.tune_pitch_2.read(),
                params.tune_pitch_3.read(),
            ],
            [0.0; 4]
        );
        for tune in [
            &params.tune_pitch_0,
            &params.tune_pitch_1,
            &params.tune_pitch_2,
            &params.tune_pitch_3,
        ] {
            assert_eq!(tune.info.range.min(), -64.0);
            assert_eq!(tune.info.range.max(), 64.0);
        }

        params
            .pitch_reference_0
            .set_value(OperatorPitchReference::Operator3);
        params.tune_pitch_0.set_value(-64.0);
        params.tune_pitch_3.set_value(64.0);
        params.env0_op2_carrier.set_value(0.75);
        assert_eq!(
            params.pitch_reference_0.value(),
            OperatorPitchReference::Operator3
        );
        assert_eq!(params.tune_pitch_0.read(), -64.0);
        assert_eq!(params.tune_pitch_3.read(), 64.0);
        assert_eq!(params.env0_op2_carrier.read(), 0.75);
    }

    #[test]
    fn host_route_amounts_change_audio_with_signed_and_summed_routes() {
        let unrouted = render_routes(0.0, 0.0);
        let positive = render_routes(0.5, 0.0);
        let negative = render_routes(-0.5, 0.0);
        let summed = render_routes(0.25, 0.25);

        assert!(
            positive
                .iter()
                .zip(&unrouted)
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
        assert!(
            negative
                .iter()
                .zip(&unrouted)
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
        assert!(
            summed
                .iter()
                .zip(&unrouted)
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
        assert!(
            positive
                .iter()
                .zip(&negative)
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
    }

    #[test]
    fn route_and_amplitude_updates_take_effect_at_block_boundaries_with_history() {
        let baseline_params = routed_params();
        let route_params = routed_params();
        let changed_params = routed_params();
        let mut baseline = BlockRunner::<OrbitFm>::new(&baseline_params).sample_rate(48_000.0);
        let mut route_only = BlockRunner::<OrbitFm>::new(&route_params).sample_rate(48_000.0);
        let mut changed = BlockRunner::<OrbitFm>::new(&changed_params).sample_rate(48_000.0);

        let mut note = EventList::with_capacity(1);
        note.push(Event::new(
            1,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 69,
                velocity: 127,
            },
        ));
        let first_input = vec![0.0; 3];
        let baseline_first = baseline.run(&baseline_params, &[&first_input], &note);
        let route_first = route_only.run(&route_params, &[&first_input], &note);
        let changed_first = changed.run(&changed_params, &[&first_input], &note);
        assert_eq!(baseline_first.audio[0], changed_first.audio[0]);
        assert_eq!(baseline_first.audio[0], route_first.audio[0]);

        route_params.route_0_to_0_tune.set_value(0.5);
        route_params.modulator_amplitude_0.set_value(0.5);
        changed_params.route_0_to_0_tune.set_value(0.5);
        changed_params.modulator_amplitude_0.set_value(1.0);
        let baseline_second =
            baseline.run(&baseline_params, &[&[0.0; 5]], &EventList::with_capacity(0));
        let route_second =
            route_only.run(&route_params, &[&[0.0; 5]], &EventList::with_capacity(0));
        let changed_second =
            changed.run(&changed_params, &[&[0.0; 5]], &EventList::with_capacity(0));
        assert_eq!(route_second.audio[0][0], baseline_second.audio[0][0]);
        assert_ne!(route_second.audio[0][1], baseline_second.audio[0][1]);
        assert_eq!(changed_second.audio[0][0], route_second.audio[0][0]);
        assert_eq!(changed_second.audio[0][1], route_second.audio[0][1]);
        assert_ne!(changed_second.audio[0][2], route_second.audio[0][2]);
        assert!(
            changed_second.audio[0]
                .iter()
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn host_assignment_changes_apply_at_the_next_block_for_active_voices() {
        let changed_params = routed_params();
        let baseline_params = routed_params();
        changed_params.env0_op0_carrier.set_value(0.0);
        baseline_params.env0_op0_carrier.set_value(0.0);
        changed_params.env0_op1_carrier.set_value(0.0);
        baseline_params.env0_op1_carrier.set_value(0.0);
        let mut changed = BlockRunner::<OrbitFm>::new(&changed_params).sample_rate(48_000.0);
        let mut baseline = BlockRunner::<OrbitFm>::new(&baseline_params).sample_rate(48_000.0);
        let mut note = EventList::with_capacity(1);
        note.push(Event::new(
            0,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 69,
                velocity: 127,
            },
        ));

        let first = [0.0; 8];
        let changed_first = changed.run(&changed_params, &[&first], &note);
        let baseline_first = baseline.run(&baseline_params, &[&first], &note);
        assert_eq!(changed_first.audio[0], baseline_first.audio[0]);
        assert!(changed_first.audio[0].iter().all(|sample| *sample == 0.0));

        changed_params.env0_op0_carrier.set_value(-1.0);
        let empty_events = EventList::with_capacity(0);
        let next = [0.0; 8];
        let changed_next = changed.run(&changed_params, &[&next], &empty_events);
        let baseline_next = baseline.run(&baseline_params, &[&next], &empty_events);
        assert!(
            changed_next.audio[0]
                .iter()
                .zip(&baseline_next.audio[0])
                .any(|(changed, baseline)| (changed - baseline).abs() > 0.01)
        );
        assert!(
            changed_next.audio[0]
                .iter()
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn modulator_assignment_automation_preserves_base_and_one_sample_feedback() {
        let baseline_params = routed_params();
        let changed_params = routed_params();
        for params in [&baseline_params, &changed_params] {
            params.env0_op1_carrier.set_value(0.0);
            params.route_0_to_0_tune.set_value(1.0);
        }
        let mut baseline = BlockRunner::<OrbitFm>::new(&baseline_params).sample_rate(48_000.0);
        let mut changed = BlockRunner::<OrbitFm>::new(&changed_params).sample_rate(48_000.0);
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
        let first = [0.0; 128];
        assert_eq!(
            baseline.run(&baseline_params, &[&first], &events).audio,
            changed.run(&changed_params, &[&first], &events).audio
        );
        changed_params.env0_op0_modulator.set_value(1.0);
        let empty = EventList::with_capacity(0);
        let baseline_audio = baseline.run(&baseline_params, &[&[0.0; 8]], &empty).audio;
        let changed_audio = changed.run(&changed_params, &[&[0.0; 8]], &empty).audio;
        assert_eq!(baseline_audio[0][0], changed_audio[0][0]);
        assert_eq!(baseline_audio[0][1], changed_audio[0][1]);
        assert!(
            baseline_audio[0][2..]
                .iter()
                .zip(&changed_audio[0][2..])
                .any(|(a, b)| (a - b).abs() > 1e-5)
        );
        assert_eq!(changed_params.modulator_amplitude_0.read(), 0.5);
        assert_eq!(changed_params.env0_op0_modulator.read(), 1.0);
    }

    #[test]
    fn operator_octave_route_automation_uses_prior_block_history_and_preserves_base() {
        let changed_params = routed_params();
        let reference_params = routed_params();
        for params in [&changed_params, &reference_params] {
            params.octave_up_0.set_value(0.25);
        }
        let mut changed = BlockRunner::<OrbitFm>::new(&changed_params).sample_rate(48_000.0);
        let mut reference = BlockRunner::<OrbitFm>::new(&reference_params).sample_rate(48_000.0);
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
        let input = [0.0; 20];
        assert_eq!(
            changed.run(&changed_params, &[&input], &events).audio,
            reference.run(&reference_params, &[&input], &events).audio
        );
        changed_params.route_0_to_0_octave.set_value(1.0);
        let empty = EventList::with_capacity(0);
        let first = changed.run(&changed_params, &[&[0.0; 1]], &empty);
        let baseline = reference.run(&reference_params, &[&[0.0; 1]], &empty);
        assert_ne!(first.audio, baseline.audio);
        assert!(
            changed_params
                .pitch_snapshot
                .read_latest()
                .unwrap()
                .octave_ups[0]
                > 0.25
        );
        assert_eq!(changed_params.octave_up_0.read(), 0.25);
        assert_eq!(changed_params.route_0_to_0_octave.read(), 1.0);
    }

    #[test]
    fn tune_and_octave_assignment_automation_changes_active_voice_without_overwriting_knobs() {
        let params = routed_params();
        params.tune_pitch_0.set_value(2.0);
        params.octave_up_0.set_value(0.25);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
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
        runner.run(&params, &[&[0.0; 128]], &events);
        let before = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(before.result_pitches[0][0], 71.0);
        assert_eq!(before.octave_ups[0], 0.25);

        params.env0_op0_tune.set_value(12.0);
        params.env0_op0_octave.set_value(1.0);
        let output = runner.run(&params, &[&[0.0; 8]], &EventList::with_capacity(0));
        assert!(output.audio[0].iter().all(|sample| sample.is_finite()));
        let after = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(after.result_pitches[0][0], 83.0);
        assert_eq!(after.octave_ups[0], 1.0);
        assert_eq!(params.tune_pitch_0.read(), 2.0);
        assert_eq!(params.octave_up_0.read(), 0.25);
    }

    #[test]
    fn tune_and_octave_assignments_have_zero_defaults_and_signed_ranges() {
        let params = OrbitFmParams::default();
        let tunes = [
            &params.env0_op0_tune,
            &params.env0_op1_tune,
            &params.env0_op2_tune,
            &params.env0_op3_tune,
            &params.env1_op0_tune,
            &params.env1_op1_tune,
            &params.env1_op2_tune,
            &params.env1_op3_tune,
            &params.env2_op0_tune,
            &params.env2_op1_tune,
            &params.env2_op2_tune,
            &params.env2_op3_tune,
            &params.env3_op0_tune,
            &params.env3_op1_tune,
            &params.env3_op2_tune,
            &params.env3_op3_tune,
        ];
        let octaves = [
            &params.env0_op0_octave,
            &params.env0_op1_octave,
            &params.env0_op2_octave,
            &params.env0_op3_octave,
            &params.env1_op0_octave,
            &params.env1_op1_octave,
            &params.env1_op2_octave,
            &params.env1_op3_octave,
            &params.env2_op0_octave,
            &params.env2_op1_octave,
            &params.env2_op2_octave,
            &params.env2_op3_octave,
            &params.env3_op0_octave,
            &params.env3_op1_octave,
            &params.env3_op2_octave,
            &params.env3_op3_octave,
        ];
        assert!(tunes.iter().all(|param| param.read() == 0.0
            && param.info.range.min() == -128.0
            && param.info.range.max() == 128.0));
        assert!(octaves.iter().all(|param| param.read() == 0.0
            && param.info.range.min() == -1.0
            && param.info.range.max() == 1.0));
    }

    #[test]
    fn modulation_amount_host_parameters_use_destination_units() {
        use truce::params::{ParamUnit, Params};

        let params = OrbitFmParams::default();
        let infos = params.param_infos();
        let amounts = |suffix: &str| -> Vec<_> {
            infos
                .iter()
                .filter(|info| {
                    (info.name.starts_with("Envelope ") || info.name.starts_with("Operator "))
                        && info.name.contains(" to Operator ")
                        && info.name.ends_with(suffix)
                })
                .collect()
        };

        // 16 routes and 16 envelope assignments per destination parameter.
        for (suffix, limit, unit) in [
            (" Tune", 128.0, ParamUnit::Semitones),
            (" X", 532.0, ParamUnit::Semitones),
            (" Y", 532.0, ParamUnit::Semitones),
        ] {
            let found = amounts(suffix);
            assert_eq!(found.len(), 32, "{suffix}");
            for info in found {
                assert_eq!(info.range.min(), -limit, "{}", info.name);
                assert_eq!(info.range.max(), limit, "{}", info.name);
                assert_eq!(info.default_plain, 0.0, "{}", info.name);
                assert_eq!(info.unit, unit, "{}", info.name);
            }
        }
        let octaves = amounts(" Octave");
        assert_eq!(octaves.len(), 32);
        assert!(octaves.iter().all(|info| info.range.min() == -1.0
            && info.range.max() == 1.0
            && info.default_plain == 0.0));
    }

    #[test]
    fn each_coordinate_mode_keeps_its_own_modulation_amounts() {
        use crate::operator_coordinates::CoordinateMode;

        let params = routed_params();
        // Operator 1 stops modulating so the envelope amounts are the only modulation.
        params.modulator_amplitude_1.set_value(0.0);
        params.env0_op0_tune.set_value(7.0);
        params.env0_op0_octave.set_value(0.5);
        params.env0_op0_x.set_value(-250.0);
        params.env0_op0_y.set_value(125.5);
        params.route_1_to_0_tune.set_value(-3.25);
        params.route_1_to_0_octave.set_value(-0.5);
        params.route_1_to_0_x.set_value(40.0);
        params.route_1_to_0_y.set_value(-60.0);
        let amounts = |params: &OrbitFmParams| {
            [
                params.env0_op0_tune.read(),
                params.env0_op0_octave.read(),
                params.env0_op0_x.read(),
                params.env0_op0_y.read(),
                params.route_1_to_0_tune.read(),
                params.route_1_to_0_octave.read(),
                params.route_1_to_0_x.read(),
                params.route_1_to_0_y.read(),
            ]
        };
        let before = amounts(&params);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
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
        let input = [0.0; 128];
        let empty = EventList::with_capacity(0);
        let mut snapshots = Vec::new();
        for (index, mode) in [
            OperatorCoordinateMode::TuneOctave,
            OperatorCoordinateMode::Xy,
            OperatorCoordinateMode::TuneOctave,
        ]
        .into_iter()
        .enumerate()
        {
            params.coordinate_mode_0.set_value(mode);
            runner.run(
                &params,
                &[&input],
                if index == 0 { &events } else { &empty },
            );
            let snapshot = params.pitch_snapshot.read_latest().unwrap();
            snapshots.push((snapshot.result_pitches[0][0], snapshot.octave_ups[0]));
        }

        assert_eq!(snapshots[0], (76.0, 0.5));
        let expected = CoordinateMode::Xy
            .resolve([0.5; 2], [-250.0, 125.5], 69.0)
            .unwrap();
        assert!((snapshots[1].0 - expected.pitch).abs() < 1e-3);
        assert!((snapshots[1].1 - expected.octave_up).abs() < 1e-4);
        assert_eq!(snapshots[2], snapshots[0]);
        assert_eq!(amounts(&params), before);
    }

    #[test]
    fn pitch_reference_tuning_and_carrier_host_changes_apply_at_block_boundaries() {
        let baseline_params = routed_params();
        let changed_params = routed_params();
        let mut baseline = BlockRunner::<OrbitFm>::new(&baseline_params).sample_rate(48_000.0);
        let mut changed = BlockRunner::<OrbitFm>::new(&changed_params).sample_rate(48_000.0);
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
        let first_input = [0.0; 8];
        let baseline_first = baseline.run(&baseline_params, &[&first_input], &events);
        let changed_first = changed.run(&changed_params, &[&first_input], &events);
        assert_eq!(baseline_first.audio[0], changed_first.audio[0]);

        changed_params
            .pitch_reference_0
            .set_value(OperatorPitchReference::Constant60);
        changed_params.tune_pitch_0.set_value(12.0);
        changed_params.env0_op0_carrier.set_value(0.5);
        let empty_events = EventList::with_capacity(0);
        let next_input = [0.0; 32];
        let baseline_next = baseline.run(&baseline_params, &[&next_input], &empty_events);
        let changed_next = changed.run(&changed_params, &[&next_input], &empty_events);

        assert!(
            baseline_next.audio[0]
                .iter()
                .zip(&changed_next.audio[0])
                .any(|(baseline, changed)| (baseline - changed).abs() > 0.01)
        );
    }

    #[test]
    fn host_coordinate_mode_automation_transitions_references_without_parameter_writes() {
        let params = routed_params();
        params
            .pitch_reference_0
            .set_value(OperatorPitchReference::Constant60);
        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::Xy);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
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

        runner.run(&params, &[&[0.0; 8]], &events);
        let xy = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(xy.effective_references[0], 6);
        assert_eq!(xy.result_pitches[0][0], crate::spiral::SPIRAL_CENTER_PITCH);
        assert_eq!(
            params.pitch_reference_0.value(),
            OperatorPitchReference::Constant60
        );

        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::TuneOctave);
        runner.run(&params, &[&[0.0; 8]], &EventList::with_capacity(0));
        let tune = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(tune.effective_references[0], 1);
        assert_eq!(tune.result_pitches[0][0], 60.0);
        assert_eq!(
            params.pitch_reference_0.value(),
            OperatorPitchReference::Constant60
        );

        params
            .pitch_reference_0
            .set_value(OperatorPitchReference::Center);
        runner.run(&params, &[&[0.0; 8]], &EventList::with_capacity(0));
        let center = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(center.effective_references[0], 6);
        assert_eq!(
            center.result_pitches[0][0],
            crate::spiral::SPIRAL_CENTER_PITCH
        );
    }

    #[test]
    fn host_coordinate_mode_switches_recall_each_modes_controls() {
        let params = routed_params();
        params.tune_pitch_0.set_value(12.0);
        params.octave_up_0.set_value(0.375);
        params.xy_x_0.set_value(50.0);
        params.xy_y_0.set_value(-25.0);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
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
        let input = [0.0; 8];
        let empty_events = EventList::with_capacity(0);

        runner.run(&params, &[&input], &events);
        let tune = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(tune.result_pitches[0][0], 81.0);
        assert_eq!(tune.octave_ups[0], 0.375);

        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::Xy);
        runner.run(&params, &[&input], &empty_events);
        let xy = params.pitch_snapshot.read_latest().unwrap();
        let reference = crate::spiral::pitch_to_point(69.0, 0.0).unwrap();
        let expected_xy = crate::spiral::point_to_pitch(crate::spiral::SpiralPoint {
            x: reference.x + 50.0,
            y: reference.y - 25.0,
        })
        .unwrap();
        assert!((xy.result_pitches[0][0] - expected_xy.0).abs() < 1e-4);
        assert!((xy.octave_ups[0] - expected_xy.1).abs() < 1e-4);
        assert_ne!(xy.result_pitches[0][0], tune.result_pitches[0][0]);

        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::TuneOctave);
        runner.run(&params, &[&input], &empty_events);
        let tune_again = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(tune_again.result_pitches[0][0], tune.result_pitches[0][0]);
        assert_eq!(tune_again.octave_ups[0], tune.octave_ups[0]);

        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::Xy);
        runner.run(&params, &[&input], &empty_events);
        let xy_again = params.pitch_snapshot.read_latest().unwrap();
        assert_eq!(xy_again.result_pitches[0][0], xy.result_pitches[0][0]);
        assert_eq!(xy_again.octave_ups[0], xy.octave_ups[0]);

        assert_eq!(params.tune_pitch_0.read(), 12.0);
        assert_eq!(params.octave_up_0.read(), 0.375);
        assert_eq!(params.xy_x_0.read(), 50.0);
        assert_eq!(params.xy_y_0.read(), -25.0);
    }

    #[test]
    fn host_coordinate_modes_apply_only_their_own_envelope_and_operator_amounts() {
        for (envelope, second_slot) in [(true, false), (true, true), (false, false), (false, true)]
        {
            let params = routed_params();
            params.octave_up_0.set_value(0.5);
            params.xy_x_0.set_value(50.0);
            params.xy_y_0.set_value(-25.0);
            let slot = usize::from(second_slot);
            // Tune/Octave amounts and X/Y amounts for the same envelope or route.
            let (tune_octave_amount, xy_amount) = if second_slot {
                (0.1, -30.0)
            } else {
                (3.0, 40.0)
            };
            match (envelope, second_slot) {
                (true, false) => {
                    params.env0_op0_tune.set_value(tune_octave_amount);
                    params.env0_op0_x.set_value(xy_amount);
                }
                (true, true) => {
                    params.env0_op0_octave.set_value(tune_octave_amount);
                    params.env0_op0_y.set_value(xy_amount);
                }
                (false, false) => {
                    params.route_1_to_0_tune.set_value(tune_octave_amount);
                    params.route_1_to_0_x.set_value(xy_amount);
                }
                (false, true) => {
                    params.route_1_to_0_octave.set_value(tune_octave_amount);
                    params.route_1_to_0_y.set_value(xy_amount);
                }
            }
            let tune_octave_destination = [DestinationId::Tune, DestinationId::Octave][slot];
            let xy_destination = [DestinationId::X, DestinationId::Y][slot];
            if envelope {
                params.set_assignment_flag(
                    ModulationSource::Envelope(0),
                    0,
                    tune_octave_destination,
                    true,
                );
                params.set_assignment_flag(ModulationSource::Envelope(0), 0, xy_destination, true);
            } else {
                params.set_assignment_flag(
                    ModulationSource::Operator(1),
                    0,
                    tune_octave_destination,
                    true,
                );
                params.set_assignment_flag(ModulationSource::Operator(1), 0, xy_destination, true);
            }
            let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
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
            let input = [0.0; 512];
            let empty_events = EventList::with_capacity(0);

            for (index, xy) in [false, true, false].into_iter().enumerate() {
                params.coordinate_mode_0.set_value(if xy {
                    OperatorCoordinateMode::Xy
                } else {
                    OperatorCoordinateMode::TuneOctave
                });
                runner.run(
                    &params,
                    &[&input],
                    if index == 0 { &events } else { &empty_events },
                );

                let mut source_samples = [0.0; 2];
                params.scope.read_recent(1, &mut source_samples);
                // Operator routes scale the previous source sample by its 0.5 modulator amplitude.
                let scale = if envelope {
                    1.0
                } else {
                    source_samples[0] * 0.5
                };
                let (tune_octave_amount, xy_amount) = (tune_octave_amount as f32, xy_amount as f32);
                assert!((scale * xy_amount).abs() > 0.001);
                let (expected_pitch, expected_blend) = if xy {
                    let modulation = scale * xy_amount;
                    let reference = crate::spiral::pitch_to_point(69.0, 0.0).unwrap();
                    let point = crate::spiral::SpiralPoint {
                        x: reference.x + 50.0 + if second_slot { 0.0 } else { modulation },
                        y: reference.y - 25.0 + if second_slot { modulation } else { 0.0 },
                    };
                    crate::spiral::point_to_pitch(point).unwrap()
                } else {
                    let modulation = scale * tune_octave_amount;
                    (
                        69.0 + if second_slot { 0.0 } else { modulation },
                        0.5 + if second_slot { modulation } else { 0.0 },
                    )
                };
                let snapshot = params.pitch_snapshot.read_latest().unwrap();
                assert!(
                    (snapshot.result_pitches[0][0] - expected_pitch).abs() < 1e-3,
                    "envelope={envelope}, second_slot={second_slot}, xy={xy}"
                );
                assert!(
                    (snapshot.octave_ups[0] - expected_blend).abs() < 1e-4,
                    "envelope={envelope}, second_slot={second_slot}, xy={xy}"
                );
                if envelope {
                    assert!(params.assignment_flag(
                        ModulationSource::Envelope(0),
                        0,
                        tune_octave_destination
                    ));
                    assert!(params.assignment_flag(
                        ModulationSource::Envelope(0),
                        0,
                        xy_destination
                    ));
                } else {
                    assert!(params.assignment_flag(
                        ModulationSource::Operator(1),
                        0,
                        tune_octave_destination
                    ));
                    assert!(params.assignment_flag(
                        ModulationSource::Operator(1),
                        0,
                        xy_destination
                    ));
                }
            }
        }
    }

    #[test]
    fn routed_overlapping_voices_preserve_offsets_across_variable_blocks() {
        let render = |routed: bool| {
            let params = routed_params();
            if routed {
                params.route_0_to_1_tune.set_value(1.0);
                params.route_1_to_0_tune.set_value(-0.5);
                params.route_0_to_0_tune.set_value(0.25);
                params.octave_up_0.set_value(0.25);
                params.octave_up_1.set_value(0.75);
            }
            let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
            let mut output = Vec::new();

            for (block_index, frames) in [19, 73, 11, 257].into_iter().enumerate() {
                let mut events = EventList::with_capacity(2);
                if block_index == 0 {
                    events.push(Event::new(
                        7,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 60,
                            velocity: 127,
                        },
                    ));
                }
                if block_index == 1 {
                    events.push(Event::new(
                        41,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 67,
                            velocity: 127,
                        },
                    ));
                }
                let input = vec![0.0; frames];
                let block = runner.run(&params, &[&input], &events);
                assert!(block.audio[0].iter().all(|sample| sample.is_finite()));
                output.extend_from_slice(&block.audio[0]);
            }

            output
        };

        let unrouted = render(false);
        let routed = render(true);
        assert_eq!(routed.len(), 360);
        assert!(routed[..7].iter().all(|sample| *sample == 0.0));
        assert!(
            routed
                .iter()
                .zip(unrouted)
                .any(|(a, b)| (a - b).abs() > 0.01)
        );
    }

    #[test]
    fn pitch_snapshots_track_modulated_voices_and_release_across_variable_blocks() {
        let make_params = || {
            let params = routed_params();
            params.route_0_to_0_tune.set_value(0.5);
            params.env0_release.set_value(0.001);
            params.octave_up_0.set_value(0.25);
            params
        };
        let params = make_params();
        let reference_params = make_params();
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
        let mut reference_runner =
            BlockRunner::<OrbitFm>::new(&reference_params).sample_rate(48_000.0);

        let mut note_ons = EventList::with_capacity(2);
        note_ons.push(Event::new(
            0,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 60,
                velocity: 127,
            },
        ));
        note_ons.push(Event::new(
            7,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 67,
                velocity: 127,
            },
        ));
        let first = [0.0; 19];
        let rendered = runner.run(&params, &[&first], &note_ons);
        let reference = reference_runner.run(&reference_params, &[&first], &note_ons);
        assert_eq!(rendered.audio, reference.audio);

        let frame = params.pitch_snapshot.read_latest().unwrap();
        assert!(frame.active_voices[0]);
        assert!(frame.active_voices[1]);
        assert!(frame.result_pitches[0][0] > 60.0);
        assert_eq!(frame.octave_ups[0], 0.25);

        let mut note_off = EventList::with_capacity(1);
        note_off.push(Event::new(
            0,
            EventBody::NoteOff {
                group: 0,
                channel: 0,
                note: 60,
                velocity: 0,
            },
        ));
        let release = [0.0; 11];
        let rendered = runner.run(&params, &[&release], &note_off);
        let reference = reference_runner.run(&reference_params, &[&release], &note_off);
        assert_eq!(rendered.audio, reference.audio);
        let release_frame = params.pitch_snapshot.read_latest().unwrap();
        assert!(release_frame.active_voices[0]);
        assert!(release_frame.active_voices[1]);

        for frames in [37, 73] {
            let input = vec![0.0; frames];
            let rendered = runner.run(&params, &[&input], &EventList::with_capacity(0));
            let reference =
                reference_runner.run(&reference_params, &[&input], &EventList::with_capacity(0));
            assert_eq!(rendered.audio, reference.audio);
        }
        let final_frame = params.pitch_snapshot.read_latest().unwrap();
        assert!(!final_frame.active_voices[0]);
        assert!(final_frame.active_voices[1]);
        assert_eq!(final_frame.result_pitches[0], [0.0; 4]);

        assert_eq!(params.route_0_to_0_tune.read(), 0.5);
        assert_eq!(params.modulator_amplitude_0.read(), 0.5);
        assert_eq!(params.octave_up_0.read(), 0.25);
    }

    #[test]
    fn routed_cycles_process_offsets_and_stereo_voices() {
        for channels in [1, 2] {
            let render = |routed: bool| {
                let mut builder = driver!(Plugin)
                    .set_param(P::MasterVolume, 1.0)
                    .set_param(P::Env0Attack, 0.0)
                    .set_param(P::Env0Decay, 0.0)
                    .set_param(P::Env0Sustain, 1.0)
                    .set_param(P::Env0Op0Carrier, 1.0)
                    .set_param(P::Env0Op1Carrier, 1.0)
                    .set_param(P::ModulatorAmplitude0, normalize(0.5, -1.0, 1.0))
                    .set_param(P::ModulatorAmplitude1, normalize(0.5, -1.0, 1.0))
                    .sample_rate(48_000.0)
                    .channels(channels)
                    .block_size(37)
                    .duration(Duration::from_millis(20));
                if routed {
                    builder = builder
                        .set_param(P::Route0To1Tune, normalize(1.0, -128.0, 128.0))
                        .set_param(P::Route1To0Tune, normalize(-0.5, -128.0, 128.0))
                        .set_param(P::Route0To0Tune, normalize(0.25, -128.0, 128.0))
                        .set_param(P::OctaveUp0, 0.5)
                        .set_param(P::OctaveUp1, 1.0);
                }
                builder
                    .script(|script| {
                        script.wait_samples(7);
                        script.note_on(60, 1.0);
                        script.wait_samples(13);
                        script.note_on(67, 0.8);
                        script.wait_samples(200);
                        script.note_off(60);
                    })
                    .run()
            };

            let routed = render(true);
            let unrouted = render(false);
            assertions::assert_nonzero(&routed);
            assertions::assert_no_nans(&routed);
            assert!(
                routed
                    .output
                    .iter()
                    .flatten()
                    .all(|sample| sample.is_finite())
            );
            assert!(routed.output[0][..7].iter().all(|sample| *sample == 0.0));
            assert!(
                routed.output[0]
                    .iter()
                    .zip(&unrouted.output[0])
                    .any(|(a, b)| (a - b).abs() > 0.01)
            );
            assert_eq!(routed.output.len(), channels);
            if channels == 2 {
                assert_eq!(routed.output[0], routed.output[1]);
            }
        }
    }

    #[test]
    fn plugin_routing_observes_frequency_and_oscillator_limits() {
        let capped_audio = driver!(Plugin)
            .set_param(P::Env0Attack, 0.0)
            .set_param(P::Env0Decay, 0.0)
            .set_param(P::Env0Sustain, 1.0)
            .set_param(P::Env0Op0Carrier, 1.0)
            .set_param(P::ModulatorAmplitude0, normalize(1.0, -1.0, 1.0))
            .set_param(P::Route0To0Tune, normalize(128.0, -128.0, 128.0))
            .sample_rate(48_000.0)
            .channels(1)
            .block_size(64)
            .duration(Duration::from_millis(1))
            .script(|script| script.note_on(127, 1.0))
            .run()
            .output
            .remove(0);
        let base_frequency = 440.0 * 2.0_f32.powf((123.0 - 69.0) / 12.0);
        let output_gain =
            capped_audio[1] / (std::f32::consts::TAU * base_frequency / 48_000.0).sin();
        let frequency_cap = 440.0 * 2.0_f32.powf((123.0 - 69.0) / 12.0);
        // The minimum 1 ms attack doubles the envelope level between samples 1 and 3.
        let capped_sample = 2.0
            * output_gain
            * (std::f32::consts::TAU * (2.0 * base_frequency + frequency_cap) / 48_000.0).sin();
        assert!(
            (capped_audio[3] - capped_sample).abs() < 1e-4,
            "got {}, expected {capped_sample}",
            capped_audio[3]
        );

        let limited_audio = driver!(Plugin)
            .set_param(P::Env0Attack, 0.0)
            .set_param(P::Env0Decay, 0.0)
            .set_param(P::Env0Sustain, 1.0)
            .set_param(P::Env0Op0Carrier, 1.0)
            .sample_rate(8_000.0)
            .channels(1)
            .block_size(64)
            .duration(Duration::from_millis(1))
            .script(|script| script.note_on(127, 1.0))
            .run()
            .output
            .remove(0);
        let limited_phase = std::f32::consts::TAU * 0.245;
        let expected_second_to_first_ratio = 1.5 * 2.0 * limited_phase.cos();
        assert!(
            (limited_audio[2] / limited_audio[1] - expected_second_to_first_ratio).abs() < 1e-4
        );
    }

    #[test]
    fn midi_note_renders_finite_audio() {
        let result = driver!(Plugin)
            .set_param(P::Env0Op0Carrier, 1.0)
            .duration(Duration::from_millis(100))
            .input(InputSource::Constant(0.0))
            .script(|script| {
                script.note_on(69, 0.8);
                script.wait_ms(80);
                script.note_off(69);
            })
            .run();

        assertions::assert_nonzero(&result);
        assertions::assert_no_nans(&result);
    }

    #[test]
    fn overlapping_notes_are_sample_accurate_in_mono_and_stereo() {
        for channels in [1, 2] {
            let render = |first: bool, second: bool| {
                driver!(Plugin)
                    .set_param(P::Env0Op0Carrier, 1.0)
                    .sample_rate(48_000.0)
                    .channels(channels)
                    .block_size(64)
                    .duration(Duration::from_millis(40))
                    .script(|script| {
                        script.wait_samples(17);
                        if first {
                            script.note_on(60, 1.0);
                        }
                        script.wait_samples(31);
                        if second {
                            script.note_on(67, 0.8);
                        }
                        script.wait_samples(300);
                        if first {
                            script.note_off(60);
                        }
                    })
                    .run()
            };
            let both = render(true, true);
            let first = render(true, false);
            let second = render(false, true);
            assert_eq!(both.output.len(), channels);
            for channel in 0..channels {
                for index in 0..both.output[channel].len() {
                    let sample = both.output[channel][index];
                    assert!(sample.is_finite());
                    assert!(
                        (sample - first.output[channel][index] - second.output[channel][index])
                            .abs()
                            < 1e-5
                    );
                    if index < 17 {
                        assert_eq!(sample, 0.0);
                    }
                }
            }
            assert!(both.output[0][18..48].iter().any(|sample| *sample != 0.0));
            assert!(second.output[0][..48].iter().all(|sample| *sample == 0.0));
            assert!(both.output[0][700..].iter().any(|sample| *sample != 0.0));
            if channels == 2 {
                assert_eq!(both.output[0], both.output[1]);
            }
        }
    }

    #[test]
    fn variable_sized_blocks_preserve_event_offsets_across_overlapping_notes() {
        fn render(include_second_note: bool, params: &OrbitFmParams) -> Vec<f32> {
            let mut runner = BlockRunner::<OrbitFm>::new(params);
            let mut output = Vec::new();

            for (block_index, frames) in [19, 73, 11, 257].into_iter().enumerate() {
                let mut events = EventList::with_capacity(2);
                if block_index == 0 {
                    events.push(Event::new(
                        7,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 60,
                            velocity: 127,
                        },
                    ));
                }
                if block_index == 1 && include_second_note {
                    events.push(Event::new(
                        41,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 67,
                            velocity: 127,
                        },
                    ));
                }

                // BlockRunner infers output frame count from inputs; this instrument ignores them.
                let input = vec![0.0; frames];
                let block = runner.run(params, &[&input], &events);
                assert_eq!(block.audio.len(), 1);
                assert_eq!(block.audio[0].len(), frames);
                assert!(block.audio[0].iter().all(|sample| sample.is_finite()));
                output.extend_from_slice(&block.audio[0]);
            }

            output
        }

        let params = OrbitFmParams::default();
        params.env0_op0_carrier.set_value(1.0);
        let single_note = render(false, &params);
        let overlapping_notes = render(true, &params);
        assert_eq!(single_note.len(), 360);
        assert_eq!(overlapping_notes.len(), single_note.len());
        assert!(overlapping_notes[..7].iter().all(|sample| *sample == 0.0));
        for sample_index in 0..=60 {
            assert_eq!(overlapping_notes[sample_index], single_note[sample_index]);
        }
        assert_ne!(overlapping_notes[61], single_note[61]);
    }

    #[test]
    fn full_voice_pool_processes_without_nonfinite_audio() {
        let result = truce_test::assert_realtime_clean(|| {
            driver!(Plugin)
                .set_param(P::Env0Op0Carrier, 1.0)
                .set_param(P::Env0Op1Carrier, 1.0)
                .set_param(P::Env0Op0Modulator, 1.0)
                .set_param(P::Env1Op1Modulator, 0.0)
                .set_param(P::Env0Op0Tune, normalize(12.0, -128.0, 128.0))
                .set_param(P::Env1Op1Octave, 0.0)
                .set_param(P::ModulatorAmplitude0, normalize(0.5, -1.0, 1.0))
                .set_param(P::ModulatorAmplitude1, normalize(-0.5, -1.0, 1.0))
                .set_param(P::Route0To0Tune, normalize(0.5, -128.0, 128.0))
                .set_param(P::Route0To1Tune, normalize(1.0, -128.0, 128.0))
                .set_param(P::Route1To0Tune, normalize(-0.5, -128.0, 128.0))
                .set_param(P::OctaveUp0, 0.5)
                .set_param(P::OctaveUp1, 1.0)
                .duration(Duration::from_millis(40))
                .script(|script| {
                    for note in 48..64 {
                        script.note_on(note, 1.0);
                    }
                    script.wait_samples(256);
                    script.note_off(50);
                    script.note_on(80, 1.0);
                    script.note_on(81, 1.0);
                })
                .run()
        });

        assertions::assert_nonzero(&result);
        assertions::assert_no_nans(&result);
        assert!(
            result
                .output
                .iter()
                .flatten()
                .all(|sample| sample.is_finite())
        );
    }

    #[test]
    fn host_envelope_parameters_shape_the_assigned_operator() {
        fn peak_of_first_blocks(params: &OrbitFmParams) -> f32 {
            let mut runner = BlockRunner::<OrbitFm>::new(params);
            let mut peak = 0.0_f32;
            for block_index in 0..8 {
                let mut events = EventList::with_capacity(1);
                if block_index == 0 {
                    events.push(Event::new(
                        0,
                        EventBody::NoteOn {
                            group: 0,
                            channel: 0,
                            note: 69,
                            velocity: 127,
                        },
                    ));
                }
                let input = vec![0.0; 256];
                let block = runner.run(params, &[&input], &events);
                peak = block.audio[0]
                    .iter()
                    .fold(peak, |peak, s| peak.max(s.abs()));
            }
            peak
        }

        let unassigned_params = OrbitFmParams::default();
        unassigned_params.env0_op0_carrier.set_value(0.0);
        let assigned_params = OrbitFmParams::default();
        assigned_params.env0_op0_carrier.set_value(1.0);
        let slow_params = OrbitFmParams::default();
        slow_params.env0_attack.set_value(1.0);
        slow_params.env0_op0_carrier.set_value(1.0);

        assert_eq!(peak_of_first_blocks(&unassigned_params), 0.0);
        assert!(peak_of_first_blocks(&assigned_params) > 0.4);
        // About 46 ms in, a 1 s assigned attack is still near zero.
        assert!(peak_of_first_blocks(&slow_params) < 0.1);
    }

    #[test]
    fn octave_up_changes_at_block_boundary_without_resetting_phase() {
        let configure = |params: &OrbitFmParams| {
            params.master_volume.set_value(1.0);
            params.env0_attack.set_value(0.0);
            params.env0_decay.set_value(0.0);
            params.env0_sustain.set_value(1.0);
            params.env0_op0_carrier.set_value(1.0);
        };
        let params = OrbitFmParams::default();
        let lower_params = OrbitFmParams::default();
        configure(&params);
        configure(&lower_params);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
        let mut lower_runner = BlockRunner::<OrbitFm>::new(&lower_params).sample_rate(48_000.0);
        let mut note = EventList::with_capacity(2);
        note.push(Event::new(
            0,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 69,
                velocity: 127,
            },
        ));
        note.push(Event::new(
            1,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 72,
                velocity: 127,
            },
        ));
        let first = runner.run(&params, &[&[0.0; 3]], &note);
        let lower_first = lower_runner.run(&lower_params, &[&[0.0; 3]], &note);
        assert_eq!(first.audio[0][0], 0.0);
        assert_eq!(first.audio[0], lower_first.audio[0]);

        params.octave_up_0.set_value(1.0);
        let second = runner.run(&params, &[&[0.0; 4]], &EventList::with_capacity(0));
        let lower_second =
            lower_runner.run(&lower_params, &[&[0.0; 4]], &EventList::with_capacity(0));
        assert!(
            second.audio[0]
                .iter()
                .zip(&lower_second.audio[0])
                .any(|(upper, lower)| (upper - lower).abs() > 0.01)
        );
        assert!(second.audio[0].iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn combined_amplitude_path_is_scaled_once_by_master_volume() {
        fn render(master_volume: f64) -> Vec<f32> {
            let params = OrbitFmParams::default();
            params.master_volume.set_value(master_volume);
            params.env0_attack.set_value(0.0);
            params.env0_decay.set_value(0.0);
            params.env0_sustain.set_value(1.0);
            params.env0_op0_carrier.set_value(1.0);

            let mut runner = BlockRunner::<OrbitFm>::new(&params);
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
            let input = vec![0.0; 48_000];
            runner.run(&params, &[&input], &events).audio[0].clone()
        }

        let full_volume = render(0.6);
        let half_volume = render(0.3);
        for (full, half) in full_volume[24_000..].iter().zip(&half_volume[24_000..]) {
            assert!((half - full * 0.5).abs() < 1e-4);
        }
    }

    #[test]
    fn plugin_state_round_trips() {
        truce_test::assert_state_round_trip::<Plugin>();
    }

    #[test]
    fn operator_and_routing_parameters_round_trip_through_host_state() {
        let source = Plugin::create();
        source.params().route_0_to_1_tune.set_value(-0.75);
        source.params().route_3_to_2_tune.set_value(0.625);
        source.params().modulator_amplitude_0.set_value(-1.0);
        source.params().modulator_amplitude_3.set_value(1.0);
        source.params().octave_up_0.set_value(0.25);
        source.params().octave_up_1.set_value(0.375);
        source.params().octave_up_3.set_value(1.0);
        source
            .params()
            .pitch_reference_0
            .set_value(OperatorPitchReference::Constant60);
        source
            .params()
            .pitch_reference_3
            .set_value(OperatorPitchReference::Operator1);
        source
            .params()
            .pitch_reference_2
            .set_value(OperatorPitchReference::Center);
        source
            .params()
            .coordinate_mode_1
            .set_value(OperatorCoordinateMode::Xy);
        source.params().xy_x_1.set_value(100.0);
        source.params().xy_y_1.set_value(-123.0);
        source.params().tune_pitch_1.set_value(37.5);
        source.params().tune_pitch_0.set_value(-17.25);
        source.params().tune_pitch_3.set_value(64.0);
        source.params().env0_op3_carrier.set_value(0.625);
        source.params().env1_op3_modulator.set_value(-0.75);
        source.params().env0_op2_modulator.set_value(1.0);
        source.params().env0_op0_carrier.set_value(-1.0);
        source.params().env1_op1_carrier.set_value(1.0);
        source.params().env0_op1_tune.set_value(-27.5);
        source.params().env0_op1_octave.set_value(0.375);
        source.params().env1_op3_tune.set_value(100.25);
        source.params().env0_op2_octave.set_value(-0.75);
        source.params().env1_op0_octave.set_value(1.0);
        source.params().env3_attack.set_value(0.25);
        source.params().env3_op3_carrier.set_value(-0.5);
        source.params().env3_op2_tune.set_value(12.0);
        source.params().route_3_to_2_octave.set_value(-0.75);
        source.params().route_1_to_0_tune.set_value(-128.0);
        source.params().route_1_to_0_octave.set_value(-0.5);
        source.params().route_2_to_1_x.set_value(300.5);
        source.params().route_0_to_3_y.set_value(-532.0);
        source.params().env2_op1_x.set_value(123.5);
        source.params().env3_op0_y.set_value(-400.25);
        source.params().set_assignment_flag(
            ModulationSource::Operator(3),
            3,
            DestinationId::Octave,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(0),
            1,
            DestinationId::Tune,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(0),
            1,
            DestinationId::Octave,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::X,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(0),
            3,
            DestinationId::Y,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(1),
            2,
            DestinationId::X,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Operator(1),
            2,
            DestinationId::Y,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(0),
            0,
            DestinationId::Carrier,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Carrier,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Modulator,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(3),
            3,
            DestinationId::Carrier,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(2),
            1,
            DestinationId::X,
            true,
        );
        source.params().set_assignment_flag(
            ModulationSource::Envelope(3),
            0,
            DestinationId::Y,
            true,
        );
        let state = truce::core::state::snapshot_plugin(&source);

        let mut restored = Plugin::create();
        truce::core::state::restore_plugin(&mut restored, &state).unwrap();

        assert_eq!(restored.params().route_0_to_1_tune.read(), -0.75);
        assert_eq!(restored.params().route_3_to_2_tune.read(), 0.625);
        assert_eq!(restored.params().modulator_amplitude_0.read(), -1.0);
        assert_eq!(restored.params().modulator_amplitude_3.read(), 1.0);
        assert_eq!(restored.params().octave_up_0.read(), 0.25);
        assert_eq!(restored.params().octave_up_1.read(), 0.375);
        assert_eq!(restored.params().octave_up_3.read(), 1.0);
        assert_eq!(
            restored.params().pitch_reference_0.value(),
            OperatorPitchReference::Constant60
        );
        assert_eq!(
            restored.params().pitch_reference_3.value(),
            OperatorPitchReference::Operator1
        );
        assert_eq!(
            restored.params().pitch_reference_2.value(),
            OperatorPitchReference::Center
        );
        assert_eq!(
            restored.params().coordinate_mode_1.value(),
            OperatorCoordinateMode::Xy
        );
        assert_eq!(restored.params().xy_x_1.value(), 100.0);
        assert_eq!(restored.params().xy_y_1.value(), -123.0);
        assert_eq!(restored.params().tune_pitch_1.read(), 37.5);
        assert_eq!(restored.params().tune_pitch_0.read(), -17.25);
        assert_eq!(restored.params().tune_pitch_3.read(), 64.0);
        assert_eq!(restored.params().env0_op3_carrier.read(), 0.625);
        assert_eq!(restored.params().env1_op3_modulator.read(), -0.75);
        assert_eq!(restored.params().env0_op2_modulator.read(), 1.0);
        assert_eq!(restored.params().env0_op0_carrier.read(), -1.0);
        assert_eq!(restored.params().env1_op1_carrier.read(), 1.0);
        assert_eq!(restored.params().env0_op1_tune.read(), -27.5);
        assert_eq!(restored.params().env0_op1_octave.read(), 0.375);
        assert_eq!(restored.params().env1_op3_tune.read(), 100.25);
        assert_eq!(restored.params().env0_op2_octave.read(), -0.75);
        assert_eq!(restored.params().env1_op0_octave.read(), 1.0);
        assert_eq!(restored.params().env3_attack.read(), 0.25);
        assert_eq!(restored.params().env3_op3_carrier.read(), -0.5);
        assert_eq!(restored.params().env3_op2_tune.read(), 12.0);
        assert_eq!(restored.params().route_3_to_2_octave.read(), -0.75);
        assert_eq!(restored.params().route_1_to_0_tune.read(), -128.0);
        assert_eq!(restored.params().route_1_to_0_octave.read(), -0.5);
        assert_eq!(restored.params().route_2_to_1_x.read(), 300.5);
        assert_eq!(restored.params().route_0_to_3_y.read(), -532.0);
        assert_eq!(restored.params().env2_op1_x.read(), 123.5);
        assert_eq!(restored.params().env3_op0_y.read(), -400.25);
        assert_eq!(restored.params().route_2_to_1_tune.read(), 0.0);
        assert_eq!(restored.params().env2_op1_tune.read(), 0.0);
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(3),
            3,
            DestinationId::Octave
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(0),
            1,
            DestinationId::Tune
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(0),
            1,
            DestinationId::Octave
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::X
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(0),
            3,
            DestinationId::Y
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(1),
            2,
            DestinationId::X
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Operator(1),
            2,
            DestinationId::Y
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Tune
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Operator(3),
            3,
            DestinationId::Tune
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Operator(2),
            1,
            DestinationId::Octave
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Operator(2),
            0,
            DestinationId::X
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Operator(2),
            0,
            DestinationId::Y
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(0),
            0,
            DestinationId::Carrier
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Carrier
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(0),
            1,
            DestinationId::Modulator
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(3),
            3,
            DestinationId::Carrier
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(2),
            1,
            DestinationId::X
        ));
        assert!(restored.params().assignment_flag(
            ModulationSource::Envelope(3),
            0,
            DestinationId::Y
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Envelope(2),
            1,
            DestinationId::Tune
        ));
        assert!(!restored.params().assignment_flag(
            ModulationSource::Envelope(3),
            0,
            DestinationId::Octave
        ));
    }

    fn xy_spire_params(x: f64) -> OrbitFmParams {
        let params = OrbitFmParams::default();
        params.master_volume.set_value(1.0);
        params.env0_attack.set_value(0.0);
        params.env0_decay.set_value(0.0);
        params.env0_sustain.set_value(1.0);
        params.env0_op0_carrier.set_value(1.0);
        params
            .coordinate_mode_0
            .set_value(OperatorCoordinateMode::Xy);
        params
            .pitch_reference_0
            .set_value(OperatorPitchReference::Center);
        params.xy_x_0.set_value(x);
        params.xy_y_0.set_value(0.0);
        params
    }

    fn max_second_difference(samples: &[f32]) -> f32 {
        samples
            .windows(3)
            .map(|window| (window[2] - 2.0 * window[1] + window[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn plugin_xy_spire_crossings_at_block_boundaries_are_click_free() {
        let params = xy_spire_params(-144.0);
        let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
        let mut samples = Vec::new();
        let input = [0.0_f32; 64];
        let empty = EventList::with_capacity(0);
        let mut note = EventList::with_capacity(1);
        note.push(Event::new(
            0,
            EventBody::NoteOn {
                group: 0,
                channel: 0,
                note: 69,
                velocity: 127,
            },
        ));

        for block in 0..3 {
            let output = runner.run(&params, &[&input], if block == 0 { &note } else { &empty });
            samples.extend_from_slice(&output.audio[0]);
        }
        let before = params.pitch_snapshot.read_latest().unwrap();
        assert!(
            (before.result_pitches[0][0] - 69.0).abs() < 1e-3,
            "{before:?}"
        );
        assert!(
            (before.octave_ups[0] - 11.0 / 12.0).abs() < 1e-3,
            "{before:?}"
        );

        params.xy_x_0.set_value(-146.0);
        for _ in 0..10 {
            let output = runner.run(&params, &[&input], &empty);
            samples.extend_from_slice(&output.audio[0]);
        }
        let after_outward = params.pitch_snapshot.read_latest().unwrap();
        assert!(
            (after_outward.result_pitches[0][0] - 81.0).abs() < 1e-3,
            "{after_outward:?}"
        );
        assert!(
            (after_outward.octave_ups[0] - 1.0 / 12.0).abs() < 1e-3,
            "{after_outward:?}"
        );

        params.xy_x_0.set_value(-144.0);
        for _ in 0..10 {
            let output = runner.run(&params, &[&input], &empty);
            samples.extend_from_slice(&output.audio[0]);
        }
        let after_inward = params.pitch_snapshot.read_latest().unwrap();
        assert!(
            (after_inward.result_pitches[0][0] - 69.0).abs() < 1e-3,
            "{after_inward:?}"
        );
        assert!(
            (after_inward.octave_ups[0] - 11.0 / 12.0).abs() < 1e-3,
            "{after_inward:?}"
        );
        assert!(samples.iter().all(|sample| sample.is_finite()));
        let peak = max_second_difference(&samples);
        assert!(
            peak < 0.35,
            "plugin X/Y spire crossing second-difference peak {peak}"
        );
    }

    #[test]
    fn polyphonic_xy_spire_automation_is_realtime_clean() {
        truce_test::assert_realtime_clean(|| {
            let params = xy_spire_params(-144.0);
            let mut runner = BlockRunner::<OrbitFm>::new(&params).sample_rate(48_000.0);
            let input = [0.0_f32; 64];
            let empty = EventList::with_capacity(0);
            let mut notes = EventList::with_capacity(4);
            for (offset, note) in [69u8, 72, 76, 60].into_iter().enumerate() {
                notes.push(Event::new(
                    (offset * 4) as u32,
                    EventBody::NoteOn {
                        group: 0,
                        channel: 0,
                        note,
                        velocity: 96,
                    },
                ));
            }
            let first = runner.run(&params, &[&input], &notes);
            assert!(first.audio[0].iter().all(|sample| sample.is_finite()));
            let mut nonzero = first.audio[0].iter().any(|sample| *sample != 0.0);
            for step in 0..64 {
                params
                    .xy_x_0
                    .set_value(if step % 2 == 0 { -146.0 } else { -144.0 });
                let output = runner.run(&params, &[&input], &empty);
                assert!(output.audio[0].iter().all(|sample| sample.is_finite()));
                nonzero |= output.audio[0].iter().any(|sample| *sample != 0.0);
            }
            assert!(nonzero);
        });
    }
}
