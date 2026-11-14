# OrbitFM Roadmap

This is a living, feature-led roadmap. The completed MVP is the starting point;
the increments below are ordered by dependency, not by the order in which
requirements were written. No dates are implied. Each increment should remain
buildable, testable, and suitable for review before the next major capability
begins.

## Current baseline

OrbitFM currently has a Truce plugin with a 16-voice polyphonic sine engine,
MIDI note handling, smoothed master volume, and an egui editor. The first
increment established the operator foundation needed by the requested
instrument.

The sine engine allocates the lowest-numbered idle voice first. When all voices
are occupied, it steals the release tail with the oldest note-on, or the
oldest held voice if none is releasing. Stealing cuts that voice immediately and
fades in its replacement. Repeated note-ons create separate voices; each
note-off (including zero-velocity note-on) releases the oldest held voice
matching its group, channel, and note. Released voices retain their 5 ms fade
until silent or stolen. Voice signals are summed before master volume, so
chords can exceed the single-voice output range.

## Signal-flow model

```mermaid
flowchart LR
    note["MIDI note or operator reference"] --> basePitch["base_pitch = ref_pitch + tune_pitch"]
    basePitch --> resultPitch["result_pitch = base_pitch + incoming pitch modulation"]
    history["Previous-sample modulator signals"] --> matrix["Operator routing matrix (0..1)"]
    matrix --> resultPitch
    resultPitch --> hz["freq = 440 * 2^((result_pitch - 69) / 12)"]
    hz --> oscillators["Two related oscillators, one octave apart"]
    octave["octave_up (0..1)"] --> oscillators
    oscillators --> raw["raw_signal"]
    raw --> amplitude["base_signal = raw_signal * amplitude"]
    env["Assigned envelope levels (sum; none = fallback ADSR)"] --> amplitude
    lfo["Assigned LFO outputs (sum; none = zero)"] --> amplitude
    amplitude --> mod["modulator_signal = base_signal * modulator_amplitude"]
    mod --> history
    amplitude --> carrier["carrier_signal = base_signal * carrier_amplitude"]
    carrier --> sum["Sum carrier signals"]
    sum --> master["Master volume"]
    master --> output["Plugin output"]
```

Every operator-to-operator route, including self-feedback, reads the source
operator's previous-sample `modulator_signal`. This gives every route the same
one-sample delay and allows arbitrary cycles without recursive or
order-dependent operator evaluation.

## Delivery increments

### 1. Polyphonic voice and operator-pitch foundation

Replace the single active-note state with a fixed-capacity polyphonic voice
pool. Establish the initial four-operator voice structure and implement
semitone-based pitch, tuning, and the requested pitch references.

**Status: Complete.** DAW-managed plugin bypass is a known limitation and is
accepted for now; it is not an Increment 1 deliverable.

**Acceptance criteria**

- Note-on, note-off, overlapping notes, voice allocation, and deterministic
  voice stealing work without allocation in the audio callback.
- Each operator can reference the MIDI note, constant pitch 60, or another
  operator's `base_pitch`; tuning is expressed in semitones.
- `freq = 440 * 2^((result_pitch - 69) / 12)` is used for pitch-to-frequency
  conversion; pitch 69 produces 440 Hz and a 12-semitone change doubles or
  halves frequency.
- Reference dependencies have deterministic behavior; cyclic reference
  assignments are rejected rather than evaluated recursively.
- Sample-rate changes, reset, and mono/stereo output are covered by tests.
- Plugin bypass is managed by the DAW where supported. The plugin may not
  receive a bypass notification or processing callback, so plugin-side bypass
  detection is not required or tested.

#### Increment 1 integration validation

Review of Increment 1 acceptance criteria:

- [x] Note-on/off, overlapping notes, allocation, deterministic stealing, and
  callback allocation safety: engine tests cover event/release and stealing;
  plugin integration tests cover overlap and a 16-voice workload with two
  steals under `assert_realtime_clean`.
- [x] MIDI/constant/operator pitch references and semitone tuning:
  `operator_pitch` tests cover reference resolution and the engine tests verify
  per-voice pitch-reference isolation.
- [x] Semitone-to-frequency conversion, including A4 = 440 Hz and octave
  changes: `pitch` and engine frequency tests cover these cases.
- [x] Deterministic reference dependencies and cycle rejection:
  `operator_pitch` tests cover chained, cyclic, self, and invalid references.
- [x] Reset/sample-rate handling and mono/stereo output: the engine reset test
  checks 8 kHz and 48 kHz; plugin tests render mono and stereo. The Truce test
  driver does not expose reactivation/reset on a running plugin instance, so
  host-level reactivation remains unverified.
