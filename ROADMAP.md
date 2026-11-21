# OrbitFM Roadmap

This is a living, feature-led roadmap. The completed MVP is the starting point;
the increments below are ordered by dependency, not by the order in which
requirements were written. No dates are implied. Each increment should remain
buildable, testable, and suitable for review before the next major capability
begins.

## Current baseline

OrbitFM currently has a Truce plugin with a 16-voice polyphonic sine engine,
MIDI note handling, smoothed master volume, and an egui editor. Increments 1
and 2 have established the operator foundation, amplitude shaping, and envelope/LFO
sources needed by the requested instrument.

The sine engine allocates the lowest-numbered idle voice first. When all voices
are occupied, it steals the release tail with the oldest note-on, or the
oldest held voice if none is releasing. Stealing cuts that voice immediately and
fades in its replacement. Repeated note-ons create separate voices; each
note-off (including zero-velocity note-on) releases the oldest held voice
matching its group, channel, and note. Released voices retain their 5 ms fade
until silent or stolen. Voice signals are summed before master volume, so
chords can exceed the single-voice output range.

Each operator has two amplitude sources: two shared ADSR envelopes and two
shared LFOs. Both sources can be assigned to any operator with per-operator
weights in -1..=1. The `base_signal` for each operator is the raw oscillator
output shaped by the weighted sum of assigned envelope and LFO outputs.
`carrier_signal = base_signal * carrier_amplitude` (default: `[1, 0, 0, 0]`),
and the final synth output is the sum of all operator carrier signals before
master volume. Envelope and LFO parameters are shared host parameters that
take effect at the block boundary. Each voice owns independent envelope and LFO
state, with envelopes retriggering on note-on and LFO phase resetting on note-on.
Released voices retire only after all assigned envelope tails have finished.

The 16 operator-to-operator route amounts and four modulator amplitudes are
host parameters. They are read at audio block boundaries and remain separate
from each voice's derived `modulator_signal` and `result_pitch`. The editor has
four per-operator panels and labeled routing and amplitude-assignment matrices.
Both matrices edit signed values through normalized host parameters, so host
automation and restored state remain visible without direct DSP-state access.
Each operator also has a host `octave_up` parameter, defaulting to zero. Its
two sine outputs share one per-voice phase; the upper output uses twice that
phase. The shared lower frequency is capped at 0.245 times the sample rate,
so the upper output stays at or below 0.49 times the sample rate. This
intentionally changes high-pitch behavior even at the lower-output endpoint.
The host tuning controls use the agreed -64..=64 semitone range; the engine's
pitch configuration continues to accept any finite tuning value.

## Signal-flow model

Arrow lines and their labels use the same category colors: pitch is dark yellow,
frequency in Hz is blue, envelope/LFO amplitudes are dark red, modulator
signals are yellow-green, and all other signal flows are dark green.

### Two-operator overview (two of four shown)

```mermaid
%%{init: {'themeVariables': {'fontSize': '18px'}, 'themeCSS': '.nodeLabel, .edgeLabel { font-weight: bold; }'}}%%
flowchart TB
    operatorInputs["Pitch, envelope/LFO, octave, and amplitude inputs"] --> inputSplit(( ))
    previousModulators["Previous-sample modulator signals"] --> routingMix["Routing matrix and per-destination pitch sums"]
    routingControls["Routing matrix controls"] --> routingMix
    routingMix -->|"pitch_modulation_1"| op1["Operator 1"]
    routingMix -->|"pitch_modulation_2"| op2["Operator 2"]
    inputSplit --> op1
    inputSplit --> op2

    op1 -->|"modulator_signal_1"| storeModulators["Store current modulator signals for next sample"]
    op2 -->|"modulator_signal_2"| storeModulators

    op1 -->|"carrier_signal_1"| carrierSum(("Σⱼ"))
    op2 -->|"carrier_signal_2"| carrierSum
    carrierSum -->|"carrier_sum_per_voice"| velocity(("×"))
    noteVelocity["Note velocity"] -->|"velocity_gain"| velocity
    velocity -->|"velocity_scaled_voice_signal"| fade(("×"))
    fadeControl["Voice-stealing fade"] -->|"fade_gain"| fade
    fade -->|"voice_signal"| voiceSum(("Σᵥ"))
    voiceSum -->|"summed_voice_signal"| master(("×"))
    masterControl["Master volume control"] -->|"master_volume"| master
    master -->|"plugin_output_signal"| output["Plugin output"]

    classDef operator fill:#eaf2ff,stroke:#4a6fa5,stroke-width:2px,color:#1f2937;
    class op1,op2 operator;
    linkStyle 0,2,5,6,9,10,11,12,13,14,15,16,17,18 stroke:#006400,stroke-width:2px,color:#006400

    linkStyle 1,7,8 stroke:#6B8E23,stroke-width:2px,color:#6B8E23

    linkStyle 3,4 stroke:#8B7500,stroke-width:2px,color:#8B7500
```

