# FEATURE REQUESTS

## Code quality
 - When possible, use interfaces to define contracts for different components, such as operators, envelopes, and LFOs.
 - Use injection to provide dependencies to different components, promoting modularity and testability. Injected object in a class definition should be provided through the constructor or a factory method, using the interface type rather than a concrete implementation. This ensure that the class is not tightly coupled to specific implementations and can easily work with different implementations of the same interface.
 - Follow the single responsibility principle, ensuring that each class or component has a well-defined responsibility and does not mix unrelated concerns.
 - Prefer composition over inheritance, allowing for more flexible and reusable code structures.
 - Ensure proper encapsulation, keeping internal state and implementation details hidden from other components, exposing only necessary interfaces.
 - Write unit tests for each component to verify its behavior in isolation, ensuring that the component adheres to its defined contract and behaves correctly under different scenarios.
 - Use clear and consistent naming conventions for variables, functions, and classes to improve code readability and maintainability.
 - Document the purpose and usage of each component, including operators, envelopes, LFOs, and modulation matrix entries, to facilitate understanding and collaboration.

## feature requirements
### Operator modulating matrix
Each operator can modulate any operator, including itself for self-feedback.
The routing matrix is made of finite float numbers in range -1..=1. All routes
use the source operator's previous-sample `modulator_signal`, allowing
arbitrary routing cycles with a one-sample delay. The matrix is indexed
`[source][destination]`, and every amount defaults to zero.

#### Control and numerical contract

- Each operator's `modulator_amplitude` is a linear host control in
  -64..=64 semitones, with a default of 0. Reject non-finite or out-of-range
  updates and keep the last valid value.
- Route and modulator-amplitude changes, including host automation, take
  effect at the next audio block boundary for active voices. They preserve
  previous-sample history; a changed route uses the source's preceding sample
  on the first sample of the new block.
- Reject a routing-matrix update atomically if any entry is non-finite or
  outside -1..=1. Return an error, preserve the previous valid matrix, and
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
- With the four envelope/LFO assignment weights in -1..=1 and their source
  outputs in 0..=1, the shaping sum is in -4..=4. `base_signal` can therefore
  exceed unit magnitude; with `modulator_amplitude` in -64..=64,
  `modulator_signal` can reach -256..=256 semitones. Four signed routes can
  sum to pitch modulation in -1024..=1024 semitones. These are modulation
  bounds, not a global `result_pitch` bound.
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
 - `result_pitch=base_pitch+sum(previous_sample(other.modulator_signal) * routing_amount)`
   - `base_pitch=ref_pitch+tune_pitch`
     - `ref_pitch` is the reference pitch of the operator (see Operator references)
     - `tune_pitch` is the finite semitone tuning pitch applied to the operator; it has no fixed numeric range.
   - Each `other.modulator_signal` is the pitch modulation from one operator. Each previous-sample signal is multiplied by its route amount from the modulation matrix before the contributions are summed.

#### Operator references
Each operator have a frequency reference `ref_pitch`. Default is midi input. User can choose to assign `ref_pitch` to either:
- Midi input
- Constant 60
- Another operator's `base_pitch`

Cyclic references between operators' `base_pitch` values are invalid and must
be rejected.

### Envelopes and LFOs

The approved source contracts cover two envelopes and two LFOs, with bounded
assignments from either source type to any of the four operators.

- There are two shared ADSR parameter sets, `env_param_0` and `env_param_1`,
  and each of the 16 voices has independent playback state for both.
- Each `EnvParam` has attack, decay, sustain, and release (`A`, `D`, `S`, `R`).
  Attack, decay, and release are host-controlled durations in seconds in
  0.001..=10; sustain is in 0..1. Defaults for both sources are A=0.005 s,
  D=0.1 s, S=0.7, R=0.1 s. The independent DSP component still accepts
  zero-duration stages, which complete immediately.
- Each operator has a float assignment weight for each envelope source, in
  -1..=1. Each envelope can feed multiple operators, but is advanced only once
  per voice per sample. ADSR values and assignment weights are shared host
  parameters. A source contributes its output multiplied by its weight; a zero
  weight means unassigned.
- Envelope outputs are in 0..1. Weighted envelope outputs add without
  clamping. An operator with both envelope weights at zero has zero envelope
  amplitude. Assignment weights are bounded to -1..=1.
- Note-on starts envelope state at zero; note-off releases from its current
  level. Voice stealing and reset clear that voice's state. Envelope times
  remain time-based across sample-rate changes. Parameter and assignment
  changes take effect at the next audio block boundary without retriggering.
- No envelopes are assigned by default, so the default instrument is silent
  until an envelope or LFO is assigned. Operator 0 remains the sole audible
  carrier by default, other carrier levels are zero, and velocity scaling is
  unchanged. Keep the separate 5 ms fade-in after voice stealing. Retire a
  released voice only after every assigned envelope tail has finished; if no
  envelope is assigned, a released voice can retire immediately.
- LFO sources, controls, and assignment behavior are not specified by this
  envelope contract; the separate approved LFO source contract below defines
  their output, controls, and lifecycle.

