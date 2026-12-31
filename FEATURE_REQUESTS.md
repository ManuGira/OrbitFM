# FEATURE REQUESTS

## Code quality
 - When possible, use interfaces to define contracts for different components, such as operators and envelopes.
 - Use injection to provide dependencies to different components, promoting modularity and testability. Injected object in a class definition should be provided through the constructor or a factory method, using the interface type rather than a concrete implementation. This ensure that the class is not tightly coupled to specific implementations and can easily work with different implementations of the same interface.
 - Follow the single responsibility principle, ensuring that each class or component has a well-defined responsibility and does not mix unrelated concerns.
 - Prefer composition over inheritance, allowing for more flexible and reusable code structures.
 - Ensure proper encapsulation, keeping internal state and implementation details hidden from other components, exposing only necessary interfaces.
 - Write unit tests for each component to verify its behavior in isolation, ensuring that the component adheres to its defined contract and behaves correctly under different scenarios.
 - Use clear and consistent naming conventions for variables, functions, and classes to improve code readability and maintainability.
 - Document the purpose and usage of each component, including operators, envelopes, and modulation matrix entries, to facilitate understanding and collaboration.

## feature requirements
### Extensible operator kinds and modulation destinations

The instrument must be able to support additional operator kinds with their
own generators and modulatable controls. Wavetable and noise generators are
examples to inform the design, not committed features or defined signal
contracts. A future kind may have controls other than Tune, Octave, X and Y,
and may not have a meaningful pitch or spiral position.

- Keep generation, modulation routing, and carrier/modulator output paths
  separate. Define an explicit operator contract for the capabilities a kind
  actually supports; do not assume every kind has a pitch.
- Give each modulatable destination a stable identity and describe its units,
  base and assignment ranges, editor steps, supported sources, and
  destination-specific processing. Sources contribute in the destination's
  units; host-visible ranges and units match the editor. Keep host-controlled
  base values, modulation results, and final DSP values separate.
- Allow each kind's applicable destinations to participate in the existing
  matrix and assignment UI without treating two coordinate slots as a
  universal limit. Independent destinations retain their own amounts and
  assigned-zero state when inactive. Host parameters for different
  destinations must not silently reuse the same identity with different units
  or meaning.
- Bound and preallocate voice, source, route, and assignment state. Preserve
  one-sample operator feedback and keep allocation, blocking locks, and I/O
  out of audio processing.
- Before introducing an unpitched kind, define its source signal and
  carrier/modulator behavior, which destinations and references it supports,
  and how it appears in the pitch spiral. Do not invent a pitch or silently
  reinterpret unsupported connections.

These are extensibility requirements; the current instrument remains the
four-operator sine instrument described below.

### Operator modulating matrix
Each operator can modulate any operator, including itself for self-feedback.
Each source-to-operator pair has separate route amounts for each coordinate
mode, expressed in the destination's own units: Tune amounts in -128..=128
semitones, Octave amounts in -1..=1 blend units, and X and Y amounts in
-532..=532 spiral-space semitones. The destination operator's selected
coordinate mode determines which pair modulates it; the other pair keeps its
values and has no effect. An amount is applied directly to the destination
value before destination-specific processing: `route_amount` multiplied by
the source's previous-sample `modulator_signal` is added as that many
semitones (or blend units). All routes use
the source operator's previous-sample `modulator_signal`, allowing arbitrary
routing cycles with a one-sample delay. All matrices are indexed
`[source][destination]` and default to zero.

#### Control and numerical contract

- Each operator's `modulator_amplitude` is a linear host control in
  -1..=1, with a default of 0. Reject non-finite or out-of-range
  updates and keep the last valid value.
- Route and modulator-amplitude changes, including host automation, take
  effect at the next audio block boundary for active voices. They preserve
  previous-sample history; a changed route uses the source's preceding sample
  on the first sample of the new block.
- Reject a routing-matrix update atomically if any entry is non-finite or
  outside the range for its destination. Return an error, preserve the previous valid matrix, and
  continue rendering with it rather than muting audio. GUI controls remain
  bounded; engine-side validation protects other callers and invalid state.
- `tune_pitch` accepts any finite semitone value and has no fixed range. Reject
  a pitch configuration or voice pitch calculation if resolving `base_pitch`
  or calculating `result_pitch` produces a non-finite value. No global
  `result_pitch` bound is specified.