Only Operators 1 and 2 are drawn to keep the overview compact. The routing
matrix, modulator storage, and carrier sum still represent all four operators.

### Single-operator inputs and outputs

```mermaid
%%{init: {'themeVariables': {'fontSize': '18px'}, 'themeCSS': '.nodeLabel, .edgeLabel { font-weight: bold; }'}}%%
flowchart TB
    reference["Pitch reference"]
    tuning["Operator tuning"]
    previousModulators["Previous modulator signals"]
    routing["Routing matrix"]
    sampleRate["Audio configuration"] -->|"sample_rate_hz"| sampleRateSplit(( ))
    envelopes["Envelope source outputs"]
    envAssignments["Envelope assignments"]
    lfos["LFO source outputs"]
    lfoAssignments["LFO assignments"]
    octaveUp["Octave blend control"]
    modAmplitude["Modulator control"]
    carrierAmplitude["Carrier control"]

    basePitch(("+"))
    resultPitch(("+"))
    route(("×"))
    routeSum(("Σᵢ"))
    conversionPitch["min with 123"]
    hz["pitch to Hz"]
    limit["clamp to 0..0.245 * sample rate"]
    oscillator["Shared phase accumulator"]
    oscillatorSplit(( ))
    lower(("sin(2πφ)"))
    upper(("sin(4πφ)"))
    blend["linear crossfade"]

    envWeight(("×"))
    envSum(("Σₑ"))
    lfoWeight(("×"))
    lfoSum(("Σₗ"))
    sourceSum(("+"))
    shape(("×"))
    shapeSplit(( ))
    modulator(("×"))
    carrier(("×"))

    basePitch -->|"base_pitch_j"| resultPitch
    route -->|"routed_pitch_i_j"| routeSum
    routeSum -->|"pitch_modulation_j"| resultPitch
    resultPitch -->|"result_pitch_j"| conversionPitch
    conversionPitch -->|"frequency_pitch_j"| hz
    hz -->|"frequency_hz_j"| limit
    limit -->|"lower_frequency_hz_j"| oscillator
    oscillator -->|"phase_cycles_j"| oscillatorSplit
    oscillatorSplit --> lower
    oscillatorSplit --> upper
    lower -->|"lower_signal_j"| blend
    upper -->|"upper_signal_j"| blend

    envWeight -->|"weighted_envelope_e_j"| envSum
    lfoWeight -->|"weighted_lfo_l_j"| lfoSum
    envSum -->|"envelope_amplitude_j"| sourceSum
    lfoSum -->|"lfo_amplitude_j"| sourceSum
    sourceSum -->|"amplitude_j"| shape
    blend -->|"raw_signal_j"| shape
    shape -->|"base_signal_j"| shapeSplit
    shapeSplit --> modulator
    shapeSplit --> carrier

    reference -->|"ref_pitch_j"| basePitch
    tuning -->|"tune_pitch_j"| basePitch
    previousModulators -->|"previous_modulator_signal_i"| route
    routing -->|"routing_amount_i_j"| route
    sampleRateSplit --> limit
    sampleRateSplit --> oscillator
    octaveUp -->|"octave_up_j"| blend
    envelopes -->|"envelope_output_e"| envWeight
    envAssignments -->|"envelope_weight_e_j"| envWeight
    lfos -->|"lfo_output_l"| lfoWeight
    lfoAssignments -->|"lfo_weight_l_j"| lfoWeight
    modAmplitude -->|"modulator_amplitude_j"| modulator
    carrierAmplitude -->|"carrier_amplitude_j"| carrier
    carrier -->|"carrier_signal_j"| carrierOutput["carrier_signal_j"]
    modulator -->|"modulator_signal_j"| modulatorOutput["modulator_signal_j"]
    linkStyle 8,9,10,11,12,18,19,20,21,25,28,30,32,33,34,35 stroke:#006400,stroke-width:2px,color:#006400

    linkStyle 1,2,3,4,5,22,23 stroke:#8B7500,stroke-width:2px,color:#8B7500

    linkStyle 0,6,7,26,27 stroke:#1F5AA6,stroke-width:2px,color:#1F5AA6

    linkStyle 13,14,15,16,17,29,31 stroke:#8B0000,stroke-width:2px,color:#8B0000

    linkStyle 24,36 stroke:#6B8E23,stroke-width:2px,color:#6B8E23
```

