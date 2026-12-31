# OrbitFM

OrbitFM is the foundation for a polyphonic FM synthesizer plugin written in
Rust with the Truce audio plugin framework. The initial milestone is a small
MIDI instrument that generates a sine wave, exposes a smoothed master-volume
control, and provides an egui editor.

The Truce scaffold enables CLAP, VST3, and standalone development by default.
The plugin has a polyphonic engine with FM operators, envelopes, and modulation.

The current operator is a sine generator; Tune / Octave and X / Y are
coordinate modes, not different operator kinds. The architecture foundation for
additional kinds is now in place through typed destination identities and
metadata plus a bounded operator generator boundary. This does not change the
current four-operator sine sound or add a new kind; see
[ROADMAP.md](./ROADMAP.md).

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
The coordinate columns change to X and Y in X / Y mode. Tune / Octave and
X / Y keep separate envelope and operator assignments (flags and amounts); the
destination operator's mode selects which pair is shown and applies. Main-tab
colored squares provide assignment shortcuts.
Envelope 0 feeds operator 0's carrier by default; MIDI notes trigger sound.
Each tab scrolls horizontally and
vertically when the window is too small to show all controls.

Knobs can be dragged vertically; hold Shift for finer adjustment.
Double-click to reset a knob. Click or drag it to focus it, then use Up/Down
arrow keys to move by one value step, or Right/Left arrows to jump ten steps
up/down (equivalent to ten Up/Down presses). Focus remains on the knob for all
arrow-key adjustments; only clicking another control or using Tab (or Shift+Tab)
moves focus. Main-tab knobs use 270-degree tracks (-135 to 135 degrees); matrix
and assignment mini-knobs use
300-degree tracks (-150 to 150 degrees). Pitch knobs on the Main tab and Tune
amount knobs in Tune/Octave mode draw a concentric fractional-semitone sub-arc
and show two decimal places; operator-panel coordinate knobs can also show a
preview arc and needle for the live modulated position. Unit-range, pitch, and
Octave amount controls use 0.01 steps; Tune amounts (-128..=128 semitones) also
use 0.01-semitone steps, and X / Y amounts (-532..=532 semitones) use 0.1 steps.
Envelope time controls use 361 piecewise-linear values from 1 ms to 10 seconds,
with 90 steps per decade. Host automation remains continuous.

The Tune and Octave controls retain their existing ranges (-64..=64 semitones
and 0..=1). X and Y each range from -266 to 266 semitones. Each mode keeps its
own host-controlled knob values; switching modes recalls them without
transferring normalized positions or overwriting automation.

Route and envelope assignment amounts are applied directly in destination
units, and the host parameters show the same ranges and units as the editor:
Tune amounts are -128..=128 semitones, Octave amounts -1..=1, and X and Y
amounts -532..=532 semitones. In Tune / Octave mode a destination's knob-only
`base_pitch` is `reference_pitch + tune_pitch` (the pitch of its empty circle
on the spiral), and its modulated `result_pitch` (filled marker and oscillator
pitch) is `base_pitch + Σ(previous_modulator_signal × route_amount) +
Σ(envelope_output × assignment_amount)`. Each mode has its own parameters, so
switching modes never changes or erases the other mode's amounts. Compatibility
with earlier unreleased parameter values and saved states is not provided.
Spiral center was appended to the pitch-reference choices, so old states keep
their enum index while normalized host automation values may map differently
after the enum grows.
The Mod control and
envelope-to-Mod ranges remain -1..=1, and envelope times are 0.001..=10
seconds.

Pitch references include MIDI note, Constant 60, Spiral center (-64), and
another operator. Referencing another operator uses that operator's knob-only
`base_pitch` (its empty-circle pitch before envelope and route modulation),
not its modulated `result_pitch`. Switching to X / Y changes Constant 60 to Spiral center;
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