- Preserve the summed semitone value in `result_pitch`. For frequency
  conversion only, use `frequency_pitch = min(result_pitch, 123)`, then
  calculate `440 * 2^((frequency_pitch - 69) / 12)`. Limit the shared lower
  frequency to 0..=0.245 times the sample rate; the octave-up output is twice
  that frequency and remains at or below 0.49 times the sample rate. Very low
  finite pitches may underflow to 0 Hz.
- Modulator levels remain the unclamped sum of the knob and envelope
  assignments. Tune, Octave, X and Y amounts are applied in their own
  destination units, so no fixed semitone modulation bound applies
  across coordinate modes. These are modulation bounds, not a global
  `result_pitch` bound.
- Previous-sample history starts at zero independently for each voice and is
  cleared on note-on/retrigger, voice stealing, retirement, reset, and
  sample-rate reset. It is preserved through release and block boundaries.
  Route or amplitude changes do not clear it. Every route, including
  self-feedback, retains exactly one sample of delay.

### Operator frequencies
In the core of the vst, Operator frequencies are defined in Hz. But for the user, they are expressed in semitone (as for midi pitch, where 69 is 440 Hz). In this project, we use the word "pitch" to refer to the semitone value, and "frequency" to refer to the Hz value.

#### Operator Effective Frequency
- Preserve the modulated semitone sum as `result_pitch` and keep knob-only
  `base_pitch` separate. For frequency conversion use
  `frequency_pitch = min(result_pitch, 123)` and
  `freq = 440 * 2^((frequency_pitch - 69) / 12)`. The oscillator additionally
  limits the shared lower frequency to 0..=0.245 times the sample rate; the
  upper output is exactly twice that lower frequency. `base_pitch` is the
  knob-position pitch before envelope and route modulation. In Tune/Octave mode,
  `base_pitch = reference_pitch + tune_pitch` and
  `result_pitch = base_pitch + Σ(previous_modulator_signal × route_amount) +
  Σ(envelope_output × assignment_amount)` (summed per slot as `route_sum +
  envelope_sum`), with Tune route and envelope assignment amounts in semitones
  (-128..=128). In X/Y mode, map the selected reference pitch to a spiral point
  with octave blend 0. Adding knob X/Y (in X/Y units) and inverse-mapping gives
  the knob-only `base_pitch` (and knob blend); adding knob X/Y plus modulated X/Y
  (`knob_x + first_modulation`, `knob_y + second_modulation`) and inverse-mapping
  gives `result_pitch` and the effective octave blend.
  The engine accepts any finite resulting pitch.

#### Operator references
Each operator have a frequency reference `ref_pitch`. Default is midi input. User can choose to assign `ref_pitch` to either:
- Midi input
- Constant 60
- Spiral center pitch (-64 semitones)
- Another operator's knob-only `base_pitch` before assignments/modulation (the
  pitch equivalent of that operator's empty-circle marker on the spiral)

An operator reference never inherits the referenced operator's envelope or
operator-route pitch modulation; that modulation stays in the referenced
operator's own `result_pitch` and sound. Chained operator references therefore
accumulate knob offsets only (`op2 -> op1 -> op0` reads knob positions
transitively). For `Operator(0)` with reference equal to op 0's reference,
matching knob reference pitch (for example op 0 Tune knob = 0 and matching op 1
Tune knob), and op 1 to op 2 Tune route enabled, Case A (op 1 uses op 0's
reference directly) and Case B (op 1 uses `Operator(0)`) produce bit-identical
audio and `result_pitch` even when op 0 is pitch-modulated.

Cyclic references between operators' `base_pitch` values and self-references are
invalid and must be rejected.