The single-operator view expands the processing inside operator `j`; only its
carrier and modulator outputs leave the boundary. Voice-level mixing and gain
stages remain in the overview. The pitch reference can be the MIDI note,
constant pitch 60, or another operator's `base_pitch`. Envelope and LFO sources
and assignment controls are external inputs; each operator applies its own
weights.

Every operator-to-operator route, including self-feedback, reads the source
operator's previous-sample `modulator_signal`. This gives every route the same
one-sample delay and allows arbitrary cycles without recursive or
order-dependent operator evaluation. The overview keeps previous-sample inputs
separate from current modulator outputs, which are stored for the next sample
instead of being looped back in the same graph.

The lower oscillator frequency is limited to 0..=0.245 times sample rate;
the shared-phase upper output is exactly twice that frequency and limited to
0..=0.49 times sample rate. The pitch-conversion cap is 123 semitones.
Blend changes and pitch modulation update frequency or mix only; neither
restarts phase nor clears the one-sample routing history. Operator editor
controls are complete for Increment 5.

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
- `frequency_pitch = min(result_pitch, 123)` is converted with
  `freq = 440 * 2^((frequency_pitch - 69) / 12)`; pitch 69 produces 440 Hz and
  a 12-semitone change below the upper cap doubles or halves frequency. The
  lower oscillator frequency is limited to 0..=0.245 times sample rate; its
  upper output is twice that and limited to 0..=0.49 times sample rate.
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

**Status: Complete.** Envelope and LFO sources, per-voice playback state,
assignment weights, and the amplitude-source contract have been fully
implemented and validated.

#### Approved envelope contract

- There are two shared envelope parameter sets, `env_param_0` and
  `env_param_1`, each an `EnvParam` with attack, decay, sustain, and release
  (`A`, `D`, `S`, `R`). Attack, decay, and release are linear durations in
  seconds in 0.001..=10; sustain is a level in 0..1. The DSP component also
  accepts zero-duration stages, which complete immediately.
- Both parameter sets default to A=0.005 s, D=0.1 s, S=0.7, R=0.1 s. The
  settings and the four operators' assignment sets are shared host parameters;
  each of the 16 voices has independent playback state for both envelopes.
- Each operator has a float assignment weight in -1..=1 for each envelope
  source. Envelopes can feed multiple operators, but each voice advances each
  envelope only once per sample. Envelope parameters and weights are shared host
  parameters.
- An operator's envelope amplitude is the unclamped sum of
  `envelope_output * assignment_weight`. Zero weights mean unassigned; an
  operator with both envelope weights at zero has zero envelope amplitude.
- Note-on starts each voice's envelopes at zero. Note-off begins release from
  the current level. Voice stealing and reset clear the voice's envelope
  state. Durations remain time-based across sample-rate changes. Parameter
  and assignment changes take effect at the next audio block boundary and do
  not retrigger an envelope.
- There are no default envelope assignments, so the default instrument is
  silent until an envelope or LFO is assigned. Operator 0 is the sole audible
  carrier by default, other carrier levels are zero, and velocity scaling
  remains unchanged. Keep the separate 5 ms fade-in after voice stealing.
  Retire a released voice only after every assigned envelope tail has finished;
  with no assigned envelopes, a released voice can retire immediately.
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
- Each operator has a float assignment weight in -1..=1 for each LFO. Each LFO
  may feed multiple operators and is advanced once per voice per sample. A zero
  weight means unassigned.
- Each source contributes `source_output * assignment_weight`. Sum the weighted
  envelope and LFO outputs without clamping. Unassigned sources contribute
  zero; an assigned depth-zero LFO contributes 1.0 times its weight. Envelope
  and LFO assignment weights default to zero and are controlled by knobs in the
  GUI.
