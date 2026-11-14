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
    fn full_voice_pool_processes_without_nonfinite_audio() {
        let result = truce_test::assert_realtime_clean(|| {
            driver!(Plugin)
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
    fn plugin_state_round_trips() {
        truce_test::assert_state_round_trip::<Plugin>();
    }
}
