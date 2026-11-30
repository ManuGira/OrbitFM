# OrbitFM

OrbitFM is the foundation for a polyphonic FM synthesizer plugin written in
Rust with the Truce audio plugin framework. The initial milestone is a small
MIDI instrument that generates a sine wave, exposes a smoothed master-volume
control, and provides an egui editor.

The Truce scaffold enables CLAP, VST3, and standalone development by default.
The plugin has a polyphonic engine with FM operators, envelopes, and modulation.

## Technologies

- Rust and Cargo
- Truce 6.3 for plugin integration, parameter synchronization, state, and
  CLAP/VST3/standalone formats
- egui through `truce-egui` for the plugin editor

## Editor layout

The Main tab shows operators, envelopes, and the pitch spiral in three columns,
with master volume below. Each operator panel contains Tune,
Octave, and Mod controls. The Matrix tab shows the modulation matrix: rows are
sources and each operator has frequency, carrier, and modulator columns.
Operators route to frequency; envelopes independently modulate carrier
(-1..=1) and modulator (-64..=64 semitones) levels. Other cells are empty.
Envelope 0 feeds operator 0's carrier by default; MIDI notes trigger sound.
Each tab scrolls horizontally and
vertically when the window is too small to show all controls.

Knobs can be dragged vertically; hold Shift for finer adjustment.
Double-click to reset a knob. Click or drag it to focus it, then use the up and
down arrow keys to move to the next value. Focus remains on the knob during
arrow adjustments; clicking another control or using Tab moves focus. Main-tab
knobs use 270-degree tracks; matrix knobs use overlapping 720-degree tracks.
Matrix, unit-range, and pitch controls use 0.01 steps. Envelope time controls
use 361 piecewise-linear values from 1 ms to 10 seconds, with 90 steps per
decade. Host automation remains continuous.

LFO parameters and routes have been removed; existing host states using them
will no longer reproduce those sounds.

The host ranges for Tune and Mod are -64..=64 semitones, and envelope times
are 0.001..=10 seconds. These ranges differ from earlier versions and may alter
the playback of existing host automation.

## Install VST3 for the current Windows user

From the project directory in a Visual Studio developer shell, build and install
the VST3 bundle without administrator permissions:

```powershell
# Build and install OrbitFM for the current user.
cargo truce install --vst3 --user
```

The bundle is installed at
`%LOCALAPPDATA%\Programs\Common\VST3\OrbitFM.vst3`. In Ableton Live, enable the
VST3 custom folder and set its path to that bundle (or its parent
`%LOCALAPPDATA%\Programs\Common\VST3`), then rescan or restart Live. On this
machine the bundle path is
`C:\Users\Emmanuel\AppData\Local\Programs\Common\VST3\OrbitFM.vst3`.

Do not copy the raw DLL from `target\release`: the host needs the `.vst3`
bundle. If you need to copy it manually, use the whole
`target\bundles\OrbitFM.vst3` folder.

See [ARCHITECTURE.md](./ARCHITECTURE.md) for the planned system boundaries and
[DEVELOPMENT.md](./DEVELOPMENT.md) for setup and build commands.