- Parameter and assignment changes take effect at the next block boundary
  without retriggering or resetting source state. No new modulation destinations
  are added.

#### Operator signal foundation boundary

The four-operator signal foundation keeps independent oscillator and pitch
state per voice, and the existing per-voice velocity and note fade/release gain
is applied after carrier summing. The default carrier levels are `[1, 0, 0, 0]`;
each level is validated in 0..1. Amplitude shaping adds weighted envelope and
LFO outputs at the base-signal stage, without applying the legacy fade or
amplitude a second time.

**Acceptance criteria**

- `raw_signal` is the oscillator output; `base_signal` is the raw signal shaped
  by the weighted sum of assigned envelope and LFO outputs (zero when none are
  assigned).
- `carrier_signal = base_signal * carrier_amplitude`, with
  `carrier_amplitude` in the range 0..1; the final synth signal is the sum of
  operator carrier signals before master volume.
- Either envelope or LFO can be reused by multiple operators without advancing
  its per-voice state more than once per sample.
- The fixed two-source, four-operator, 16-voice capacities; signed weighted
  envelope and LFO sums; zero contribution for unassigned sources; invalid
  assignments; and deterministic assignment changes are covered by tests.
- Tests cover ADSR stage timing and boundaries, retrigger, release, reset,
  stealing, sample-rate changes, multiple assignments, and independent
  per-voice state.
- Default assignments produce silence; assigned sources preserve velocity
  scaling and the 5 ms fade-in after voice stealing.
- Two independent LFO sources have bounded sine-wave rate/depth controls,
  neutral defaults, per-voice phase, deterministic note-on/reset behavior, and
  focused phase, rate, bounds, and sample-rate tests.

#### Increment 2 integration validation

Review of Increment 2 acceptance criteria:

- [x] Envelope and LFO amplitude shaping and raw/base/carrier signal separation:
  operator_signal tests verify signal flow and amplitude applications.
- [x] ADSR timing, retrigger, release, and per-voice state: envelope tests
  cover stage durations, zero-duration stages, note-on retrigger, note-off
  release, and voice stealing.
- [x] LFO phase, rate, depth, and per-voice state: lfo tests cover phase
  continuity, unipolar output range, rate/depth bounds, and note-on reset.
- [x] Multi-operator assignment, signed weights, and zero-sum behavior:
  engine tests verify multiple assignments and amplitude weighting.
- [x] Real-time safety and sample-rate changes: assignment state uses
  preallocated per-voice arrays; no allocations occur in audio processing.
  Engine tests verify 8 kHz and 48 kHz with multiple operators and sources.
- [x] Default assignments produce silence: with zero envelope/LFO weights and
  only operator 0 as a carrier, the default instrument is silent until
  configured.
- [x] Velocity scaling and 5 ms fade preserved: engine and voice tests confirm
  velocity multiplication and fade-in after stealing remain intact.



### 3. Operator modulation matrix and feedback

Add the operator routing matrix and modulator signal path. Use the same
extensible routing model for future modulation sources, while retaining
explicit processing semantics for audio-rate operator signals and
envelope/LFO amplitude assignments.

**Acceptance criteria**

- Any operator can route to any operator, including itself; route amounts are
  finite floats in the range -1..=1.
- `modulator_signal = base_signal * modulator_amplitude`; each destination's
  pitch modulation is the sum of incoming previous-sample modulator signals
  multiplied by their route amounts.
- All routes use exactly one sample of delay, permitting arbitrary cycles and
  self-feedback with deterministic results.
- Modulator amplitude is a host-controlled value in -64..=64 semitones,
  default 0. `result_pitch` remains the semitone sum; frequency conversion
  uses the approved upper pitch and oscillator limits below.
- Tests verify signed route scaling and sums, pitch conversion limits,
  feedback, and cyclic routing.
- Routing and source history use preallocated storage and do not allocate or
  block in audio processing.

#### Increment 3.1 control and numerical contract

- Each operator's `modulator_amplitude` is a linear host control in
  -64..=64 semitones, default 0. A non-finite or out-of-range update is
  rejected, and the last valid value remains active.
- The routing matrix is indexed `[source][destination]`. Each amount is a
  finite value in -1..=1 and defaults to 0. The sign controls route polarity;
  the source `modulator_signal` is already signed.
