# OrbitFM

OrbitFM is the foundation for a polyphonic FM synthesizer plugin written in
Rust with the Truce audio plugin framework. The initial milestone is a small
MIDI instrument that generates a sine wave, exposes a smoothed master-volume
control, and provides an egui editor.

The Truce scaffold enables CLAP, VST3, and standalone development by default.
The plugin currently plays one MIDI note at a time; polyphony, FM operators,
envelopes, LFOs, and modulation are intentionally deferred.

## Technologies

- Rust and Cargo
- Truce 6.3 for plugin integration, parameter synchronization, state, and
  CLAP/VST3/standalone formats
- egui through `truce-egui` for the plugin editor

See [ARCHITECTURE.md](./ARCHITECTURE.md) for the planned system boundaries and
[DEVELOPMENT.md](./DEVELOPMENT.md) for setup and build commands.