Each operator selects either Tune/Octave or X/Y coordinates. Tune and Octave
and X and Y have separate host-controlled knob values. Switching modes recalls
the selected mode's values; it does not transfer normalized positions or
overwrite host automation. Tune/Octave and X/Y modulation assignments are
separate: each mode has its own envelope and operator amounts and assignment
flags, and switching modes recalls that mode's amounts without transferring or
erasing the other's. Only the active mode's amounts affect the sound. X/Y spans -266..=266 semitones
on each axis with X right and Y up. X and Y are Cartesian offsets in spiral
space from the selected reference: for every voice, the reference pitch (the
MIDI note, Spiral center, or another operator's knob-only `base_pitch`) is mapped to its
  spiral point with octave blend 0. Raw host X/Y targets resolve knob-only
  `base_pitch`; for sounding `result_pitch` and effective octave blend, host X/Y
  positions are smoothed per sample with a 10 ms linear ramp before adding the
  X/Y envelope and operator-route modulation sums and inverse-mapping. The
  modulation sums remain unsmoothed and sample-accurate, including the existing
  one-sample operator-route delay. X=Y=0 with zero modulation therefore starts
at the reference. For example, MIDI pitch 69 starts near (-133, 0), and X=10
moves it to (-123, 0). With Spiral center
(-64, the origin) selected, the coordinates are absolute. The reference's own
octave blend is not used. Display and DSP share the same geometry; the
spiral's filled marker shows `result_pitch` and effective blend, and its empty
circle shows knob-only `base_pitch` (and knob blend).

A reference below -64 semitones has no spiral point with blend 0, so X/Y cannot
be measured from it, for example Spiral center with a negative Tune or a
referenced operator whose knob-only pitch lies below the spiral center. Such a
static configuration is rejected atomically at pitch-config update with the
existing pitch-configuration error (the previous valid settings stay active
and the editor reports the problem; references are checked for MIDI pitches
0..=255). Because references use knob-only pitches, per-voice modulation of a
referenced operator cannot make a dependent's reference unmappable. If a
per-sample pitch resolution fails at run time (for example non-finite own
modulation input), the affected voice holds its last resolved pitches until
resolution succeeds again. No substitute reference is invented. Tune/Octave
mode accepts any finite reference. Do not clamp X/Y-derived
pitches to the displayed range or square's inscribed disk. The existing
pitch-to-frequency cap at 123 applies, and octave blend remains in 0..=1. At a
spiral seam, inverse mapping selects octave blend 0.

When entering X/Y, Constant 60 becomes Spiral center; when returning to
Tune/Octave, Spiral center becomes Constant 60. Other references are retained.
The transition is derived from host-controlled mode and reference values and
does not write back to host parameters. Spiral center can also be explicitly
selected in Tune/Octave, including for finite pitches below -64.

Modulation amounts are expressed in destination units and exposed that way as
host parameters, with matching ranges and units in the editor: Tune amounts in
-128..=128 semitones (editor steps of 0.01 semitone; host automation is
continuous), Octave amounts in -1..=1, and X and Y amounts in -532..=532
semitones. These span the full ranges of the destination controls. Each mode
has its own parameters and assignment flags. Compatibility with earlier
unreleased parameter values and saved states is not provided. Spiral center is
appended to the
existing pitch-reference enum to preserve saved enum indices; adding the
choice can still change normalized host automation mapping.

### Envelopes

The approved source contract covers four envelopes, with bounded assignments
to any of the four operators.

- There are four shared ADSR parameter sets, `env_param_0` through
  `env_param_3`, and each of the 16 voices has independent playback state for
  all four.
- Each `EnvParam` has attack, decay, sustain, and release (`A`, `D`, `S`, `R`).
  Attack, decay, and release are host-controlled durations in seconds in
  0.001..=10; sustain is in 0..1. Defaults for all four sources are A=0.005 s,
  D=0.1 s, S=0.7, R=0.1 s. The independent DSP component still accepts
  zero-duration stages, which complete immediately.
- Each operator has independent carrier and modulator amounts for each
  envelope, both in -1..=1. Each envelope advances once per voice per sample,
  regardless of the number of assignments.
- Each envelope also has separate Tune, Octave, X and Y assignment amounts for
  every operator, in the destination units above, all defaulting to zero. The
  destination operator's coordinate mode selects the Tune/Octave or X/Y pair.
  Apply the weighted
  contributions to the selected coordinate slots
  directly before resolving pitch. In
  Tune/Octave mode, clamp the final octave blend to 0..=1; in X/Y mode, derive
  the blend from the resolved spiral point. Dependent operator references
  read the source's pre-assignment knob pitch (empty-circle pitch), not the
  resulting modulated per-voice `result_pitch`. Host parameter values are never
  overwritten.
- Envelope outputs are in 0..=1 and weighted contributions add without
  clamping. A zero amount contributes nothing; GUI assignment flags can retain
  an assigned zero. Invalid updates are rejected atomically.
- Note-on starts envelope state at zero; note-off releases from its current
  level. Voice stealing and reset clear that voice's state. Envelope times
  remain time-based across sample-rate changes. Parameter and assignment
  changes take effect at the next audio block boundary without retriggering.
- Envelope 0 to operator 0 carrier defaults to 1; all other assignments and
  modulator knobs default to 0. No note means silence. Velocity scaling and
  the 5 ms fade-in after stealing are unchanged. Retire a released voice only
  after every envelope assigned to any destination finishes; if none is
  assigned, it can retire immediately.
### Operator signal
_Note: in this section, variables prepended with `this.` refer to the current operator, and variables prepended with `other.` refer to other operators that can modulate the current operator, or be modulated by it._

The oscillator output of each operator ranges from -1 to 1. We call it the
operator's `this.raw_signal` (this `this.raw_signal` is already modulated in
frequency by routed previous-sample `other.modulator_signal` values, including
self-feedback). The raw signal feeds two independent paths:
 - `carrier_level = sum(envelope_output * carrier_assignment)`
 - `modulator_level = modulator_amplitude + sum(envelope_output * modulator_assignment)`
 - `carrier_signal = raw_signal * carrier_level`
 - `modulator_signal = raw_signal * modulator_level`