- Route and modulator-amplitude changes, including host automation, take
  effect at the next audio block boundary for all active voices. They do not
  reset voice history. A changed route uses the source's immediately preceding
  sample on the first sample of the new block.
- A matrix update is atomic. If any amount is non-finite or outside -1..=1,
  reject the update with an error and retain the prior valid matrix; continue
  rendering with that matrix rather than muting audio. GUI controls stay
  within range, while engine validation protects other callers and invalid
  state.
- `tune_pitch` must be finite but has no fixed numeric range. Reject a pitch
  configuration or voice pitch calculation if resolving `base_pitch` or
  calculating `result_pitch` produces a non-finite value. There is no global
  `result_pitch` bound.
- Preserve the semitone sum in `result_pitch`. Before frequency conversion,
  use `frequency_pitch = min(result_pitch, 123)`, then apply
  `freq = 440 * 2^((frequency_pitch - 69) / 12)`. Limit the lower frequency to
  0..=0.245 times sample rate; its upper octave output is limited to 0..=0.49
  times sample rate. Very low finite pitches may underflow to 0 Hz.
- With four envelope/LFO assignments, each in -1..=1, and source outputs in
  0..=1, the shaping sum is in -4..=4. Thus `base_signal` can exceed unit
  magnitude, and `modulator_signal` can reach -256..=256 semitones at the
  amplitude endpoints. Four signed incoming routes can sum to modulation in
  -1024..=1024 semitones. These bounds describe modulation only; the
  unbounded finite tuning range means there is no global `result_pitch`
  bound.
- Each voice initializes previous-sample history to zero. Clear it on
  note-on/retrigger, voice stealing, voice retirement, reset, and sample-rate
  reset. Preserve it through release and block boundaries. Every route,
  including self-feedback, continues to use exactly one sample of delay.

Representative acceptance examples:

- `route[0][1]` is operator 0 to operator 1. A previous source signal of
  +6 semitones routed at +0.5 contributes +3 semitones; a route of -0.5
  contributes -3. Multiple contributions sum before being added to
  `base_pitch`.
- For destination 2, previous signals of +6 and -4 semitones with route
  amounts `route[0][2] = 0.5` and `route[1][2] = 0.25` contribute +3 and -1,
  respectively. The total modulation is +2 semitones.
- A self-route reads zero history on the first sample after note-on. On each
  later sample it uses the preceding sample's signal. A two-operator cycle
  follows the same rule and does not depend on operator evaluation order.
- An operator reference uses the referenced operator's `base_pitch`, not its
  modulated `result_pitch`.
- An invalid matrix update reports an error, retains the last valid matrix,
  and does not silence otherwise valid audio. Extreme finite pitch conversion
  follows the 123-semitone and shared oscillator-frequency limits above.

#### Increment 3.3 plugin integration evidence

- [x] Exposed all 16 route amounts in -1..=1 and four modulator amplitudes in
  -64..=64 as host parameters, defaulting to zero without renaming existing
  parameter fields.
- [x] Plugin processing reads and validates the complete matrix and
  modulator-amplitude array at each block boundary. Tests compare route-off,
  positive, negative, and summed-route audio; change controls on active voices;
  and verify retained one-sample history through variable-sized blocks.
- [x] Plugin tests exercise self-feedback and a two-operator cycle, nonzero
  MIDI event offsets, overlapping voices, mono/stereo output, the 123-semitone
  conversion cap, and the 0.245× lower-frequency limit.
- [x] Host-state tests restore non-default route and modulator-amplitude values.
  The routed 16-voice workload with stealing is covered by Truce's
  `assert_realtime_clean` when `rt-paranoid` is enabled.
- [ ] Native CLAP/VST3 host automation and host-specific state behavior remain
  unverified by these plugin test facilities. Sample-accurate route
  automation is not required.

### 4. Double oscillators

Give every operator two sine outputs driven by one shared phase accumulator,
and provide a per-operator `octave_up` host control to blend them.

**Status: Complete.**

**Acceptance criteria**

- [x] Each operator and voice stores and advances only the lower oscillator's
  phase. The upper sine uses twice that phase, regardless of the blend
  endpoint. Blend and pitch changes do not reset phase; note-on, stealing,
  engine reset, and sample-rate reset keep their established lifecycle.