#### LFO source contract

- There are two independent sine LFOs. Each has a shared host-controlled rate
  in 0.01..20 Hz (default 1 Hz) and depth in 0..1 (default 0).
- Each source returns an output in the unipolar range
  `1 - depth * (1 - cos(phase)) / 2`, bounded by `1-depth..=1`; depth zero
  returns 1.0.
- Each voice owns independent phase state for both sources. A source advances
  once per sample and can be reused by multiple destinations without
  destination-driven state advancement. Note-on/retrigger resets phase to
  zero; note-off does not stop phase progression. Voice stealing and engine
  reset clear phase. Changing the sample rate while retaining source state
  preserves phase and updates the per-sample phase increment. Rate/depth
  changes take effect at the next block boundary without resetting phase.
- Each operator has a float assignment weight for each LFO source, in -1..=1.
  Each LFO can feed multiple operators and is advanced once per voice per sample.
  A source contributes its output multiplied by its weight; a zero weight means
  unassigned.
- The final amplitude source is the sum of weighted envelope outputs and
  weighted LFO outputs. The sum is not clamped. An unassigned source
  contributes zero; an assigned depth-zero LFO contributes 1.0 times its
  weight.
- Source parameters and assignments are shared host parameters. Changes apply
  at the next audio block boundary without resetting envelope or LFO state.
  Defaults have zero envelope and LFO weights. Assignment controls are float
  knobs in the GUI, bounded to -1..=1.

### Operator signal
_Note: in this section, variables prepended with `this.` refer to the current operator, and variables prepended with `other.` refer to other operators that can modulate the current operator, or be modulated by it._

The oscillator output of each operator ranges from -1 to 1. We call it the
operator's `this.raw_signal` (this `this.raw_signal` is already modulated in
frequency by routed previous-sample `other.modulator_signal` values, including
self-feedback). Each source output is multiplied by its assignment weight before
being added. An unassigned source contributes zero:
 - `this.base_signal=this.raw_signal*(envelope_amplitude+lfo_amplitude)`
 - `envelope_amplitude = sum(envelope_output * assignment_weight)`
 - `lfo_amplitude = sum(lfo_output * assignment_weight)`

The `this.base_signal` is then used to create 2 other signals:
 - `this.modulator_signal=this.base_signal*this.modulator_amplitude`
 - `this.carrier_signal=this.base_signal*this.carrier_amplitude`

The `this.modulator_amplitude` is a linear host control in -64..=64 semitones
and defaults to 0. The `this.modulator_signal` is interpreted in semitones and
is used to modulate another operator's pitch. For example, when
`modulator_amplitude` is 6 and `base_signal` is in -1..=1,
`modulator_signal` is in -6..=6 semitones. Since the weighted envelope/LFO
shaping sum is not clamped, `base_signal` may exceed unit magnitude and the
modulator signal may exceed that example range.

Each destination sums its incoming `previous_sample(modulator_signal) *
routing_amount` contributions. Route amounts are finite values in -1..=1;
negative values invert a route's polarity. Keep the sum in semitones when
calculating `result_pitch`. For frequency conversion, use `min(result_pitch, 123)` as the pitch input,
then apply the specified pitch-to-frequency formula. Limit the shared lower
frequency to 0..=0.245 times the sample rate; the upper output is exactly twice
the lower frequency and is consequently limited to 0..=0.49 times the sample
rate.

The `this.carrier_signal` is used to produce the final output signal. The `this.carrier_amplitude` is a float in range 0 to 1.

#### Sound output
Each operators can contribute to the vst output. Each operators must have a volume control the user can adjust to set the level of that operator in the final mix. This volume control is called `carrier_amplitude`.

`final_signal = sum(operator.carrier_signal for each operator)`

### Double oscillators

Each operator generates lower and upper sine outputs from one shared phase:
the lower output is `sin(phase)` and the upper output is `sin(2 * phase)`.
There is one phase accumulator per operator and voice; both outputs advance
from it even when the blend selects only one endpoint. Blend changes and
pitch modulation change neither phase nor routing history.

Each operator has a linear host parameter `octave_up` in 0..=1, default 0.
Before envelope/LFO shaping, calculate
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
- [ ] Have 3 different coordinates systems to interact with the Orbit spiral:
  - [ ] (tune_pitch, octave_up): the pitch and octave offset of the operator
  - [ ] (x, y): the Cartesian coordinates of the operator on the spiral, derived from its pitch and octave offset
  - [ ] (radius, angle): the polar coordinates of the operator on the spiral, where `radius` corresponds to the distance from the center and `angle` corresponds to the angular position around the spiral
  

### Dataflow Diagram
Create a dataflow diagram illustrating how the oscillator outputs, envelopes, LFO, and modulation matrix interact to produce the final operator amplitudes and frequencies.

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
and `octave_up` adds a radial offset of up to one spiral turn without changing
the angle. At 0.5 the point lies halfway between turns. This display offset
does not change DSP pitch, oscillator frequency, or sound.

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