The `this.modulator_amplitude` is a linear host control in -1..=1 and defaults
to 0. The `this.modulator_signal` is a signed source for the selected Tune /
Octave or X / Y coordinate routes. The host knob is not overwritten
by the per-voice envelope contributions. A negative carrier level inverts its
signal, and the carrier and modulator levels can exceed their individual
control ranges.

Each destination separately sums incoming `previous_sample(modulator_signal) *
routing_amount` contributions for its selected coordinate slots. Tune,
Octave, X and Y route amounts are separate parameters in destination units
(-128..=128 semitones, -1..=1, and -532..=532 semitones respectively); the
destination's coordinate mode selects the pair. Negative values invert a
route's polarity. For frequency conversion, use `min(result_pitch, 123)` as the pitch input,
then apply the specified pitch-to-frequency formula. Limit the shared lower
frequency to 0..=0.245 times the sample rate; the upper output is exactly twice
the lower frequency and is consequently limited to 0..=0.49 times the sample
rate.

The `this.carrier_signal` is used to produce the final output signal.

#### Sound output
Each operator can contribute to the output through its carrier assignments.
There is no separate carrier volume parameter.

`final_signal = sum(operator.carrier_signal for each operator)`

### Double oscillators

Each operator generates lower and upper sine outputs from one shared phase:
the lower output is `sin(phase)` and the upper output is `sin(2 * phase)`.
There is one phase accumulator per operator and voice; both outputs advance
from it even when the blend selects only one endpoint. Blend changes and
non-seam pitch modulation change neither phase nor routing history. When an
X/Y operator's resolved point crosses a spiral turn seam between consecutive
sounding X/Y samples so point_to_pitch switches representation between
(P, octave_up ~ 1) and (P + 12, 0) (or reverse, about a 12-semitone pitch jump
with opposite blend wrap), the shared phase is rescaled by
phase <- fract(phase * 2^turn_delta) (outward +1 turn: fract(2*phase); inward
-1 turn: 0.5*phase) before generating that sample so the sounding sine phase
continues smoothly across the lower/upper octave handoff. This rescales phase
rather than resetting it to zero, still updates frequency from result_pitch as
before, and never clears previous-sample modulator routing history. Seam
detection compares consecutive sounding X/Y samples (not mode-entry samples,
not note-on/retrigger samples, and not held pitches on resolution failure).

Host X/Y knob positions and automation use a per-sample 10 ms linear ramp for
sounding `result_pitch` and X/Y blend. The ramp affects only the host knob path:
knob-only `base_pitch` and operator references use raw host targets, while X/Y
envelope and operator-route modulation amounts remain unsmoothed. The one-sample
operator-route delay and routing history are unchanged.

Each operator has a linear host parameter `octave_up` in 0..=1, default 0.
The per-voice `octave_up` used below is the host value plus envelope and
operator contributions, clamped once to 0..=1.
Calculate
`raw_signal = (1 - octave_up) * lower + octave_up * upper`. Endpoints select
their respective sine output and intermediate values are a linear crossfade.
The same blended raw signal feeds both carrier and modulator paths.

Preserve the uncapped `result_pitch`. Convert using
`frequency_pitch = min(result_pitch, 123)` and
`frequency_hz = 440 * 2^((frequency_pitch - 69) / 12)`, then limit the shared
lower frequency to 0..=0.245 times the sample rate. The upper output remains
exactly twice the lower frequency and cannot exceed 0.49 times the sample
rate. This lower limit intentionally changes high-pitch behavior even when
`octave_up` is zero.