- [x] Plugin bypass limitation accepted for now: Ableton and many DAWs handle
  bypass at the DAW level, and the VST3 plugin may receive no notification or
  processing callback that reveals the bypass state. OrbitFM will rely on
  DAW-managed bypass and will not add a plugin-side bypass parameter or
  bypass-specific test unless a supported host/format mechanism is identified.

`variable_sized_blocks_preserve_event_offsets_across_overlapping_notes`
exercises consecutive 19-, 73-, 11-, and 257-frame blocks with nonzero event
offsets. The full-pool plugin test also verifies that rendered output remains
finite.

### 2. Operator signal and amplitude-source foundation

Separate oscillator generation, amplitude shaping, and carrier mixing. Add
two reusable ADSR envelope sources and two reusable LFO sources. Keep source
processing independent from its destinations; bounded operator assignment and
the combined amplitude path are integrated as described in this increment's
amplitude-source contract.

#### Approved envelope contract

- There are two shared envelope parameter sets, `env_param_0` and
  `env_param_1`, each an `EnvParam` with attack, decay, sustain, and release
  (`A`, `D`, `S`, `R`). Attack, decay, and release are linear durations in
  seconds in 0..10; sustain is a level in 0..1. Zero-duration stages complete
  immediately.
- Both parameter sets default to A=0.005 s, D=0.1 s, S=0.7, R=0.1 s. The
  settings and the four operators' assignment sets are shared host parameters;
  each of the 16 voices has independent playback state for both envelopes.
- Each of the four operators can be assigned either, both, or neither source.
  An envelope can feed multiple operators. Each voice advances each envelope
  once per sample, regardless of how many operators use it. Assignment sets
  contain each source at most once, so duplicate assignments are idempotent;
  invalid source IDs are rejected without changing the current assignment.
- Each user-defined envelope output is in 0..1. An operator's envelope
  amplitude is the sum of its assigned envelope outputs, without clamping.
  An operator with no user-defined assignment uses a built-in fallback
  envelope with A=0.005 s, D=0 s, S=1, R=0.005 s. This fallback is shared by
  the unassigned operators in a voice and advances once per sample. The
  selected amplitude multiplies `raw_signal` to produce `base_signal`.
- Note-on starts each voice's envelopes at zero. Note-off begins release from
  the current level. Voice stealing and reset clear the voice's envelope
  state. Durations remain time-based across sample-rate changes. Parameter
  and assignment changes take effect at the next audio block boundary and do
  not retrigger an envelope.
- There are no default envelope assignments. Preserve Increment 1 playback:
  operator 0 is the sole audible carrier by default, other carrier levels are
  zero, and velocity scaling remains unchanged. The fallback's 5 ms attack
  and release preserve the existing fades for unassigned operators; assigned
  operators use their assigned envelopes instead. Keep the separate 5 ms
  fade-in after voice stealing. Retire a released voice only after every
  assigned or fallback operator envelope tail has finished.
#### Approved LFO source contract

- There are two independent sine LFOs. Each has a shared host-controlled rate
  in 0.01..20 Hz (default 1 Hz) and depth in 0..1 (default 0).
- Each source returns an output in the unipolar range
  `1 - depth * (1 - cos(phase)) / 2`, bounded by `1-depth..=1`; depth zero
  returns 1.0.
- Every voice owns independent phase state for both sources. A source advances
  once per sample and its output can be reused by multiple destinations.
  Note-on/retrigger resets phase to zero; note-off does not stop phase
  progression. Voice stealing and engine reset clear phase. Changing the
  sample rate while retaining a source state preserves its phase and updates
  the per-sample phase increment. Rate/depth changes take effect at the next
  block boundary without resetting phase.
- Each operator can use either, both, or neither LFO, and each LFO may feed
  multiple operators. The fixed two-source/four-operator boolean assignment
  matrix makes duplicate assignments idempotent; invalid source IDs are
  rejected without changing the existing mapping. Each voice advances each LFO
  once per sample regardless of assignment fan-out.
- Assigned envelope outputs add without clamping, or the fallback envelope is
  used when none are assigned. Assigned LFO outputs are added to that envelope
  amplitude without multiplying source types; no assigned LFOs contribute the
  neutral amplitude 0.0. An assigned depth-zero LFO contributes its output 1.0.
  No envelope or LFO assignments are enabled by default. Parameter and assignment changes
  take effect at the next block boundary without retriggering or resetting
  source state. No new editor controls or modulation destinations are added.

#### Operator signal foundation boundary

