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
    fn plugin_state_round_trips() {
        truce_test::assert_state_round_trip::<Plugin>();
    }
}
