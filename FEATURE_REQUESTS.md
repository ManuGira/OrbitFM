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
The routing matrix is made of float numbers in range 0-1. All routes use the
source operator's previous-sample `modulator_signal`, allowing arbitrary
routing cycles with a one-sample delay.

### Operator frequencies
In the core of the vst, Operator frequencies are defined in Hz. But for the user, they are expressed in semitone (as for midi pitch, where 69 is 440 Hz). In this project, we use the word "pitch" to refer to the semitone value, and "frequency" to refer to the Hz value.

#### Operator Effective Frequency
- The effective frequency of an operator is `freq=440*2^((result_pitch-69)/12)` where
 - `result_pitch=base_pitch+sum(previous_sample(other.modulator_signal) * routing_amount)`
   - `base_pitch=ref_pitch+tune_pitch`
     - `ref_pitch` is the reference pitch of the operator (see Operator references)
     - `tune_pitch` is the tuning pitch applied to the operator. Typically in range -64 to 64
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
  Attack, decay, and release are linear durations in seconds in 0..10;
  sustain is in 0..1. Defaults for both sources are A=0.005 s, D=0.1 s,
  S=0.7, R=0.1 s. Zero-duration stages complete immediately.
- Each of the four operators can use either, both, or neither envelope. An
  envelope can feed multiple operators, but is advanced only once per voice
  per sample. ADSR values and operator assignments are shared host parameters.
- Envelope outputs are in 0..1. Assigned envelope outputs add without
  clamping. An operator with no user-defined envelope assignment uses a
  built-in fallback envelope with A=0.005 s, D=0 s, S=1, R=0.005 s. The
  fallback is shared by unassigned operators in a voice and advances once per
  sample. Each source may appear at most once in an operator's assignment set;
  duplicate assignments are idempotent. Invalid source IDs are rejected
  without changing the existing mapping.
- Note-on starts envelope state at zero; note-off releases from its current
  level. Voice stealing and reset clear that voice's state. Envelope times
  remain time-based across sample-rate changes. Parameter and assignment
  changes take effect at the next audio block boundary without retriggering.
- No envelopes are assigned by default. Preserve Increment 1 defaults:
  operator 0 is the sole audible carrier, other carrier levels are zero,
  and velocity scaling is unchanged. The fallback's 5 ms attack and release
  preserve the existing fades for unassigned operators; assigned operators
  use their assigned envelopes instead. Keep the separate 5 ms fade-in after
  voice stealing. Retire a released voice only after every assigned or
  fallback operator envelope tail has finished.
- LFO sources, controls, and assignment behavior are not specified by this
  envelope contract; the separate approved LFO source contract below defines
  their output, controls, and lifecycle.

#### LFO source contract

- There are two independent sine LFOs. Each has a shared host-controlled rate
  in 0.01..20 Hz (default 1 Hz) and depth in 0..1 (default 0).
- Each source returns a unipolar gain
  `1 - depth * (1 - cos(phase)) / 2`, bounded by `1-depth..=1`; depth zero
  returns neutral unity.
- Each voice owns independent phase state for both sources. A source advances
  once per sample and can be reused by multiple destinations without
  destination-driven state advancement. Note-on/retrigger resets phase to
  zero; note-off does not stop phase progression. Voice stealing and engine
  reset clear phase. Changing the sample rate while retaining source state
  preserves phase and updates the per-sample phase increment. Rate/depth
  changes take effect at the next block boundary without resetting phase.
- Each operator can use either, both, or neither LFO; one LFO can feed multiple
  operators. Assignments are bounded to the two sources, duplicates are
  idempotent, and invalid source IDs are rejected without changing the existing
  mapping. Each voice advances each LFO once per sample regardless of how many
  operators use it.
- Assigned envelope outputs add without clamping; an operator without an
  envelope assignment uses the built-in fallback envelope. The resulting
  envelope amplitude is multiplied by the product of assigned LFO gains. With
  no assigned LFO, that product is the neutral gain 1.0. No envelope assignment
  still selects the fallback, so the complete amplitude source is fallback
  envelope times assigned LFO gains.
