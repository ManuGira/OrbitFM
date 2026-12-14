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
with master volume below. Each operator panel selects Tune / Octave or X / Y
coordinates and contains those two coordinate knobs plus a Mod control. The
Matrix tab shows the modulation matrix: rows are
sources and each operator has carrier, modulator, Tune, and Octave columns.
The coordinate columns change to X and Y in X / Y mode. The same Tune/X and
Octave/Y operator and envelope assignments apply in either mode; Main-tab
colored squares provide assignment shortcuts.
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

The Tune and Octave controls retain their existing ranges (-64..=64 semitones
and 0..=1). X and Y each range from -266 to 266 semitones. Each mode keeps its
own host-controlled knob values; switching modes recalls them without
transferring normalized positions or overwriting automation. Tune/X and
Octave/Y share envelope and operator modulation assignments, which scale by
the active knob's full span. This intentionally changes the sound and
interpretation of legacy Tune route and envelope-Tune automation values.
Existing Tune and Octave parameter identifiers are retained, and old states
remain loadable but are not migrated to preserve their former sound. Spiral
center was appended to the pitch-reference choices, so old states keep their
enum index while normalized host automation values may map differently after
the enum grows.
The Mod control and
envelope-to-Mod ranges remain -1..=1, and envelope times are 0.001..=10
seconds.

Pitch references include MIDI note, Constant 60, Spiral center (-64), and
another operator. Switching to X / Y changes Constant 60 to Spiral center;
switching back changes Spiral center to Constant 60. Other references are
retained, and Spiral center can also be explicitly selected in Tune / Octave
mode.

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