### Future improvements

- [ ] Evaluate smoothing changes to the `octave_up` control; the current control
  is unsmoothed.
- [X] Smooth host X/Y positions per sample with a 10 ms linear ramp for sounding
  `result_pitch` and X/Y blend. Knob-only `base_pitch` and operator references
  use raw host targets; X/Y modulation sums remain unsmoothed.
- [ ] Investigate anti-aliasing; the 0.245-times-sample-rate lower-frequency cap
  is an initial safeguard, not a complete anti-aliasing system.
- [ ] Consider a visual cue when pitch is clamped, such as a small LED that lights
  briefly. Define its trigger and timing before implementation.
- [X] Double clicking on a knob to reset it to its default value.
- [X] Hold shift while turning a knob to make finer adjustments.
- [X] Press up or down arrow keys to increment or decrement the knob value by a small step.
- [X] Support non linear mappings for the knob values
- [X] Envelope assignment shortcut on the Main tab: each envelope panel has a
  colored square that can be dragged onto an operator knob (carrier, modulator,
  tune, octave) to assign it with amount 0. Hovering the square highlights the
  compatible knobs and connects it to the knobs already assigned. Hovering an
  assigned knob shows mini-knobs for its envelope amounts (hovering one
  highlights its envelope); right-clicking a mini-knob offers "Remove
  assignation". Assigned state is stored separately from the amount, so an
  assigned amount of 0 is distinct from no assignment.
- [X] Each operator panel has a colored square with the same shortcut for
  Tune and Octave destinations, including self-routes. Assigned knobs show
  both envelope and operator mini-knobs; operator assignment flags are
  persisted separately from envelope flags and route amounts.
- [X] Provide Tune/Octave and X/Y coordinate modes for each operator, with
  separate host-controlled knob values, separate Tune/Octave and X/Y modulation
  assignments in destination units, reference-relative spiral mapping, and deterministic Constant
  60/Spiral center transitions.
  

### Dataflow Diagram
Create a dataflow diagram illustrating how the oscillator outputs, envelopes, and modulation matrix interact to produce the final operator amplitudes and frequencies.

### Live visualization

Show one point for each operator of the most recently started voice, including
while it is in release. Keep its last pitch displayed after the voice ends
until a newer note starts. The plotted pitch is the voice's current,
un-clamped `result_pitch`, including pitch modulation; it is not the host base
pitch or the frequency-conversion pitch. The editor receives bounded,
read-only snapshots through an explicit control interface and never reads or
mutates DSP voice state. The display refreshes without mouse interaction as
MIDI and pitch modulation change the snapshot.

Each spiral turn represents 12 semitones. Use the fixed displayed pitch range
-64..=190 semitones. Pitches outside this range retain their actual DSP value
and are shown with a clear below-range or above-range indicator rather than
being clamped into the spiral. Non-finite values must not produce invalid UI
geometry.

The coordinates follow the example below: X increases right, Y increases up,
and the selected voice's effective `octave_up` adds a radial offset of up to one spiral turn without changing
the angle. At 0.5 the point lies halfway between turns. This display offset
does not change DSP pitch or oscillator frequency; the same effective blend
also controls the oscillator's audible crossfade. Retain the last effective
blend with the last pitch after the voice ends.

Here is some javascript code as an example:
```javascript
var TURN = 12; // 1 spire turn is 12 semitones (1 octave)
var PITCH_MIN = -64; // displayed pitch at the spiral center
var PITCH_MAX = 190; // displayed pitch at the outer end
var RADIUS_MAX = PITCH_MAX - PITCH_MIN + TURN; // includes octave_up's maximum display offset
var RAD_PER_PITCH = 2 * Math.PI / TURN;

/*
Spaces:
	spiral space: origin at the spiral center, x right, y up;
	pitch space: 1d position along the spiral, ranging from PITCH_MIN to PITCH_MAX
*/

// pitch space -> spiral space: [dx, dy]. The radius grows with the pitch from PITCH_MIN.
function pitch2Spiral(result_pitch, octave_up)
{
	if (result_pitch < PITCH_MIN || result_pitch > PITCH_MAX)
		return null; // display an off-scale indicator; never clamp result_pitch
	var rad = Math.PI/2 - result_pitch * RAD_PER_PITCH;
	var radius = result_pitch - PITCH_MIN + octave_up * TURN;
	return [radius * Math.cos(rad), radius * Math.sin(rad)];
}
```