- [x] Preserve uncapped `result_pitch`; use
  `frequency_pitch = min(result_pitch, 123)` for conversion and limit the
  shared lower frequency to 0..=0.245 times sample rate. The upper output is
  exactly twice the lower frequency and at most 0.49 times sample rate.
- [x] Add one finite, bounded, linear host `octave_up` parameter per operator,
  in 0..=1 with default 0. Blend before envelope/LFO shaping and use that raw
  signal for both carrier and modulator paths.
- [x] Apply valid host changes at block boundaries without smoothing or
  resetting phase/history. Reject invalid engine updates atomically.
- [x] DSP and engine/plugin tests cover frequency, shared phase, blending,
  modulation continuity, limits, per-voice/operator state, routing delay,
  control updates, reset/stealing, variable blocks, and host state.
- [x] Update the signal-flow and feature/architecture documentation. The
  unsmoothed control, anti-aliasing work, and clamp indicator remain deferred.

### 5.1 Per-operator controls

Add component-based controls for the four operators while keeping host
parameters as the editor's only control interface.

**Status: Complete.**

**Acceptance criteria**

- [x] Each operator panel exposes its pitch reference (MIDI note, constant 60,
  or another operator's base pitch), semitone tuning, carrier amplitude,
  modulator amplitude, and octave blend.
- [x] Reference and tuning controls and carrier amplitudes are host parameters;
  existing modulator-amplitude and octave-blend parameters are reused.
  Defaults preserve the existing sound, and new parameter values round-trip
  through the available host-state facilities.
- [x] The host tuning controls use the agreed -64..=64 semitone range. The
  engine-side tune contract remains any finite semitone value, without a fixed
  numeric bound.
- [x] Valid reference, tuning, and carrier changes apply to active voices at
  the next block boundary without resetting phase or routing history. Invalid
  or cyclic reference configurations retain the last valid engine setting and
  display editor feedback.
- [x] The resizable editor keeps all four operator panels accessible, and the
  controls follow host parameter changes and restored values.

### 5.2 Routing and assignment editor

Extend the editor with controls for envelope/LFO assignments and operator
routing. Keep GUI state access behind explicit parameter/control interfaces;
do not expose mutable DSP state to the editor.

**Status: Complete.**

**Acceptance criteria**

- [x] A labeled modulation matrix has operator, envelope, and LFO source rows,
  and frequency and amplitude columns for each operator. Operator-to-frequency
  cells include self-feedback; envelope/LFO-to-amplitude cells use the existing
  signed assignments. Unsupported cells remain empty.
- [x] Route and assignment cells use host edit gestures, follow host changes,
  and preserve signed values through available state round trips.
- [x] Route and assignment changes are applied at process-block boundaries;
  routing-history preservation and the one-sample delay remain covered by
  plugin regressions.
- [x] The matrix remains usable in the resizable editor at its minimum size
  through the existing scrollable layout; the editor does not process audio.

### 6. Pitch visualization and dataflow documentation

Add a live operator-pitch spiral and keep the dataflow diagram synchronized
with the implemented signal path. The diagram in this roadmap is the initial
reference for review.

**Acceptance criteria**

- Show one point for each of the four operators of the most recently started
  voice, using its current `result_pitch` and pitch modulation through its
  release, and retain its final pitch after it ends. Publish bounded,
  read-only snapshots at process-block boundaries through an explicit control
  interface.
- Map in-range pitches with
  `angle = pi/2 - result_pitch * 2*pi/12` and
  `radius = result_pitch - (-64) + 12 * octave_up`; X increases right and Y up.
  `octave_up` is a visualization-only radial offset of up to one turn.
- Keep the displayed pitch range fixed at -64..=190 semitones. Preserve actual
  DSP pitches outside that range and show clear off-scale indicators; finite
  extreme values must never create invalid geometry.
- The dataflow diagram reflects the actual routing delay, envelope/LFO
  amplitude shaping, oscillator blend, carrier summing, and final output path.

The current diagram was checked against the engine, oscillator, operator
signal, and plugin processing code. It already matches the one-sample routing
delay (including self-feedback), shared-phase lower/upper oscillator blend,
unclamped envelope/LFO shaping, carrier sum, velocity and voice-stealing fade,
voice sum, and per-sample master gain, so no signal-flow edit is needed for
this increment.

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
