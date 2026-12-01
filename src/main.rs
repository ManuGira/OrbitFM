//! Entry point for standalone mode - run the plugin as a regular
//! desktop app via `cargo truce run`, no DAW needed. Only compiled
//! when the `standalone` feature is enabled (see `[[bin]]` in
//! Cargo.toml).
//!
//! Safe to delete this file (and the `standalone` feature + bin
//! entry in Cargo.toml) if you don't want a standalone build.

use orbit_fm::Plugin;

fn main() {
    #[cfg(all(debug_assertions, feature = "debug-sequencer"))]
    orbit_fm::enable_standalone_debug_sequencer();

    // `run::<Plugin>()` parses argv + `TRUCE_STANDALONE_*` env vars
    // and dispatches. To pin launch defaults (e.g. mic on at start
    // for an effect demo) call `run_with::<Plugin>(Defaults { … })`
    // - argv / env still take precedence over the values you pass.
    truce_standalone::run::<Plugin>();
}

#[cfg(all(test, debug_assertions, feature = "debug-sequencer"))]
mod tests {
    use std::sync::atomic::Ordering;
    use truce::prelude::{EventList, PluginExport};
    use truce_test::BlockRunner;

    #[test]
    fn standalone_option_enables_the_initial_checkbox() {
        let before = orbit_fm::Plugin::create();
        assert!(
            !before
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );

        orbit_fm::enable_standalone_debug_sequencer();
        let plugin = orbit_fm::Plugin::create();
        assert!(
            plugin
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );
        let mut runner = BlockRunner::<orbit_fm::OrbitFm>::new(plugin.params());
        let input = [0.0; 128];
        let output = runner.run(plugin.params(), &[&input], &EventList::with_capacity(0));
        assert!(output.audio[0].iter().any(|sample| *sample != 0.0));
        plugin
            .params()
            .debug_sequencer_enabled
            .store(false, Ordering::Relaxed);
        assert!(
            !plugin
                .params()
                .debug_sequencer_enabled
                .load(Ordering::Relaxed)
        );
    }
}