The four-operator signal foundation keeps independent oscillator and pitch
state per voice, and the existing per-voice velocity and note fade/release gain
is applied after carrier summing. The default carrier levels are `[1, 0, 0, 0]`;
each level is validated in 0..1. Amplitude shaping adds the fallback or
assigned-envelope amplitude and assigned LFO outputs at the base-signal stage,
without applying the legacy fade or amplitude a second time.

**Acceptance criteria**

- `raw_signal` is the oscillator output; `base_signal` is the raw signal shaped
  by the sum of its assigned envelope sources (or the built-in fallback when
  none are assigned) plus its assigned LFO outputs (zero when none are assigned).
- `carrier_signal = base_signal * carrier_amplitude`, with
  `carrier_amplitude` in the range 0..1; the final synth signal is the sum of
  operator carrier signals before master volume.
- Either envelope or LFO can be reused by multiple operators without advancing
  its per-voice state more than once per sample.
- The fixed two-source, four-operator, 16-voice capacities; additive envelope
  and LFO combination; fallback and neutral behavior for unassigned source types;
  invalid assignments; and deterministic assignment changes are covered by
  tests.
- Tests cover ADSR stage timing and boundaries, retrigger, release, reset,
  stealing, sample-rate changes, multiple assignments, and independent
  per-voice state.
- Default assignments and carrier levels preserve Increment 1 playback,
  including velocity scaling and the 5 ms fallback and stealing fades.
- Two independent LFO sources have bounded sine-wave rate/depth controls,
  neutral defaults, per-voice phase, deterministic note-on/reset behavior, and
  focused phase, rate, bounds, and sample-rate tests.

### 3. Operator modulation matrix and feedback

Add the operator routing matrix and modulator signal path. Use the same
extensible routing model for future modulation sources, while retaining
explicit processing semantics for audio-rate operator signals and
envelope/LFO amplitude assignments.

**Acceptance criteria**

- Any operator can route to any operator, including itself; route amounts are
  floats in the range 0..1.
- `modulator_signal = base_signal * modulator_amplitude`; each destination's
  pitch modulation is the sum of incoming previous-sample modulator signals
  multiplied by their route amounts.
- All routes use exactly one sample of delay, permitting arbitrary cycles and
  self-feedback with deterministic results.
- Modulator amplitude is interpreted in semitones; tests verify route scaling,
  pitch range, feedback, and cyclic routing.
- Routing and source history use preallocated storage and do not allocate or
  block in audio processing.

### 4. Double oscillators

Give each operator two related oscillator outputs separated by one octave and
provide an `octave_up` control to blend between them.

**Acceptance criteria**

- `octave_up` is in the range 0..1; its endpoints select the lower and upper
  octave respectively, with a continuous blend between them.
- Pitch modulation, phase behavior, and sample-rate changes behave
  consistently for both oscillator outputs.
- Frequency and blend behavior have independent DSP tests.

### 5. Operator and modulation editor

Extend the editor with clear controls for operators, pitch references, tuning,
carrier and modulator amplitudes, envelope/LFO assignments, and routing.
Keep GUI state access behind explicit parameter/control interfaces; do not
expose mutable DSP state to the editor.

**Acceptance criteria**

- The routing matrix visibly represents route amounts and permits editing
  values in the supported range.
- Envelope/LFO assignments and operator controls remain synchronized with
  host parameters and saved plugin state where applicable.
- The editor stays component-based and does not execute audio processing.

### 6. Pitch visualization and dataflow documentation

Add a live operator-pitch spiral and keep the dataflow diagram synchronized
with the implemented signal path. The diagram in this roadmap is the initial
reference for review.

**Acceptance criteria**

- Each operator is positioned from its current `result_pitch`; each spiral
  turn represents 12 semitones.
- Visualization handles the documented pitch range and octave blend without
  accessing or mutating DSP state directly.
- The dataflow diagram reflects the actual routing delay, envelope/LFO
  amplitude shaping, oscillator blend, carrier summing, and final output path.

## Iteration and completion rules

- Implement one coherent increment at a time; split it further into small,
  reviewable changes when useful.
- Agree on observable acceptance criteria before implementation. Resolve
  unspecified signal ranges, source-combination rules, and capacity limits at
  the increment where they become necessary.
- Add unit tests for DSP components and regression tests for corrected audio
  behavior. Validate the plugin with the available Truce checks where
  appropriate.
- Keep each increment real-time safe: preallocate bounded storage, avoid locks
  and I/O in the audio callback, and verify behavior under polyphonic load.
- Revisit this roadmap as requirements change. Do not treat unlisted features
  such as filters, preset management, arbitrary MIDI controllers, or
  ratio/fixed-frequency modes as committed scope without a new decision.
