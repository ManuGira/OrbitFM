# Architecture

## Current foundation

- `plugin/` owns the Truce plugin implementation and its 205 flat host
  parameters. `src/plugin/bindings.rs` maps source/destination identities to
  host parameters and supplies the same mapping to block-boundary DSP readers
  and editor controls.
- `engine/` owns the fixed-capacity voice pool, MIDI note handling, per-voice
  envelopes, pitches, and generator state. Audio processing uses preallocated
  state; the callback does not access GUI assignment flags.
- `dsp/` contains independent DSP components. `SineOscillator` in
  `src/dsp/oscillator.rs` remains the unchanged shared-phase, double-output
  sine oscillator: its lower and upper outputs use one phase at the base and
  twice the base frequency.
- `src/dsp/generator.rs` defines the bounded `Generator` enum stored inline in
  `Voice.generators`. Static `match` dispatch keeps the audio path free of
  `Box<dyn ...>` and per-sample heap allocation. `OperatorGenerator` defines
  the common signal/reset contract; `PitchedOperatorGenerator` is an opt-in
  pitch capability. Release builds contain the Sine kind; Pulse exists only
  under `cfg(test)`.
- `DestinationId` and `DestinationMetadata` in
  `src/dsp/destination.rs` give destinations stable typed identities and
  metadata for labels, units, amount ranges and editor steps, optional base
  controls, `supports_envelope`/`supports_operator`, mode applicability,
  destination processing, and validation names. Production identities keep
  discriminants `Carrier = 0` through
  `Y = 5`; append rather than reorder. `HOST_DESTINATIONS` always lists the six
  host-backed destinations.
- `OperatorKind` in `src/dsp/operator_kind.rs` declares a kind's active
  `destinations(mode)`, `pitch_destinations(mode)`, and
  `matrix_destinations(mode)`. The visible four-operator matrix remains
  Sine-specific and retains its current columns and 96 amount controls.
- `gui/` owns the egui editor. It accesses host parameters through Truce's
  editor context and does not access engine or oscillator state. Its `widgets/`
  folder contains reusable, project-independent Truce/egui controls; OrbitFM
  panels and parameter bindings stay outside it. `src/lib.rs` connects modules
  to Truce's plugin export and validation macros.

## Routing, parameters, and state

`OperatorRoutingMatrix` stores amounts as
`[destination operator][DestinationId][source operator]`; its typed accessors
are `amount(source, operator, destination)` and
`set_amount(source, operator, destination, amount)`. `EnvelopeConfig` stores
assignments as `[operator][DestinationId][envelope]` and uses
`amount(envelope, operator, destination)` /
`set_amount(envelope, operator, destination, amount)`. Both use the shared
sequential `weighted_sum` fold.

For each active destination, operator routes read the previous sample's
`modulator_signal`. Route and envelope contributions retain the separate
`route_sum + envelope_sum` grouping. The Sine kind sums only its destinations
for the selected mode; inactive-mode amounts remain stored but are not summed.
Envelope retirement still checks all supported destinations. Carrier and
Modulator use envelope sums and their existing signal stages; generation,
routing, and output mixing remain separate.

Truce owns host automation synchronization and parameter-state serialization.
`#[param]` declarations remain explicit and flat because Truce 6.3 derives
parameter IDs from field identifiers and `#[nested]` changes parameter ID
membership. The binding layer reads each host `FloatParam` once per parameter
per sub-block; modulation values do not overwrite host base values.

`AssignmentFlags` is one inline packed GUI-state store persisted as
`assignment_flags`. It has 192 bits in release builds and replaces the previous
three `u64` masks. The manual `StateField` codec stores a `u32` word count and
little-endian words. Flags preserve assigned-zero editor state and are never
read by DSP. The pre-release key change does not migrate old flag keys; old
assigned-zero marks load unassigned, while nonzero amounts still appear
assigned. Host parameter IDs, values, automation, and parameter-state
round-tripping remain preserved.

## Runtime and interface boundaries

Truce resets runtime DSP state when the audio configuration changes. A
block-boundary pitch or octave update changes frequency or blend without
restarting phase or clearing one-sample routing history. Each operator route,
including self-feedback, uses exactly one sample of delay, permitting
arbitrary cycles without recursive or order-dependent evaluation.

The egui editor accesses host parameters through Truce's editor context and
does not access engine or oscillator state. Assignment flags are GUI-only;
explicit parameter bindings and the existing audio-to-GUI pitch snapshot
provide the control and visualization boundaries.

The current four-operator sine instrument is the implemented sound. The
test-only Pulse generator and PulseWidth destination verify the extension
boundary but do not add a user-facing kind, host parameter, or editor control.
Future kinds and controls require an agreed signal/control contract before
implementation; see [ROADMAP.md](./ROADMAP.md) and
[FEATURE_REQUESTS.md](./FEATURE_REQUESTS.md).
