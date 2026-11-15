use std::sync::Arc;

use truce::prelude::Sample;

mod dsp;
mod engine;
mod gui;
mod plugin;

pub use plugin::{OrbitFm, OrbitFmParams};

truce::plugin! {
    logic: OrbitFm,
    params: OrbitFmParams,
}

truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Plugin;
    use super::plugin::{OrbitFm, OrbitFmParams, OrbitFmParamsParamId as P};
    use truce::prelude::{Event, EventBody, EventList};
    use truce_test::BlockRunner;
    use truce_test::{InputSource, assertions, driver};

    #[test]
    fn plugin_metadata_is_valid() {
        truce_test::assert_valid_info::<Plugin>();
    }

    #[test]
    fn plugin_has_editor() {
        truce_test::assert_has_editor::<Plugin>();
    }

    #[test]
    fn midi_note_renders_finite_audio() {
        let result = driver!(Plugin)
            .set_param(P::Env0Op0, 1.0)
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
                    .set_param(P::Env0Op0, 1.0)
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
        params.env0_op0.set_value(1.0);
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
                .set_param(P::Env0Op0, 1.0)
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
        let assigned_params = OrbitFmParams::default();
        assigned_params.env0_op0.set_value(1.0);
        let slow_params = OrbitFmParams::default();
        slow_params.env0_attack.set_value(1.0);
        slow_params.env0_op0.set_value(1.0);

        assert_eq!(peak_of_first_blocks(&unassigned_params), 0.0);
        assert!(peak_of_first_blocks(&assigned_params) > 0.4);
        // About 46 ms in, a 1 s assigned attack is still near zero.
        assert!(peak_of_first_blocks(&slow_params) < 0.1);
    }

    #[test]
    fn host_lfo_assignment_shapes_the_operator_at_the_block_boundary() {
        fn render(params: &OrbitFmParams) -> Vec<f32> {
            let mut runner = BlockRunner::<OrbitFm>::new(params);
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
            let input = vec![0.0; 1_024];
            runner.run(params, &[&input], &events).audio[0].clone()
        }

        let unassigned = OrbitFmParams::default();
        let assigned = OrbitFmParams::default();
        assigned.lfo0_rate.set_value(20.0);
        assigned.lfo0_depth.set_value(1.0);
        assigned.lfo0_op0.set_value(0.5);

        let unassigned_output = render(&unassigned);
        let assigned_output = render(&assigned);
        assert_eq!(unassigned_output.len(), assigned_output.len());
        assert!(
            unassigned_output
                .iter()
                .zip(assigned_output)
                .any(|(unmodulated, modulated)| (unmodulated - modulated).abs() > 0.01)
        );
    }

    #[test]
    fn combined_amplitude_path_is_scaled_once_by_master_volume() {
        fn render(master_volume: f64) -> Vec<f32> {
            let params = OrbitFmParams::default();
            params.master_volume.set_value(master_volume);
            params.env0_attack.set_value(0.0);
            params.env0_decay.set_value(0.0);
            params.env0_sustain.set_value(1.0);
            params.env0_op0.set_value(1.0);
            params.lfo0_rate.set_value(2.0);
            params.lfo0_depth.set_value(0.8);
            params.lfo0_op0.set_value(1.0);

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
}