- Source parameters and assignments are shared host parameters. Changes apply
  at the next audio block boundary without resetting envelope or LFO state.
  Defaults have no envelope or LFO assignments. This integration adds no new
  modulation destinations or editor controls.

### Operator signal
_Note: in this section, variables prepended with `this.` refer to the current operator, and variables prepended with `other.` refer to other operators that can modulate the current operator, or be modulated by it._

The oscillator output of each operator ranges from -1 to 1. We call it the
operator's `this.raw_signal` (this `this.raw_signal` is already modulated in
frequency by routed previous-sample `other.modulator_signal` values, including
self-feedback). Assigned envelope levels are summed without clamping; an operator with no
user-defined envelope assignment uses the built-in fallback envelope. The
product of assigned LFO gains (or unity when none are assigned) scales that
envelope amplitude:
 - `this.base_signal=this.raw_signal*envelope_amplitude*lfo_gain`

The `this.base_signal` is then used to create 2 other signals:
 - `this.modulator_signal=this.base_signal*this.modulator_amplitude`
 - `this.carrier_signal=this.base_signal*this.carrier_amplitude`

The `this.modulator_signal` is used to modulate the frequency of another operator. The amplitude of the signal is in pitch. For example if the `this.modulator_amplitude` is 6, then the `this.modulator_signal` will be oscillating between -6 and 6. This `this.modulator_signal` will be sent to another operator's `other.result_pitch` to modulate its frequency of +- 6 semitones.

The `this.carrier_signal` is used to produce the final output signal. The `this.carrier_amplitude` is a float in range 0 to 1.

#### Sound output
Each operators can contribute to the vst output. Each operators must have a volume control the user can adjust to set the level of that operator in the final mix. This volume control is called `carrier_amplitude`.

`final_signal = sum(operator.carrier_signal for each operator)`

### Double Oscillators

One of the particularity of this synthesizer is the use of double oscillators for each operator. This double oscillators generate 2 waveforms, similar in the shape, but with 1 octave difference between them. It receives an `octave_up` parameter in range 0-1 to fade between the lower and higher octave waveforms.

### Dataflow Diagram
Create a dataflow diagram illustrating how the oscillator outputs, envelopes, LFO, and modulation matrix interact to produce the final operator amplitudes and frequencies.

### Live visualization
The operators pitch are visualized on a spiral. Each spire correspond to 1 octave (12 semitones). The distance from the center represents the  The position of each operator on the spiral reflects its current `result_pitch`.

Here is some javascript code as an example:
```javascript
var TURN = 12; // 1 spire turn is 12 semitones (1 octave)
var T_MIN = -64; // range of t, relative to its ref_pitch
var T_MAX = 63;
var REF_MIN = 0; // range of ref_pitch
var REF_MAX = 127; // range of ref_pitch
var PITCH_MIN = REF_MIN + T_MIN; // pitch at the center of the spiral
var PITCH_MAX = REF_MAX + T_MAX; // pitch at the outer end of the spiral
var RADIUS_MAX = PITCH_MAX - PITCH_MIN; // spiral radius at the outer end, in spiral space
var RAD_PER_PITCH = 2 * Math.PI / TURN;

/*
Spaces:
	spiral space: origin at the spiral center, x right, y up, ranging from -RADIUS_MAX to RADIUS_MAX;
	pitch space: 1d position along the spiral, ranging from PITCH_MIN to PITCH_MAX
*/

// pitch space -> spiral space: [dx, dy]. The radius grows with the pitch from PITCH_MIN.
function pitch2Spiral(result_pitch, octave_up)
{
	var rad = Math.PI/2 - result_pitch * RAD_PER_PITCH;
	var radius = result_pitch - PITCH_MIN + octave_up;
	return [radius * Math.cos(rad), radius * Math.sin(rad)];
}
```