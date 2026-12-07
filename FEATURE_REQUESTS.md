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
### Operator modulating matrix
Each operator can modulate any operator, including itself for self-feedback.
Each source-to-operator pair has independent Tune (-64..=64 semitones) and
Octave (-1..=1) amounts. All routes use the source operator's previous-sample
`modulator_signal`, allowing arbitrary routing cycles with a one-sample delay.
Both matrices are indexed `[source][destination]` and default to zero.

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
- Two modulator assignments in -1..=1 plus the knob in -1..=1 yield an
  unclamped modulator level in -3..=3. Four Tune routes can sum to
  modulation in -768..=768 semitones.
  These are modulation bounds, not a global `result_pitch` bound.
- Previous-sample history starts at zero independently for each voice and is
  cleared on note-on/retrigger, voice stealing, retirement, reset, and
  sample-rate reset. It is preserved through release and block boundaries.
  Route or amplitude changes do not clear it. Every route, including
  self-feedback, retains exactly one sample of delay.

### Operator frequencies
In the core of the vst, Operator frequencies are defined in Hz. But for the user, they are expressed in semitone (as for midi pitch, where 69 is 440 Hz). In this project, we use the word "pitch" to refer to the semitone value, and "frequency" to refer to the Hz value.

#### Operator Effective Frequency
- Preserve the semitone sum as `result_pitch`. For frequency conversion use
  `frequency_pitch = min(result_pitch, 123)` and
  `freq = 440 * 2^((frequency_pitch - 69) / 12)`. The oscillator additionally
  limits the shared lower frequency to 0..=0.245 times the sample rate; the
  upper output is exactly twice that lower frequency. The effective frequency
  is therefore calculated as follows:
 - `result_pitch=base_pitch`
   - `base_pitch=ref_pitch+effective_tune`
     - `ref_pitch` is the reference pitch of the operator (see Operator references)
     - `effective_tune` is host tuning plus the signed envelope Tune
       contributions and previous-sample operator signals weighted by Tune routes.
       The engine accepts any finite host tuning.

#### Operator references
Each operator have a frequency reference `ref_pitch`. Default is midi input. User can choose to assign `ref_pitch` to either:
- Midi input
- Constant 60
- Another operator's `base_pitch`

Cyclic references between operators' `base_pitch` values are invalid and must
be rejected.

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
- Each envelope also has independent tune amounts in -64..=64 semitones and
  octave-blend amounts in -1..=1 for every operator. All new amounts default
  to zero. Add the weighted tune contributions to the host tune before
  resolving base pitch, so dependent operator references follow them. Add
  weighted octave contributions to the host octave blend and clamp the final
  blend to 0..=1. Host parameter values are never overwritten.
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
to 0. The `this.modulator_signal` is a signed source for Tune and Octave
routes. The host knob is not overwritten
by the per-voice envelope contributions. A negative carrier level inverts its
signal, and the carrier and modulator levels can exceed their individual
control ranges.

Each destination separately sums incoming `previous_sample(modulator_signal) *
routing_amount` contributions for Tune and Octave. Negative values invert a
route's polarity. Tune is added before resolving base-pitch references; Octave
is added to the blend before its final clamp. For frequency conversion, use `min(result_pitch, 123)` as the pitch input,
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
pitch modulation change neither phase nor routing history.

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
- [ ] Have 3 different coordinates systems to interact with the Orbit spiral:
  - [ ] (tune_pitch, octave_up): the pitch and octave offset of the operator
  - [ ] (x, y): the Cartesian coordinates of the operator on the spiral, derived from its pitch and octave offset
  - [ ] (radius, angle): the polar coordinates of the operator on the spiral, where `radius` corresponds to the distance from the center and `angle` corresponds to the angular position around the spiral
  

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