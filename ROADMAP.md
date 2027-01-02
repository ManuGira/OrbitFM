# OrbitFM Roadmap

This is a living, feature-led roadmap. The completed MVP is the starting point;
the increments below are ordered by dependency, not by the order in which
requirements were written. No dates are implied. Each increment should remain
buildable, testable, and suitable for review before the next major capability
begins.

## Current baseline

OrbitFM currently has a Truce plugin with a 16-voice polyphonic sine engine,
MIDI note handling, smoothed master volume, and an egui editor. Increments 1
and 2 have established the operator foundation, carrier mixing, and envelope
sources needed by the requested instrument.

The sine engine allocates the lowest-numbered idle voice first. When all voices
are occupied, it steals the release tail with the oldest note-on, or the
oldest held voice if none is releasing. Stealing cuts that voice immediately and
fades in its replacement. Repeated note-ons create separate voices; each
note-off (including zero-velocity note-on) releases the oldest held voice
matching its group, channel, and note. Released voices retain their envelope
tails until finished or stolen. Voice signals are summed before master volume, so
chords can exceed the single-voice output range.

Each voice has four independent ADSR states with shared host settings. Each
envelope can independently feed each operator's carrier and modulator
(-1..=1), and separate Tune, Octave, X and Y assignments in destination units
(Tune -128..=128 semitones, Octave -1..=1, X/Y -532..=532 semitones). The
destination operator's coordinate mode selects the Tune/Octave or X/Y pair,
and amounts apply directly before coordinate-specific processing. Tune/Octave blend is clamped to 0..=1.
Carrier level is the unclamped weighted
envelope sum; modulator level is the unclamped sum of its knob and weighted
envelopes. Each level multiplies the raw oscillator independently. Envelope 0
to operator 0 carrier defaults to 1; other assignments and modulator knobs
default to 0. No note means silence. Changes apply at block boundaries without
retriggering; a released voice retires after all envelopes assigned to any
destination finish, or immediately if none are assigned.

Pre-release policy: saved states and host automation from older builds need
not remain compatible; parameter IDs and sounds may change without migration.

Each source/destination pair has separate Tune, Octave, X and Y route amounts
in destination units; the destination operator's selected mode determines
which pair modulates it. The four modulator-amplitude values are also host
parameters. They are read at audio block boundaries and remain separate from
each voice's derived `modulator_signal` and `result_pitch`. The editor has
four per-operator panels and a labeled routing and assignment matrix.
The Main tab offers drag-and-drop envelope and operator assignment shortcuts;
their separate assigned flags are persisted GUI state, while DSP reads only amounts.
The matrix edits signed values through host parameters in destination units
(Tune amounts use 0.01-semitone editor steps), so host
automation and restored state remain visible without direct DSP-state access.
Each operator also has a host `octave_up` parameter, defaulting to zero. Its
two sine outputs share one per-voice phase; the upper output uses twice that
phase. The shared lower frequency is capped at 0.245 times the sample rate,
so the upper output stays at or below 0.49 times the sample rate. This
intentionally changes high-pitch behavior even at the lower-output endpoint.
The host Tune control uses the agreed -64..=64 semitone range; X and Y each
span -266..=266 semitones. The engine's pitch configuration continues to accept
any finite Tune value or reference-relative X/Y result. Operator-to-operator
pitch references read the source's knob-only `base_pitch` (the empty-circle
pitch before envelope and route assignments), while each operator's own
modulation produces its `result_pitch` (see §13).

## Next priority

Increment 12's extensible-operator and modulation-destination foundation is
complete without changing the four-operator sine sound. The next development
increment must be separately agreed before implementation: no additional
operator kind is approved or committed. First specify its signal and control
contract, pitch-reference and spiral behavior if unpitched, source compatibility,
state switching, and host parameters (see §12).

## Signal-flow model

The overview colors distinguish pitch, frequency, modulator history, and
other signal flows; the detailed diagram labels the independent paths.

### Two-operator overview (two of four shown)

```mermaid
%%{init: {'themeVariables': {'fontSize': '18px'}, 'themeCSS': '.nodeLabel, .edgeLabel { font-weight: bold; }'}}%%
flowchart TB
    operatorInputs["Pitch, envelope, coordinate, and amplitude inputs"] --> inputSplit(( ))
    previousModulators["Previous-sample modulator signals"] --> routingMix["Routing matrix and per-destination sums"]
    routingControls["Routing matrix controls"] --> routingMix
    routingMix -->|"slot offsets in destination units"| op1["Operator 1"]
    routingMix -->|"slot offsets in destination units"| op2["Operator 2"]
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
%%{init: {'themeVariables': {'fontSize': '15px'}, 'themeCSS': '.nodeLabel, .edgeLabel { font-weight: 600; }'}}%%
flowchart TB
    midiIn(["midi_pitch"]) -->|"midi_pitch"| refSel["select"]
    c60In(["60"]) -->|"60"| refSel
    centIn(["-64"]) -->|"SPIRAL_CENTER_PITCH"| refSel
    srcKnobBase(["source knob base_pitch (Operator(source))"]) -->|"base_pitch"| refSel

    prevMod(["previous_modulator_signal"]) -->|"previous_modulator_signal"| rm1["×"]
    rAmt1(["route_amount"]) -->|"route_amount"| rm1
    rm1 -->|"route_product"| rs1["Σ"]
    envOut(["envelope_output"]) -->|"envelope_output"| em1["×"]
    eAmt1(["env_amount"]) -->|"env_amount"| em1
    em1 -->|"env_product"| es1["Σ"]
    rs1 -->|"route_sum"| slot1["+"]
    es1 -->|"envelope_sum"| slot1

    prevMod -->|"previous_modulator_signal"| rm2["×"]
    rAmt2(["route_amount"]) -->|"route_amount"| rm2
    rm2 -->|"route_product"| rs2["Σ"]
    envOut -->|"envelope_output"| em2["×"]
    eAmt2(["env_amount"]) -->|"env_amount"| em2
    em2 -->|"env_product"| es2["Σ"]
    rs2 -->|"route_sum"| slot2["+"]
    es2 -->|"envelope_sum"| slot2

    refSel -->|"reference_pitch"| tBase["+"]
    tKnob(["tune_pitch"]) -->|"tune_pitch"| tBase

    refSel -->|"reference_pitch"| rRad["+"]
    c64(["64"]) -->|"64"| rRad
    refSel -->|"reference_pitch"| aMul["×"]
    cTau(["2π/12"]) -->|"turn_rad"| aMul
    aMul -->|"angle_term"| aSub["-"]
    cPi(["π/2"]) -->|"half_pi"| aSub
    aSub -->|"ref_angle"| cCos["cos"]
    aSub -->|"ref_angle"| sSin["sin"]
    rRad -->|"ref_radius"| rPx["×"]
    cCos -->|"ref_cos"| rPx
    rRad -->|"ref_radius"| rPy["×"]
    sSin -->|"ref_sin"| rPy

    rPx -->|"ref_point_x"| pxK["+"]
    knobX(["knob_x"]) -->|"knob_x"| pxK
    rPy -->|"ref_point_y"| pyK["+"]
    knobY(["knob_y"]) -->|"knob_y"| pyK
    pxK -->|"point_x_knob"| ptpK["point_to_pitch"]
    pyK -->|"point_y_knob"| ptpK

    knobX -->|"knob_x"| xSlot["+"]
    slot1 -->|"first_modulation"| xSlot
    knobY -->|"knob_y"| ySlot["+"]
    slot2 -->|"second_modulation"| ySlot
    rPx -->|"ref_point_x"| pxM["+"]
    xSlot -->|"first_xy"| pxM
    rPy -->|"ref_point_y"| pyM["+"]
    ySlot -->|"second_xy"| pyM
    pxM -->|"point_x"| ptpM["point_to_pitch"]
    pyM -->|"point_y"| ptpM

    tBase -->|"tune_base_pitch"| modeBase["select"]
    ptpK -->|"xy_base_pitch"| modeBase
    modeBase -->|"base_pitch"| resT["+"]
    slot1 -->|"first_modulation"| resT
    ptpM -->|"xy_result_pitch"| modeRes["select"]
    resT -->|"tune_result_pitch"| modeRes

    modeBase -->|"base_pitch"| baseSnap(["base_pitches empty circle"])
    modeRes -->|"result_pitch"| convMin["min"]
    c123(["123"]) -->|"123"| convMin
    convMin -->|"frequency_pitch"| hzFn["pitch_to_frequency"]
    hzFn -->|"freq_hz_pre"| hzLim["clamp"]
    srHz(["sample_rate_hz"]) -->|"sample_rate_hz"| hzLim

    hzLim -->|"frequency_hz"| phDiv["÷"]
    srHz -->|"sample_rate_hz"| phDiv
    phDiv -->|"phase_inc"| phAdd["+"]
    phAdd -->|"phase_sum"| phFr["fract"]
    phFr -->|"phase_next"| phZ["z⁻¹"]
    phZ -->|"phase"| phAdd
    phZ -->|"phase"| sinL["sin"]
    phZ -->|"phase"| sinU["sin"]
    sinU -->|"upper_signal"| oDiff["-"]
    sinL -->|"lower_signal"| oDiff
    oDiff -->|"upper_minus_lower"| oMul["×"]
    modeB["select"] -->|"octave_up"| oMul
    sinL -->|"lower_signal"| rawAdd["+"]
    oMul -->|"blend_delta"| rawAdd

    oKnob(["octave_up"]) -->|"octave_up"| oAdd["+"]
    slot2 -->|"second_modulation"| oAdd
    oAdd -->|"octave_sum"| oCl["clamp"]
    oCl -->|"to_octave_up"| modeB
    ptpM -->|"xy_octave_up"| modeB

    rawAdd -->|"raw_signal"| cMul["×"]
    cSum["Σ"] -->|"carrier_level"| cMul
    cProd["×"] -->|"carrier_product"| cSum
    envOut -->|"envelope_output"| cProd
    cAmt(["carrier_assign"]) -->|"carrier_assign"| cProd

    rawAdd -->|"raw_signal"| mMul["×"]
    mLvl["+"] -->|"modulator_level"| mMul
    mKnob(["modulator_amplitude"]) -->|"modulator_amplitude"| mLvl
    mSum["Σ"] -->|"modulator_sum"| mLvl
    mProd["×"] -->|"env_mod_product"| mSum
    envOut -->|"envelope_output"| mProd
    mAmt(["mod_assign"]) -->|"mod_assign"| mProd

    cMul -->|"carrier_signal"| carrierOut(["carrier_signal (to voice/master mix)"])
    mMul -->|"modulator_signal"| modZ["z⁻¹"]
    modZ -->|"previous_modulator_signal"| rm1
    modZ -->|"previous_modulator_signal"| rm2
```

The single-operator view expands the processing inside operator `j`; only its
carrier signal leaves for voice/master mixing (shown in the overview). Boxed
`select` nodes choose by `PitchReference` (`refSel`) or `coordinate_mode`
(`modeBase`, `modeRes`, `modeB`); `z⁻¹` boxes are one-sample delays.

`base_pitch` is knob-only: in Tune/Octave mode `base_pitch = reference_pitch +
tune_pitch`; in X/Y mode `knob_x = -266 + xy_positions[0]*532` and `knob_y =
-266 + xy_positions[1]*532` are added to the blend-0 reference point and
inverse-mapped. `result_pitch` is the post-modulation pitch: in Tune/Octave
`result_pitch = base_pitch + first_modulation`; in X/Y `result_pitch` and the
X/Y blend come from `point_to_pitch(ref_point + (knob_x + first_modulation),
ref_point_y + (knob_y + second_modulation))`. `Operator(source)` reads
`source`'s knob-only `base_pitch` (`srcKnobBase` above, equal to the
source's `base_pitches` snapshot value / empty-circle pitch), never `source`'s
`result_pitch`. Chained operator references therefore accumulate knob offsets
transitively and `first_modulation[source]` never leaks into dependents.

`point_to_pitch` computes `radius = hypot(x, y)`, `residue = (π/2 -
atan2(y, x))*12/(2π)` modulo 12 (`rem_euclid`), `turns` via seam-tolerant
`floor` (snapping to `round` within f32 seam tolerance, choosing blend 0 at
seams), `pitch = residue + turns*12`, `blend = clamp((-64 + radius - pitch)/12,
0, 1)` (and `(-64, 0)` at the origin). `pitch_to_frequency` caps pitch at 123
and uses the 129-entry integer LUT with `1 + frac*0.05945483` factor for
offsets -64..=64 and `440 * 2^((frequency_pitch - 69)/12)` otherwise. `hzLim`
clamps oscillator `frequency_hz` to `0..=0.245 * sample_rate_hz`. The `sin`
boxes run on the 2048-entry linear-interpolated LUT (`lower = lower0 +
frac*(lower1-lower0)`, `upper = upper0 + frac*(upper1-upper0)`) reading `phase`
before the phase accumulator update (`raw_signal = lower_signal +
octave_up*(upper_signal - lower_signal)`). On consecutive sounding X/Y samples a
spiral-turn seam wrap (result_pitch jump ~±12 st with opposite octave_up wrap)
rescales the shared phase by `fract(phase*2^turn_delta)` to keep the sounding
sine phase continuous without resetting phase or routing history. `z⁻¹` on `modulator_signal` stores
current modulator signals after all operators are computed for the sample,
giving every operator route (including self-feedback) exactly one sample of
delay; history is cleared on note-on/steal/retire/reset.

Tune/Octave and X/Y base controls are separate host-controlled knob values.
Switching modes recalls that mode's values without transferring normalized
positions or overwriting automation. Tune/Octave and X/Y keep separate
envelope and operator modulation amounts and assignment flags; the destination
operator's mode selects which pair applies, in its own destination units.
Consequently, switching modes can change the assignment effects, resolved
`result_pitch`, and sound, while `base_pitches` and `Operator(source)` references
use the mode's knob positions. An X/Y reference pitch below the spiral center
(-64 st) has no blend-0 spiral point: static configurations (checked across MIDI
pitches 0..=255 at pitch-config update) are rejected atomically with editor
feedback. Per-sample resolution failures (such as non-finite own-modulation
input) hold the voice's last resolved pitches. The spiral's filled dot and
off-scale indicator show `result_pitch` and effective `octave_up`; its hollow
circle shows `base_pitches` (knob-only `base_pitch`) and knob blend.

These paired pitch coordinates describe the current sine kind's pitch
resolution, not a universal destination limit. Routing and assignment storage
is keyed by destination identity, and each operator kind declares its own
active destinations.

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

Separate oscillator generation and carrier mixing. Add four reusable ADSR
envelope sources, independent of their destinations.

**Status: Complete.** Envelope sources, per-voice playback state,
assignment weights, and the amplitude-source contract have been fully
implemented and validated.

#### Approved envelope contract

- There are four shared envelope parameter sets, `env_param_0` through
  `env_param_3`, each an `EnvParam` with attack, decay, sustain, and release
  (`A`, `D`, `S`, `R`). Attack, decay, and release are linear durations in
  seconds in 0.001..=10; sustain is a level in 0..1. The DSP component also
  accepts zero-duration stages, which complete immediately.
- All four parameter sets default to A=0.005 s, D=0.1 s, S=0.7, R=0.1 s. The
  settings and the four operators' assignment sets are shared host parameters;
  each of the 16 voices has independent playback state for every envelope.
- Each operator has separate carrier (-1..=1) and modulator (-1..=1)
  assignments for each envelope. Each voice advances each envelope once per
  sample. Contributions sum without clamping; a zero amount contributes nothing.
- Note-on starts each voice's envelopes at zero. Note-off begins release from
  the current level. Voice stealing and reset clear the voice's envelope
  state. Durations remain time-based across sample-rate changes. Parameter
  and assignment changes take effect at the next audio block boundary and do
  not retrigger an envelope.
- Envelope 0 to operator 0 carrier defaults to 1; all other assignments and
  modulator knobs default to 0. No note means silence. Velocity scaling and
  the 5 ms steal fade remain unchanged. Retire a released voice after all
  envelopes assigned to either destination finish, or immediately if none
  are assigned.
#### Operator signal foundation boundary

The four-operator signal foundation keeps independent oscillator and pitch
state per voice, and the existing per-voice velocity and note fade/release gain
is applied after carrier summing. Independent carrier and modulator levels
multiply the raw signal without a shared shaping stage.

**Acceptance criteria**

- `carrier_level = sum(envelope_output * carrier_assignment)` and
  `modulator_level = modulator_knob + sum(envelope_output * modulator_assignment)`.
- `carrier_signal = raw_signal * carrier_level` and
  `modulator_signal = raw_signal * modulator_level`; the final synth signal
  is the sum of operator carrier signals before master volume.
- Either envelope can be reused by multiple operators without advancing
  its per-voice state more than once per sample.
- The fixed two-source, four-operator, 16-voice capacities; signed weighted
  envelope sums; zero contribution for unassigned sources; invalid
  assignments; and deterministic assignment changes are covered by tests.
- Tests cover ADSR stage timing and boundaries, retrigger, release, reset,
  stealing, sample-rate changes, multiple assignments, and independent
  per-voice state.
- Defaults sound on note-on and remain silent without notes; assigned sources
  preserve velocity scaling and the 5 ms fade-in after voice stealing.

#### Increment 2 integration validation

Review of Increment 2 acceptance criteria:

- [x] Independent raw/carrier/modulator signal paths and envelope sums:
  DSP and engine tests verify both destinations.
- [x] ADSR timing, retrigger, release, and per-voice state: envelope tests
  cover stage durations, zero-duration stages, note-on retrigger, note-off
  release, and voice stealing.
- [x] Multi-operator assignment, signed weights, and zero-sum behavior:
  engine tests verify multiple assignments and amplitude weighting.
- [x] Real-time safety and sample-rate changes: assignment state uses
  preallocated per-voice arrays; no allocations occur in audio processing.
  Engine tests verify 8 kHz and 48 kHz with multiple operators and sources.
- [x] Default assignments produce an enveloped note, not a continuous drone.
- [x] Velocity scaling and 5 ms fade preserved: engine and voice tests confirm
  velocity multiplication and fade-in after stealing remain intact.



### 3. Operator modulation matrix and feedback

Add the operator routing matrix and modulator signal path. Use the same
extensible routing model for future modulation sources, while retaining
explicit processing semantics for audio-rate operator signals and
envelope amplitude assignments.

**Acceptance criteria**

- Any operator can route to any operator, including itself; route amounts for
  the current sine kind's selected pitch-coordinate destinations are finite
  floats in destination units
  (Tune -128..=128 semitones, Octave -1..=1, X/Y -532..=532 semitones).
- `modulator_signal = raw_signal * modulator_level`; each destination's
  active pitch-coordinate offsets are separate sums of incoming previous-sample
  modulator signals multiplied by route amounts in destination units, applied
  directly (no further scaling).
- All routes use exactly one sample of delay, permitting arbitrary cycles and
  self-feedback with deterministic results.
- Modulator amplitude is a host-controlled value in -1..=1,
  default 0. `result_pitch` remains the semitone sum; frequency conversion
  uses the approved upper pitch and oscillator limits below.
- Tests verify signed route scaling and sums, pitch conversion limits,
  feedback, and cyclic routing.
- Routing and source history use preallocated storage and do not allocate or
  block in audio processing.

#### Increment 3.1 control and numerical contract

- Each operator's `modulator_amplitude` is a linear host control in
  -1..=1, default 0. A non-finite or out-of-range update is
  rejected, and the last valid value remains active.
- Each routing matrix is indexed `[source][destination]`. Tune, Octave, X and Y
  amounts are in destination units and default to 0. The sign controls route polarity;
  the source `modulator_signal` is already signed.
- Route and modulator-amplitude changes, including host automation, take
  effect at the next audio block boundary for all active voices. They do not
  reset voice history. A changed route uses the source's immediately preceding
  sample on the first sample of the new block.
- A matrix update is atomic. If any amount is non-finite or outside its destination range,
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
- With two modulator assignments in -1..=1 and a knob in
  -1..=1, `modulator_signal` can reach -3..=3. Four signed
  incoming routes can sum to modulation in -768..=768 semitones. Carrier
  levels can reach -2..=2; mixed audio is not limited. These bounds describe
  modulation only; the
  unbounded finite tuning range means there is no global `result_pitch`
  bound.
- Each voice initializes previous-sample history to zero. Clear it on
  note-on/retrigger, voice stealing, voice retirement, reset, and sample-rate
  reset. Preserve it through release and block boundaries. Every route,
  including self-feedback, continues to use exactly one sample of delay.

Representative acceptance examples:

- `tune[0][1]` is operator 0 to operator 1 Tune. A previous source signal of
  +2 routed at +0.5 contributes +1 semitone; a route of -0.5
  contributes -1. Multiple contributions sum with envelope Tune contributions
  (`route_sum + envelope_sum`) and are added to the destination's knob-only
  `base_pitch` to compute its `result_pitch`.
- For destination 2, previous signals of +2 and -2 with Tune route
  amounts `tune[0][2] = 0.5` and `tune[1][2] = 0.25` contribute +1 and -0.5,
  respectively. The total modulation is +0.5 semitones.
- A self-route reads zero history on the first sample after note-on. On each
  later sample it uses the preceding sample's signal. A two-operator cycle
  follows the same rule and does not depend on operator evaluation order.
- An operator reference reads the referenced operator's knob-only `base_pitch`
  before envelope and route assignments (the empty-circle pitch), not its
  modulated `result_pitch`.
- An invalid matrix update reports an error, retains the last valid matrix,
  and does not silence otherwise valid audio. Extreme finite pitch conversion
  follows the 123-semitone and shared oscillator-frequency limits above.

#### Increment 3.3 plugin integration evidence

- [x] Exposed 16 Tune routes, 16 Octave routes and four normalized modulator
  amplitudes as zero-default host parameters (X/Y routes were added in
  section 11).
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
  in 0..=1 with default 0. Blend first and use that raw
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
  or another operator's base pitch), semitone tuning, modulator amplitude, and
  octave blend. Carrier levels are controlled by envelope assignments.
- [x] Reference and tuning controls are host parameters;
  existing modulator-amplitude and octave-blend parameters are reused.
  Defaults preserve the existing sound, and new parameter values round-trip
  through the available host-state facilities.
- [x] The host tuning controls use the agreed -64..=64 semitone range. The
  engine-side tune contract remains any finite semitone value, without a fixed
  numeric bound.
- [x] Valid reference, tuning, and assignment changes apply to active voices at
  the next block boundary without resetting phase or routing history. Invalid
  or cyclic reference configurations retain the last valid engine setting and
  display editor feedback.
- [x] The resizable editor keeps all four operator panels accessible, and the
  controls follow host parameter changes and restored values.

### 5.2 Routing and assignment editor

Extend the editor with controls for envelope assignments and operator
routing. Keep GUI state access behind explicit parameter/control interfaces;
do not expose mutable DSP state to the editor.

**Status: Complete.**

**Acceptance criteria**

- [x] A labeled modulation matrix has operator and envelope source rows,
  and carrier, modulator, Tune and Octave columns for each operator.
  Operator Tune and Octave cells include self-feedback; envelope cells use
  destination-specific signed assignments. Unsupported cells remain empty.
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
  The selected voice's effective `octave_up` is a radial offset of up to one
  turn, and is also used for the audio crossfade. The display offset itself
  does not alter the DSP pitch.
- Keep the displayed pitch range fixed at -64..=190 semitones. Preserve actual
  DSP pitches outside that range and show clear off-scale indicators; finite
  extreme values must never create invalid geometry.
- The dataflow diagram reflects the actual routing delay, independent envelope
  destinations, oscillator blend, carrier summing, and final output path.

The diagram reflects one-sample routing, tune and octave envelope assignments,
the shared-phase oscillator blend, independent carrier and modulator paths,
and voice and master mixing.

### 7. Envelope tune and octave assignments

**Status: Complete.**

- Both envelopes have signed, zero-default tune and octave assignments for
  each operator, exposed through the host and the scrollable matrix.
- Per-voice tune contributions apply to each operator's own `result_pitch`
  (`base_pitch + first_modulation`) and do not propagate through acyclic
  base-pitch references; operator references read knob-only `base_pitch`.
  Octave contributions are summed and clamped to 0..=1 before
  oscillator blending; the spiral displays the selected voice's effective
  blend, retaining it after the voice ends.
- Changes preserve envelope, oscillator and routing history, apply at block
  boundaries, and do not overwrite host knob values. Release waits for every
  envelope assigned to any destination.

### 8. Oscilloscope view

**Status: Complete.**

- A small Main-tab panel plots a 1024-sample window of a source chosen from a
  dropdown: the raw oscillator output (before envelope and carrier/modulator
  levels) of any operator in the most recently started voice, or the master
  output after master volume. Operator sources are silent once that voice ends.
- The audio thread writes into a preallocated lock-free ring buffer; the editor
  only reads copies. The window starts at the latest rising zero crossing, or
  at the newest samples if there is none. The selected source is editor-only
  state, not a plugin parameter.

### 9. Operator coordinate systems

**Status: Integrated; final validation in progress.**

Shared forward/inverse spiral geometry is used by both the visualization and
the DSP-independent coordinate resolver. Host controls provide separate
Tune/Octave and X/Y knob values per operator; switching modes recalls the
selected pair. Modulation amounts are in destination units and separate per
mode (see section 11). Effective references are
tracked at block boundaries in the engine, published through the bounded
editor snapshot, and never written back to host parameters.

**Completed implementation and regression criteria**

- [X] Add a per-operator Tune/Octave versus X/Y selector. Each mode retains its
  own host-controlled knob values; switching recalls the active mode without
  transferring normalized positions or overwriting host automation. (Section
  11 later separated the Tune/Octave and X/Y envelope/operator assignments and
  their assigned-zero flags.)
- [X] Use shared semitone geometry with X right, Y up, and each axis spanning
  -266..=266. Resolve X/Y relative to MIDI, operator, or Spiral center by
  mapping the reference to its blend-0 spiral point, adding X/Y there, and
  inverse-mapping the result. Do not clamp resulting pitch to the
  display range or inscribed disk; retain the pitch-123 frequency cap, bounded
  blend, and off-scale display.
- [X] Add the Spiral center reference and allow explicit selection in
  Tune/Octave, including finite pitches below -64. Entering X/Y maps Constant
  60 to center; returning to Tune/Octave maps center to Constant 60. Other
  references remain unchanged, and the same engine transition handles editor
  gestures and host automation with no editor open.
- [X] Resolve host-state behavior without callback parameter writes. Center
  was appended to the existing reference enum, new coordinate parameters were
  appended, and the derived effective reference is visible in the atomic
  snapshot. Host parameter state reloads the selector, both value pairs,
  assignments, and reference; assignment sound/automation and normalized
  pitch-reference automation from older builds are not migrated.
- [X] Superseded by section 11: shared normalized Tune/X and Octave/Y
  assignment amounts became separate amounts in destination units.
- [X] Apply envelope and previous-sample operator contributions per voice to
  the selected slots to compute `result_pitch` through the validated reference
  graph, while resolving knob-only `base_pitch` and `Operator` reference pitches
  without slot contributions (section 13). Block-boundary updates preserve
  one-sample history, phase continuity, finite checks, and real-time behavior;
  derived values never overwrite host controls.
- [X] Update operator panels, pitch-reference selection, dynamic matrix labels,
  assignment mini-knobs, and validation feedback while retaining host gestures
  and assignment flags.
- [X] Add geometry, seam, full-span scaling, state round-trip, host automation,
  bidirectional mode-switching and retained-value, shared-assignment,
  reference-transition, off-scale/sub-center, feedback, and overlapping-voice
  regressions. Seam inverse mapping selects blend 0.
- [X] Update feature requirements, signal-flow diagrams, and user
  documentation, including the intentional legacy assignment-scaling
  compatibility change.
- [X] Run formatting, full tests, Clippy/checks, realtime allocation
  tests, and supported Truce build/validation.

### 10. Reference-relative Cartesian X/Y

**Status: Implemented.**

X/Y offsets are now measured in spiral space from the selected reference
instead of being converted to a pitch offset on a virtual spiral.

- [X] For each voice, map the reference pitch to its spiral point with blend 0,
  add knob X/Y (for knob-only `base_pitch`) or modulated X/Y (for `result_pitch`
  and effective blend), and inverse-map. X=Y=0 with zero modulation starts at
  the reference (MIDI 69 starts near (-133, 0); X=10 gives
  (-123, 0)); Spiral center remains absolute. The display and DSP share this
  geometry.
- [X] Preserve modulation scaling, reference-graph validation, host
  parameters, off-scale handling, and allocation-free per-sample processing.
- [X] Define unmappable references (below -64 st): static configurations are
  rejected atomically with the editor feedback. References use knob-only
  pitches, so source modulation cannot make a reference unmappable at run time;
  per-sample resolution failures (for example non-finite own modulation) hold
  the voice's last resolved pitches.
- [X] Add horizontal/vertical movement, modulation, MIDI/operator/Spiral
  center reference, seam, and unmappable-reference tests.
- Not changed: seam (blend 0) and center behavior. Remaining limitation:
  an X/Y operator cannot reference an operator whose knob-only `base_pitch`
  (empty-circle pitch) lies below -64 st.

### 11. Destination-unit modulation amounts

**Status: Implemented.**

Route and envelope assignment amounts are applied directly in the destination's
units instead of being normalized to -1..=1 and scaled by a knob span:

```text
base_pitch   = reference_pitch + tune_pitch                 (knob-only)
result_pitch = base_pitch + Σ(previous_modulator_signal × route_amount)
                          + Σ(envelope_output × assignment_amount)
```

- [X] Tune route and envelope assignment amounts span -128..=128 semitones with
  0.01-semitone editor steps (host automation stays continuous). Octave amounts
  keep -1..=1; X and Y amounts keep the existing full spans of -532..=532
  (editor steps of 0.1).
- [X] Tune/Octave and X/Y modes have separate host parameters (32 route and 32
  envelope-assignment parameters each for X and Y) and separate persisted
  assignment flags. Each mode keeps its own amounts when switching, and the
  destination operator's mode selects which pair modulates it.
- [X] Host-visible ranges and units match the editor: Tune, X and Y amounts are
  in semitones. Matrix and assignment mini-knobs use the active mode's range
  and steps.
- [X] One-sample operator feedback, per-voice modulation, Cartesian X/Y
  behavior, audio-thread safety, and carrier/modulator assignments are
  unchanged. Compatibility with earlier unreleased parameter values and saved
  states is not provided.
- [X] Tests cover host ranges and units, editor steps, modulation scaling,
  mode switching, separate assignments, and state round-tripping.

### 12. Extensible operators and modulation destinations

**Status: Complete.**

The four-operator sine path now uses bounded generation and destination
contracts. Its Tune/Octave and X/Y pairs remain the sine kind's active pitch
coordinates, not a limit on the destination model. No user-facing additional
kind, wavetable, noise generator, or new sound is included in this increment.

**Acceptance criteria**

- [x] Preserve the current sine operator's audio and control behavior:
  Tune/Octave and X/Y modes, references and validation, coordinate mapping,
  carrier/modulator paths, per-voice envelopes, one-sample feedback, reset,
  voice stealing, and block-boundary updates. Do not change host-controlled
  base values or overwrite them with modulation results.
- [x] Introduce a testable operator-generation boundary suitable for multiple
  implementations. Prefer a bounded enum or static dispatch where appropriate;
  keep voice state preallocated. Do not assume every future kind has a pitch,
  but do not implement or define an unpitched kind in this increment.
- [x] Represent modulatable destinations with stable typed identities and
  shared metadata for their units, base and amount ranges, editor steps,
  supported sources, and final destination-specific processing. Use those
  identities consistently across routing and editor bindings; do not rely on
  two generic coordinates as the only possible destinations.
- [x] Use a bounded routing and assignment representation that can accommodate
  additional destination identities without duplicating a separate
  destination-specific summation path. Preserve independent amounts and
  assigned-zero flags for Tune, Octave, X and Y, including inactive modes.
  Remove the current single-`u64` operator-flag capacity restriction.
- [x] Keep destination-specific, host-visible parameter identities, units and
  ranges aligned with the editor. A generic internal slot must not reuse one
  host parameter for unrelated controls with different units or meaning.
  Preserve existing host parameter IDs, values, automation, and state
  round-tripping in this behavior-preserving refactor. Static declarations,
  generated declarations, and any Truce constraints must be evaluated against
  the installed framework; a macro is optional.
- [x] Use the shared destination definitions in the matrix and assignment
  popup, retaining current drag/drop, mini-knobs, mode selection and host
  gestures. Maintain explicit GUI-to-parameter and audio-to-GUI boundaries.
- [x] Add focused tests for destination identity and metadata, independent
  routing from operator and envelope sources, mode changes, assigned-zero
  persistence, and host state/automation. Exercise the new boundary with
  existing sine controls and a small test-only distinct destination or
  generator, without introducing a user-facing new kind.
- [x] Run formatting, relevant DSP and host integration tests, and the
  real-time allocation guard under polyphonic load. Confirm existing sine
  renders and one-sample feedback remain unchanged; investigate regressions
  rather than silently accepting changed sound.

#### Increment 12 implementation summary

- `Generator` is a bounded enum with inline voice state and static dispatch;
  `OperatorGenerator` defines the common signal/reset contract and
  `PitchedOperatorGenerator` makes pitch an opt-in capability.
- `DestinationId` and `DestinationMetadata` provide stable production
  destination identities and shared metadata; `OperatorKind` declares each
  kind's active, pitch, and matrix destinations.
- `OperatorRoutingMatrix` and `EnvelopeConfig` use destination-major amounts
  and typed accessors with a shared `weighted_sum`; coordinate contributions
  preserve the `route_sum + envelope_sum` floating-point grouping.
- `AssignmentFlags` is a 192-bit inline release store replacing three `u64`
  masks. The pre-release state key change is flags-only: old flag keys are not
  migrated, so old assigned-zero marks load unassigned (as permitted by the
  pre-release saved-state policy at lines 39-40). Host parameter IDs, values,
  automation, and parameter state remain preserved.
- `src/plugin/bindings.rs` is the shared host amount/base mapping for block
  readers and editor bindings; destination-driven matrix and assignment
  controls retain the existing 96-knob matrix.
- Unit tests exercise test-only `Generator::Pulse` and
  `DestinationId::PulseWidth` without host parameters or GUI presence, plus
  round-tripping 80 supported operator assignment flags.
- `tests/baseline_golden.rs` and
  `tests/fixtures/baseline_c8e1fec.txt` pin the bit-exact sine behavior
  captured from `c8e1fec`.

#### Increment 12 integration validation

Review of Increment 12 acceptance criteria (verified on code commit `1ae6c70`;
all subsequent changes are this documentation record only):

- [x] Sine audio and control behavior unchanged: `tests/baseline_golden.rs`
  matches 10 scenario render and pitch-snapshot bit hashes and the 205-parameter
  ID/order/range/default/unit fingerprint captured on `c8e1fec`. An independent
  review pass confirmed all eight acceptance criteria with no open findings.
- [x] Formatting, checks, tests, and real-time guard: `cargo fmt --all -- --check`,
  `cargo check --locked`, `cargo clippy --locked` (0 warnings; `--all-targets`
  shows only 3 pre-existing warnings in `src/dsp/envelope.rs`,
  `src/dsp/operator_pitch.rs`, and `src/gui/operator_panel.rs`), and
  `cargo check --locked --benches` pass. `cargo test --locked` passes 294 tests
  (1 ignored fixture writer); `cargo test --locked --features rt-paranoid`
  passes 293 tests (1 ignored) with the real-time allocation guard active.
  Existing size and heap budget constants are unchanged and pass.
- [x] Truce build checks: `cargo truce doctor` (exit 0) and
  `cargo truce build --clap --vst3` pass, producing `target/bundles/OrbitFM.clap`
  and `target/bundles/OrbitFM.vst3`. External `pluginval` and `clap-validator`
  binaries are not installed on this machine, so external validator runs were
  not performed. Truce 6.3 derive/params/custom-state sources were inspected to
  verify hash-based field-name IDs, flat field declarations, and `StateField`
  persistence behavior.
- [x] Approved release A/B benchmark vs merge-base `02053b6` (`origin/develop`
  `fbcb10d`): `0 regressed, 4 improved; memory changed: False; callback
  allocation regression: False`. `heavy_tune_feedback_16_b64` improved -9.9%,
  `xy_modulated_16_b64` -13.74%, `env_pitch_mod_16_b64` -9.6%, and
  `midi_automation_stress_b64` -9.05%; the other 9 scenarios are `Unchanged`.
  All five memory metrics are `Unchanged` (heap -16 B, params -16 B, engine
  +128 B, plugin struct +128 B within the 256 B tolerance). Conditions:
  rustc 1.100.1, `target-cpu=x86-64-v3`, pinned logical core 0, 8 interleaved
  pairs, active power plan Balanced (script power-plan warning present).
  Report: `target/bench-results/compare-20261230-001122/summary.md`.
  The run used `origin/develop`'s plain-snapshot `bench.ps1` with per-side Cargo
  target directories (`target-base`/`target-head`) because unmodified shared
  `target/` builds on `5dc5050` reused the base `perf-bench.exe` for candidate
  (verified by identical executable SHA256 hashes and base struct sizes).
  Build-directory isolation only; scenarios, thresholds, and statistics were
  untouched, script files were restored afterwards, and `dirty=1` on the
  candidate label reflects that temporary script staging alone. Earlier A/B
  iterations caught a real +15-22% CPU regression in the initial destination
  loop, which was fixed and verified by this final comparison.

When a second operator kind is later proposed, first agree on its signal and
control contracts, pitch-reference and spiral behavior if unpitched, source
compatibility, state switching, and host parameters. Implement it as a
separate demonstrable increment rather than treating an example kind as
already approved.

### 13. Operator pitch reference before assignments

**Status: Implemented and verified by tests; approved release A/B benchmark ran
and reported CPU `Regressed` on 5 scenarios (memory/allocation unchanged).
Hot-path regression fix not yet applied (awaiting user decision).**

Reported after Increment 12: when assigning operator 1's output to operator 2's
Tune, sound differed between Case A (op 0 and op 1 share the same pitch reference)
and Case B (op 1 references `Operator(0)` with matching knobs), because op 1
inherited op 0's envelope/route pitch modulation through `states[0].base_pitch`.
Per user direction, an operator reference uses the pitch equivalent of the
referenced operator's **empty-circle marker** on the pitch spiral.

#### Agreed signal contract

- `PitchReference::Operator(source)` sets `reference_pitch` to the referenced
  operator's semitone **knob-only `base_pitch`** (`base_operator_pitches[source]
  .base_pitch`, published as snapshot `base_pitches` for the hollow circle):
  - Never its `result_pitch` or modulated `base_pitch`; never includes radial
    `octave_up` offset.
  - In Tune/Octave mode knob-only `base_pitch = reference_pitch + tune_pitch`.
    In X/Y mode it inverse-maps `ref_point + (knob_x, knob_y)` with zero X/Y
    modulation, where `ref_point` maps `reference_pitch` at blend 0.
  - Reference graph chains (`op2 -> op1 -> op0`) resolve knob-only positions
    transitively in dependency-first `reference_order`. Self-references and
    cycles remain rejected deterministically.
  - Each operator's own envelope and previous-sample operator-route pitch
    modulation applies only to its own `result_pitch` (drives oscillator
    frequency and snapshot `result_pitches` / filled spiral dot and off-scale
    indicator). One-sample `modulator_signal` route delay is unchanged.
  - When an X/Y operator references any pitch, it maps that reference pitch at
    **blend 0** (reference's own octave blend is not used). Static X/Y knob
    references below -64 st are rejected atomically across MIDI pitches 0..=255
    at pitch-config update with editor feedback; per-sample pitch-resolution
    failures (for example non-finite own modulation) hold the voice's last
    resolved pitches.
- Host parameter IDs, ranges, defaults, units, automation, and saved parameter
  state do not change (205-parameter fingerprint unchanged). The sound change
  is limited to `Operator(source)` references whose source knob pitch differs
  from its modulated pitch (and `base_pitch` field semantics, which now mean
  pre-assignment pitch as in `AGENTS.md` §4).

#### Increment 13 implementation summary

- `src/dsp/operator_pitch.rs`: `OperatorPitchState.base_pitch` is knob-only and
  `result_pitch` holds own-modulation pitch (`pitch_to_frequency` uses
  `result_pitch`). `resolve_knob_with_order` resolves knob-only states;
  `resolve_modulated_with_order` takes precomputed `knob_states` and resolves
  only `result_pitch` per operator against `reference_pitch` (for
  `Operator(source)`, `knob_states[source].base_pitch`), avoiding extra
  per-sample `point_to_pitch`/`pitch_to_point` calls.
- `src/engine/mod.rs`: `Voice.next_sample` passes `&self.base_operator_pitches`
  as `knob_states` (kept fresh at note-on and `set_pitch_config` via
  `pitch_config.resolve`) and drives oscillator frequency from
  `operator_pitches[index].result_pitch`. Snapshot `base_pitches` maps
  `base_operator_pitches.base_pitch`, so `Operator(source)` reads the exact
  same semitone value drawn for the source's empty circle.
- Tests updated from superseded post-modulation inheritance: `operator_pitch.rs`
  unit tests, engine `xy_operator_reference_uses_knob_pitch_per_voice_not_source_envelope_tune`,
  `voice_holds_last_resolved_pitches_when_modulated_resolution_fails`,
  `operator_references_use_knob_pitch_not_source_routed_tune`,
  `operator_routes_sum_before_octave_clamp_and_stay_local`, and
  `envelope_tune_stays_local_in_reversed_reference_chain_per_voice`.
- `tests/operator_reference_knob.rs` (plugin integration via `BlockRunner` over
  variable blocks with nonzero event offsets and block-boundary automation):
  Tune Case A/Case B bit-exact audio and per-block `result_pitch` (`f32::to_bits`)
  for MIDI, Constant 60, and knob Tune values with active source envelope and
  route modulation and op 1 to op 2 Tune route enabled; changing only source
  assignments leaves dependent `result_pitch` bit-identical while changing
  source `result_pitch`; X/Y Case A/Case B bit-exact including `Constant60` to
  `Center` mode mapping and Xy-mode source; 4-operator chain vs flat knob sum
  bit-exact; cyclic/self host updates rejected while keeping last valid pitch
  config sounding; polyphonic `assert_realtime_clean` guard coverage.
- Versioned golden fixtures: `tests/fixtures/baseline_c8e1fec.txt` is untouched
  and still pins scenarios 0, 1, 2, 4, 6, 7, 8, 9 bit-for-bit and the 205-parameter
  fingerprint. `tests/fixtures/reference_knob_inc13.txt` pins only scenarios 3
  and 5 (pinned by `EXPECTED_INC13_CHANGED_CASES`). Scenario 3 audio and pitch
  hashes changed; scenario 5 audio hash is unchanged (ops 1 and 2 have zero
  carrier level in that patch) and only its `result_pitches` hash changed.
  The ignored fixture writer only writes the inc13 file and never overwrites
  `baseline_c8e1fec.txt`.

#### Increment 13 validation

- [x] `cargo fmt --all -- --check`, `cargo check --locked`, `cargo clippy --locked`
  (0 warnings), `cargo clippy --locked --all-targets` (only the 3 pre-existing
  warnings in `src/dsp/envelope.rs`, `src/dsp/operator_pitch.rs`,
  `src/gui/operator_panel.rs`), and `cargo check --locked --benches` pass.
- [x] `cargo test --locked` passes 303 tests (1 ignored fixture writer) and
  `cargo test --locked --features rt-paranoid` passes 302 tests (1 ignored),
  including allocation/memory/size budgets and the new `rt-paranoid`
  polyphonic reference-chain test. Struct sizes are unchanged.
- [x] `cargo truce doctor` (exit 0) and `cargo truce build --clap --vst3` pass,
  producing `target/bundles/OrbitFM.clap` and `target/bundles/OrbitFM.vst3`.
  External `pluginval` and `clap-validator` binaries are not installed on this
  machine, so external validator runs were not performed.
- [x] Approved release A/B benchmark (`scripts/bench.ps1 -Mode Compare`) ran to
  completion (`exit 0`) vs merge-base `f2d6c85` (`origin/develop`): script
  summary `5 regressed, 0 improved; memory changed: False; callback allocation
  regression: False`. Environment: rustc 1.100.1, `target-cpu=x86-64-v3`, pinned
  logical core 0, 8 interleaved AB/BA counterbalanced pairs, thresholds 5% and
  2% noise floor. Active Windows power plan was **Balanced**; script emitted
  `WARNING: Power plan does not look like High/Ultimate Performance. Plug into AC
  power and use a High Performance plan for cleaner wall-time numbers.` (power
  plan left unchanged). Candidate label `dirty=1` reflects only temporary
  benchmark-script staging from local `agent/bench-target-isolation` (`e1a091b`,
  pure target-dir helper additions; statistics/thresholds/scenarios untouched,
  86/86 self-tests passed first); Rust source, `Cargo.toml`/`Cargo.lock` and
  harness matched commit `0637522` exactly. Script files were restored to
  `HEAD` afterwards (`git status` clean). Per-side Cargo target dirs were used
  and `base-perf-bench.exe` / `candidate-perf-bench.exe` SHA256 hashes were
  verified distinct (`5C795C07...` vs `98DDB1C3...`). Report:
  `target/bench-results/compare-20261230-202611/summary.md`.
  CPU table (base -> candidate core %, paired delta, verdict): `idle_b64` 0.106
  -> 0.112 (+6.53%, Regressed), `idle_b128` 0.074 -> 0.081 (+9.49%, Regressed),
  `idle_b256` +3.04% (Unchanged), `idle_b512` +3.24% (Unchanged), `voices1_b64`
  +1.71%, `voices4_b64` +1.6%, `voices8_b64` +1.45%, `voices16_b64` +1.71%,
  `voices16_b256` +1.87% (all Unchanged), `heavy_tune_feedback_16_b64` 3.417 ->
  3.829 (+12.09%, Regressed), `xy_modulated_16_b64` 16.033 -> 15.594 (-2.61%,
  Unchanged), `env_pitch_mod_16_b64` 3.41 -> 3.826 (+12.32%, Regressed),
  `midi_automation_stress_b64` 3.533 -> 3.953 (+11.99%, Regressed).
  Per-pair deltas were tightly clustered and AB/BA order-symmetric for
  `heavy_tune_feedback` (odd AB median +12.4%, even BA median +12.1%),
  `env_pitch_mod` (+12.5% / +12.3%), and `midi_automation_stress` (+11.9% /
  +12.0%), whereas idle scenarios varied widely (+2% to +14%). Memory and
  allocations all unchanged: `heap_bytes_per_instance` 119472 -> 119472 (0 B),
  `size_of_params_bytes` 35680 -> 35680 (0 B), `size_of_engine_bytes` 6960 ->
  6960 (0 B), `size_of_plugin_struct_bytes` 7032 -> 7032 (0 B), `process_alloc`
  0 calls / 0 bytes on every scenario. Plausible code-level cause (hypothesis,
  not yet verified by profile): `resolve_modulated_with_order` calls non-`#[inline]`
  `resolve_reference_pitch` per operator per sample and initializes `states` by
  copying `*knob_states` plus indexing through pointer `knob_states` instead of
  SROA stack-local array initialization used previously.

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

### 14. X/Y spiral-seam phase-continuous handoff

**Status: Implemented; code/test validation and versioned fixture verified below; approved release A/B benchmark completed on clean candidate `569cb2d` (dirty=0) vs merge-base `59820aa` (`origin/develop`): Summary: 0 regressed, 2 improved; memory changed: False; callback allocation regression: False.**

Root cause: at a spiral turn seam, `point_to_pitch` switches representation
between `(P, ~1)` and `(P+12, 0)`. The frequency matches (`2*f(P) = f(P+12)`
below the pitch-123 cap), but the shared-accumulator phase of the upper
`sin(2*phase)` versus the lower `sin(phase)` differed, producing a waveform
step and an audible click. The user chose "Spire phase handoff only" (no
parameter smoothing).

Contract:

- On consecutive sounding X/Y samples with a spiral-turn seam wrap, rescale
  the shared phase only: `phase <- fract(phase * 2^turn_delta)`.
- `result_pitch`, `octave_up`, `base_pitch`, `point_to_pitch`, the pitch cap,
  the 205 host parameters/fingerprint, and snapshots are unchanged.
- Routing history and the one-sample delay are preserved.
- Tune/Octave operators, non-crossing X/Y behavior, mode entry, note-on, voice
  stealing, and reset behavior are unchanged.
- No smoothing was added.
- `Voice` and `SynthEngine` struct sizes are unchanged (384 B; 7,624 B debug /
  7,600 B release — verified equal to the HEAD baseline).
- Zero heap allocation in process.

Implementation:

- `src/dsp/oscillator.rs`: `remap_phase_for_turns` rescales the shared phase
  via `fract(phase * 2^turn_delta)` (non-finite fallback 0.0), plus unit tests.
- `src/dsp/generator.rs`: `SineGenerator::remap_phase_for_turns` forwards to
  the oscillator.
- `src/engine/mod.rs`: `pitch_flags` packing, `xy_sounding_mask`,
  `xy_pitch_pending_mask`, deferred X/Y state in `set_block_config_pitches`,
  and phase remap before `next_blended_sample`.
- Tests in `src/dsp/oscillator.rs`, `src/engine/mod.rs`, and `src/lib.rs`.
- `tests/baseline_golden.rs` layers versioned fixtures with precedence
  Increment 14 > Increment 13 > `baseline_c8e1fec.txt`. The new
  `tests/fixtures/xy_spire_inc14.txt` pins only scenario 3
  (`EXPECTED_INC14_CHANGED_CASES = [3]`) and asserts that all non-audio fields,
  including `pitch_fnv64`, match its prior fixture. Historical
  `baseline_c8e1fec.txt` and `reference_knob_inc13.txt` remain untouched;
  `write_inc13_changed_fixture` refuses to overwrite Increment 13 after the
  Increment 14 change. The 205-parameter host fingerprint is unchanged.

TDD / regression evidence (measured in temporary copies toggling only the
remap call):

- Maximum second-difference peaks, pre-fix -> post-fix:
  - engine outward X/Y crossing: 1.4726424 -> 0.06520754
  - engine inward X/Y crossing: 1.1134982 -> 0.0821324
  - per-sample modulated crossing: 1.4381231 -> 0.021088064
  - plugin block-boundary crossing: 0.900143 -> 0.024993658
  - All four assert `< 0.35`; without the remap all four fail.
- Scenario 3 was rendered for 24,000 samples in exact archive exports of
  origin/develop `59820aa` and HEAD `968d885`, using one-frame blocks for the
  trace. It crosses the X/Y seam 25 times at samples
  178, 238, 1782, 1842, 3386, 3446, 4990, 5050, 6594, 6654, 8198, 8258,
  9802, 9862, 11406, 11466, 13010, 13070, 14614, 14674, 16218, 16278,
  17822, 17882, and 21390. Across all 24,000 samples, `result_pitch` and
  `octave_up` were bit-identical (zero mismatches); the pitch hash stayed
  `2442ae0e4ea0c889` while audio changed from
  `bfaec6a669557639` to `46aa596021cafa9e`.
- Scenario 3 maximum second difference in ±4-sample seam windows was
  1.663009584 -> 0.000992656; maximum fourth difference in those windows was
  4.987962127 -> 0.001522362. The overall fourth-difference maximum across
  the 24,000-sample render was 4.987962127 -> 0.003079757.
- Struct sizes before/after: `Voice` 384 B / 384 B; `SynthEngine`
  7,624 B debug / 7,600 B release unchanged.

Validation:

- `cargo fmt --all -- --check`: exit 0.
- `cargo check --locked`: exit 0.
- `cargo clippy --locked`: exit 0; 0 warnings.
- `cargo clippy --locked --all-targets`: exit 0; 3 existing warnings in
  `src/dsp/envelope.rs`, `src/dsp/operator_pitch.rs`, and
  `src/gui/operator_panel.rs`.
- `cargo test --locked`: exit 0; 9 test-result groups, 316 passed, 0 failed,
  2 ignored.
- `cargo test --locked --features rt-paranoid`: exit 0; 9 test-result groups,
  315 passed, 0 failed, 2 ignored.
- `cargo truce doctor`: exit 0; diagnostics completed. It reported missing
  optional `pluginval` and `clap-validator` binaries (plus unavailable
  platform-specific/optional packaging validators and tools).
- `cargo truce build --clap --vst3`: exit 0; built
  `target/bundles/OrbitFM.clap` and `target/bundles/OrbitFM.vst3`.
- `cargo truce validate --all`: exit 1 because `pluginval` and
  `clap-validator` are not installed; output ended
  `Validation incomplete - could not run: VST3 (pluginval not found).`
  followed by `Error: validation incomplete (1 skipped)`.
- Supplemental `cargo truce status`: exit 1; this command is macOS-only and
  reports that its scanned `/Library/Audio/Plug-Ins/...` directories are
  Apple-specific on Windows.
- A/B benchmark: `scripts/bench.ps1 -Mode Compare` completed on the clean
  `569cb2d` candidate vs `59820aa`; Summary: 0 regressed, 2 improved; memory
  changed: False; callback allocation regression: False. Full results are
  recorded below.

#### Increment 14 A/B benchmark

- Command: `scripts/bench.ps1 -Mode Compare`, using defaults: 8 AB/BA pairs
  plus 1 discarded warmup pair, CoreIndex 0, target-cpu x86-64-v3, 5%
  relative threshold and 2% noise floor (noise band = max(2%, IQR/2);
  decision limit = max(5%, noise band)).
- Base: 59820aa - Merge branch 'agent/operator-knob-pitch-reference' into develop
- Candidate: 569cb2d (agent/fix-xy-spiral-clicks, dirty=0)
- Environment: rustc 1.100.1 (20ddd0171 2026-11-25), target-cpu x86-64-v3, logical core 0, 8 interleaved pairs (AB/BA counterbalanced)
- CPU: Intel Core Ultra 7 265HX; Windows.
- The `src/bin/perf_bench` harness was unchanged, so no overlay was needed.
- Output: `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bench-results\compare-20261231-160846`
  (`summary.md`:
  `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bench-results\compare-20261231-160846\summary.md`).
- On this exact commit `569cb2d` on a clean tree, `cargo test --locked`
  passed: 316 passed, 0 failed, 2 ignored; `cargo test --locked --features
  rt-paranoid` passed: 315 passed, 0 failed, 2 ignored.
- Active Windows power plan: Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)
- Active Windows power mode overlay: Best performance (ded574b5-45a0-4f42-8737-46345c09c238)
- The warning search found no script warning lines. The Balanced scheme was
  active with the Best performance overlay; the script emitted no power-plan
  warning.

CPU summary (verbatim from `summary.md`):

| Scenario | Core % base | Core % cand | Paired Delta % | p99 us base | p99 us cand | Verdict |
|---|---:|---:|---:|---:|---:|---|
| idle_b64 | 0.113 | 0.109 | -4.04% | 1.8 | 1.8 | Unchanged |
| idle_b128 | 0.083 | 0.079 | -5.08% | 2.8 | 2.8 | Improved |
| idle_b256 | 0.065 | 0.062 | -3.7% | 4.5 | 4.5 | Unchanged |
| idle_b512 | 0.055 | 0.051 | -5.69% | 7.8 | 7.71 | Improved |
| voices1_b64 | 0.265 | 0.266 | +0.95% | 4.11 | 4.45 | Unchanged |
| voices4_b64 | 0.714 | 0.728 | +1.6% | 11.26 | 12.11 | Unchanged |
| voices8_b64 | 1.317 | 1.335 | +1.82% | 21.52 | 20.31 | Unchanged |
| voices16_b64 | 2.538 | 2.553 | +0.7% | 38.38 | 38.43 | Unchanged |
| voices16_b256 | 2.498 | 2.508 | +0.53% | 152.42 | 146.59 | Unchanged |
| heavy_tune_feedback_16_b64 | 3.844 | 3.852 | +0.01% | 56.97 | 55.23 | Unchanged |
| xy_modulated_16_b64 | 15.646 | 15.754 | +0.8% | 219.3 | 222.29 | Unchanged |
| env_pitch_mod_16_b64 | 3.848 | 3.856 | +0.13% | 55.74 | 55.48 | Unchanged |
| midi_automation_stress_b64 | 3.971 | 3.969 | +0.09% | 57.5 | 57.63 | Unchanged |

Memory comparison (median across runs):

| Metric | Base | Candidate | Delta (bytes) | Verdict |
|---|---:|---:|---:|---|
| heap_bytes_per_instance | 119472 | 119472 | 0 | Unchanged |
| size_of_params_bytes | 35680 | 35680 | 0 | Unchanged |
| size_of_engine_bytes | 6960 | 6960 | 0 | Unchanged |
| size_of_plugin_struct_bytes | 7032 | 7032 | 0 | Unchanged |

- Allocation results: all 13 scenarios had BaseAllocMax=0 and HeadAllocMax=0
  (0 calls), i.e. 0 process allocation calls and 0 bytes allocated in the
  callback across measured pairs. Callback allocation regression: False.
- Verdicts: Improved and Regressed exceed both the relative threshold and the
  paired noise band; Inconclusive exceeds the threshold but is within the noise
  band and proves neither improvement nor regression; Unchanged is within the
  threshold. Regressed: none (0 scenarios). Inconclusive: none (0 scenarios).
- Improved: `idle_b128` (-5.08%) and `idle_b512` (-5.69%). These are near-zero
  idle workloads with tiny absolute base core percentages (~0.08% and ~0.05%);
  although their paired deltas exceed the 5% threshold and noise band, they do
  not represent meaningful audio-load CPU savings.
- Unchanged: `idle_b64` (-4.04%), `idle_b256` (-3.7%), `voices1_b64` (+0.95%),
  `voices4_b64` (+1.6%), `voices8_b64` (+1.82%), `voices16_b64` (+0.7%),
  `voices16_b256` (+0.53%), `heavy_tune_feedback_16_b64` (+0.01%),
  `xy_modulated_16_b64` (+0.8%), `env_pitch_mod_16_b64` (+0.13%), and
  `midi_automation_stress_b64` (+0.09%). All audio workloads were Unchanged;
  specifically, the X/Y workload and steady Tune/Octave feedback workload were
  Unchanged. No audio-thread CPU regression, heap allocation regression, or
  memory footprint increase was measured.
- Console summary: `Summary: 0 regressed, 2 improved; memory changed: False;
  callback allocation regression: False.`

### 15. Host X/Y linear(10) smoothing follow-up

**Status update (superseded by user decision):** A user listening test confirmed
that `linear(10)` plus phase handoff eliminated clicks on panel X/Y knob moves
for one note (MIDI 60–69). The user rejected smoothing user inputs because
linear(10) turns sawtooth LFO/automation resets into 10 ms pitch ramps. A
simulation measured up to 48.6 semitones of pitch deviation from the raw target
at a 6 Hz sawtooth break, versus 0.000 st with unsmoothed controls. Host X/Y
linear(10) smoothing was therefore reverted to zero smoothing (phase handoff
only; DSP is bit-identical to `5305d8c`) while the user studies interpolation
options; see §16.

**Status: Implemented and validated. Fresh release standalone, CLAP, and VST3
artifacts built. A/B benchmark remains pending the user's approval card and was
not run.**

The user tested the phase-continuous seam handoff and still heard clicks. The
17:07 listening build was a debug standalone, not a release build. Follow-up
measurements identified two additional contributors:

- Host X/Y knob changes were unsmoothed block-boundary steps. This changed the
  X/Y blend weight and could step the waveform even away from a spiral seam.
  Lead simulation measured inside-turn maxD4 0.3434 with remap-only versus
  0.0005 with linear(10) smoothing plus remap; a fast spire move measured 0.971
  versus 0.0331.
- The debug standalone's 16-voice X/Y CPU use could cause underrun crackles.
  Existing perf-bench diagnostics measured voices16_b64 at 100.68% of one core
  in debug versus 2.52% release, heavy_tune_feedback_16_b64 at 124.40% versus
  3.82%, and xy_modulated_16_b64 at 169.68% versus 15.73%. These are diagnostic
  debug/release comparisons, not A/B PR performance evidence.

Contract:

- The eight existing `xy_x_*` and `xy_y_*` host parameters use per-sample
  `linear(10)` smoothing for sounding X/Y position, `result_pitch`, and X/Y
  `octave_up` blend.
- Knob-only `base_pitch` is resolved from raw host X/Y targets at block
  boundaries. Operator references and the hollow spiral marker continue to use
  this raw knob-only value while sounding pitch glides.
- X/Y envelope and operator-route modulation sums remain unsmoothed and
  sample-accurate. Operator routes retain their intentional one-sample delay
  and routing history; the phase-continuous seam handoff is unchanged.
- No host parameters were added: the 205-parameter fingerprint is unchanged.
  `Voice` and `SynthEngine` struct sizes remain unchanged.

Implementation adds X/Y-only smoother snapping at plugin initialization, reads
the raw host targets for block configuration, and advances every X/Y smoother
once per sample (including operators currently in Tune/Octave mode). The engine
uses the smoothed coordinate override only for its sounding pitch path; bare
engine `next_sample()` remains unchanged. Tests cover override/reference
separation, initial values, convergence, block-size independence, click
continuity, and realtime-clean polyphonic automation.

Validation on clean code commit `da3e3ab`:

- `cargo fmt --all -- --check`: exit 0.
- `cargo check --locked`: exit 0.
- `cargo clippy --locked`: exit 0, no warnings.
- `cargo clippy --locked --all-targets`: exit 0, three existing warnings in
  `src/dsp/envelope.rs`, `src/dsp/operator_pitch.rs`, and
  `src/gui/operator_panel.rs`; no warning in `tests/xy_smoothing.rs`.
- `cargo test --locked`: exit 0; 10 result groups, 322 passed, 0 failed, 2
  ignored.
- `cargo test --locked --features rt-paranoid`: exit 0; 10 result groups, 321
  passed, 0 failed, 2 ignored.
- `cargo test --locked --test baseline_golden`: all existing golden scenarios
  0-9 and the 205-parameter fingerprint passed unchanged.
- `cargo truce doctor`: exit 0. It reports missing optional ISCC, ARM64
  cross-compile setup, pluginval, clap-validator, pluginrunner, and LV2 helper.
- `cargo truce build --clap --vst3`: exit 0, release bundles built.
- `cargo build --release --locked --bin orbit-fm-standalone`: exit 0. Use
  `target/release/orbit-fm-standalone.exe` for listening checks; run
  `cargo truce run` without `--debug`.
- `cargo truce validate --all`: exit 1, incomplete because external
  `pluginval` and `clap-validator` are unavailable (and the AAX validator is
  also not installed).
- The existing plugin seam test measured max second difference 0.020061791.
  New smoothing tests measured 0.016955674 across the spire path and 0.012468398
  inside a turn.
- A/B benchmark: not run; approval is still pending the user's card.

### 16. Zero-smoothing X/Y baseline and micro-crossfade study (historical; adopted in Increment 15)

#### Baseline before Increment 15 and validation (X/Y controls remain unsmoothed)

All eight `xy_x_*` / `xy_y_*` host parameters have no smoothing attribute
(`SmoothingStyle::None`); their IDs, ranges (-266..=266), defaults, `st` units,
and the 205-parameter fingerprint are unchanged. Sounding `result_pitch`,
`octave_up` blend, knob-only `base_pitch`, the hollow spiral marker, and
operator references all resolve from raw, unsmoothed X/Y targets. Spiral-seam
phase handoff still rescales phase with `fract(phase * 2^turn_delta)`. X/Y
envelope and route modulation sums remain unsmoothed, with the intentional
one-sample operator-route delay. Host parameter values are never overwritten by
derived or modulated values. At this study baseline, `src/` was bit-identical
to `5305d8c`.

Validation ran on the clean Commit 1 tree, `18427e25d47ab1bec02051e9772d1ffced17097a`
(commit time 2027-01-01 16:52:03 +01:00):

- `cargo fmt --all -- --check`: exit 0.
- `cargo check --locked`: exit 0.
- `cargo clippy --locked`: exit 0, zero warnings.
- `cargo clippy --locked --all-targets`: exit 0, three pre-existing warnings
  (`src/dsp/envelope.rs`, `src/dsp/operator_pitch.rs`,
  `src/gui/operator_panel.rs`); zero warnings in `tests/xy_unsmoothed.rs`.
- `cargo test --locked`: exit 0; 10 result groups, 320 passed, 0 failed,
  2 ignored.
- `cargo test --locked --features rt-paranoid`: exit 0; 10 result groups,
  319 passed, 0 failed, 2 ignored; no callback allocation failures.
- `cargo truce doctor`: exit 0. It found the MSVC/CMake/Ninja toolchain and
  `truce.toml`; optional tooling is absent, including ISCC, ARM64 cross-compile
  setup, `pluginval`, `clap-validator`, AAX validator/SDK, `pluginrunner`, and
  the LV2 helper.
- `cargo truce build --clap --vst3`: exit 0.
- `cargo build --release --locked --bin orbit-fm-standalone`: exit 0. All three
  optimized release artifacts below have UTC timestamps later than the Commit 1
  timestamp (2027-01-01 15:52:03 UTC):

  | Artifact | Exact path | Bytes | LastWriteTimeUtc |
  | --- | --- | ---: | --- |
  | Standalone | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\release\orbit-fm-standalone.exe` | 10,875,904 | 2027-01-01 15:53:48 UTC |
  | CLAP | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bundles\OrbitFM.clap` | 10,569,216 | 2027-01-01 15:53:32 UTC |
  | VST3 | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bundles\OrbitFM.vst3\Contents\x86_64-win\OrbitFM.vst3` | 10,577,920 | 2027-01-01 15:53:37 UTC |

- `cargo truce validate --all`: exit 1, incomplete because `pluginval` and
  `clap-validator` are not installed; AAX validation also lacks its validator
  (and pluginrunner fallback).

For listening, run the optimized `target/release/orbit-fm-standalone.exe`
directly (~10.9 MB), or run `cargo truce run -- --buffer 512` in a VS developer
shell without `--debug`. `target/bundles/OrbitFM.standalone.exe` may still be
stale debug staging from an earlier `--debug` run. DAWs will see the CLAP/VST3
only if those bundles are installed in the host's plugin folders. At this
zero-smoothing baseline, sawtooth LFO/automation pitch breaks were sharp and
instantaneous and the spiral marker never lagged the knob; block-quantized X/Y
moves could still click from octave-blend (`b`) jumps. That was the trade-off
during the study.

No A/B benchmark was run for this zero-smoothing baseline: the user paused
interpolation to study the math, and DSP is bit-identical to `5305d8c`, whose
A/B results are already recorded in §14. Validation used a clean tree
(`git_dirty=0`); benchmark scenarios were not changed.

#### Why phase handoff alone still clicks — math of b (octave blend) jumps

The oscillator's LUT supplies the lower and upper octave sine components:

```text
lower = sin(theta)
upper = sin(2*theta)
raw(theta, b) = lower + b*(upper - lower)
              = (1 - b)*sin(theta) + b*sin(2*theta)
theta = 2*pi*phase
```

Here `b` is effective `octave_up`. The phase accumulator advances as
`phase <- fract(phase + f/sr)`, where `f = pitch_to_frequency(result_pitch)`,
with pitch capped at 123 st and the oscillator's lower frequency clamped to
`0.245*sr`. `drive_pitched` only calls `set_frequency`: changing
`result_pitch` does not instantaneously change phase `theta`. Therefore a pure
pitch/frequency (phase-derivative) jump on one harmonic does not by itself
click.

The spiral inverse mapping uses radius `hypot(x,y)` and angular residue in
`[0,12)`:

```text
pitch + 12*b = SPIRAL_CENTER_PITCH + radius = -64 + radius
```

Angle sets the pitch residue and radius sets `pitch + 12*b`; thus `b` is the
fractional turn. Away from a seam, `point_to_pitch(x,y)` is continuous.
Continuous knob motion has no jump: clicks arise from discrete one-sample
steps.

If `b` changes from `b0` to `b1` between samples while phase advances
continuously by a small amount, the extra non-smooth output component is
approximately

```text
delta_y_extra ~= (b1 - b0) * (sin(2*theta) - sin(theta))
              = db * g(theta)
g(theta) = sin(2*theta) - sin(theta)
         = 2*cos(3*theta/2)*sin(theta/2)
```

Even with no phase jump, changing the mix ratio between different waveforms
changes the instantaneous output voltage. The maximum absolute value of
`g(theta)` is about 1.755 (roughly 1.76), so a block-stepped `db = 0.2` can
step the waveform by about 0.35 in one sample.

The zeroes of `g` are `theta = 0, pi/3 (60°), pi (180°), 5*pi/3 (300°)` modulo
`2*pi`: four points per lower cycle, spaced `pi/3, 2*pi/3, 2*pi/3, pi/3`.
This explains why phase-quantized zero-crossing `b` switching can work away
from seams (lead simulations reduced non-seam local step excess to about
0.027–0.037), but cannot be applied blindly across a phase remap.

At an exact turn seam, pitch wraps by ±12 st and `b` wraps between approximately
1 and 0. The phase handoff rescales phase by `fract(phase * 2^turn_delta)`:
for `turn_delta = +1` (outward, `dp=+12`, `db≈-1`), `lower_new = sin(2*theta_old)
= upper_old`; with `b_new≈0`, the new lower wave equals the old upper wave. For
`turn_delta = -1` (inward, `dp=-12`, `db≈+1`), the mapped phase is
`0.5*phase`, so `upper_new = sin(theta_old) = old lower`; `b_new≈1` selects
that aligned new upper wave.

Block-quantized jumps can skip past the seam and land with `b` far from either
seam extreme. In a measured circular path (MIDI 60, 512-sample blocks, 0.25 s),
sample 9215 had `rp=24.221`, `b=0.611`, `y=0.3540`; sample 9216 had
`rp=36.442` (`dp=+12.220`), `b=0.043` (`db=-0.569`), and the `td=1` phase
remap fired, yet `y` jumped to `0.9454`. Before the jump,
`W(theta,0.611)=0.389*sin(theta)+0.611*sin(2*theta)`. After remap,
`theta'=2*theta` and
`W'=0.957*sin(2*theta)+0.043*sin(4*theta)`: the weight on the aligned sine
changed from 0.611 to 0.957 in one sample. Ramping `b` from its previous value
after a phase remap is not valid: continuity requires `b=b_curr` immediately;
using `b_prev=0.9` would select mostly the new upper harmonic at twice the
remapped frequency instead of the aligned `lower_new`.

The current seam heuristic `|dp|>6 && dp*db<0` has limits on large block jumps.
It false-triggered on non-seam pitch travel (`dp=-12.030`, `db=+0.201`,
`td=-1`) and missed octave-step-like or seam-like travel when the signs did not
match (`dp=-11.996`, `db=-0.008`). Multi-turn skips also did not match a
single-wrap heuristic (`dp=-24.728`, `db=+0.128`; `dp=-48.026`, `db=-0.148`).
An analysis idea, not implemented: in `point_to_pitch`, the turn seam occurs
when `s=(radius - 64 - u)/12` crosses an integer, where `u` is unwrapped angle
in semitones, `u=(pi/2 - atan2(y,x))*12/(2*pi)` unwrapped across the 12→0
branch. Since `b=fract(s)` and `pitch=u+12*floor(s)`, tracking the change in
`floor(s)` gives geometric `turn_delta = floor(s_new)-floor(s_old)` without a
`dp*db` heuristic.

Measured click-band comparison from standalone Rust simulations at 44.1 kHz
using exact `point_to_pitch`, a 2048-entry linearly interpolated LUT oscillator,
and the current phase handoff rule. The click band is RMS dBFS through six
cascaded one-pole high-pass filters at 7 kHz after 100 ms settling. Pure 440 Hz
and 880 Hz sine floors were -147.4 and -111.9 dBFS. Paths reaching high pitch
(for example MIDI 69 or fast Lissajous) put the upper harmonic itself above
7 kHz, so even click-free `linear(10)` measures about -58/-56 dBFS; paths whose
upper harmonic stays below 7 kHz are the cleaner click comparison:

| Path (44.1 kHz) | Phase handoff only | `linear(10)` X/Y position | Hann 32 smp (thr 0.004) | Hann 32 smp (thr 0.002) |
| --- | ---: | ---: | ---: | ---: |
| Circle MIDI60 moderate (blk64, rx=25 ry=16) | -88.0 dBFS | -120.8 dBFS | -104.6 dBFS | -113.7 dBFS |
| Circle MIDI60 fast 0.3 s (blk128, rx=30 ry=20) | -71.7 dBFS | -117.6 dBFS | -116.3 dBFS | -117.1 dBFS |
| Circle MIDI60 fast (blk512, rx=30 ry=20) | -68.3 dBFS | -115.2 dBFS | -113.2 dBFS | -113.2 dBFS |
| Saw 4 Hz X host automation MIDI64 (blk64, X=-20..20) | -70.0 dBFS | -106.6 dBFS | -107.9 dBFS | -107.9 dBFS |
| Saw 8 Hz X per-sample LFO MIDI65 (X=-25..25) | -83.7 dBFS | -107.4 dBFS | -109.3 dBFS | -109.3 dBFS |
| Lissajous gentle MIDI60 (blk64, rx=20 ry=15) | -82.8 dBFS | -126.3 dBFS | -108.0 dBFS | -117.1 dBFS |

#### Adopted solution: micro-crossfade on abrupt b jumps

**Status:** This historical proposal was adopted and implemented in Increment
15; see §17 for the shipped contract and validation. The study and its original
simulation tables below are retained as research history.

Never smooth X/Y position, `result_pitch`, `base_pitch`, or host parameters.
Keep phase handoff. De-click only discontinuous changes of sounding blend `b`
by crossfading output over a short `N`-sample window between an outgoing copy
that continues the old sound and the main oscillator, which switches immediately
to exact new pitch and `b`.

Per-operator state sketch (for `SineGenerator`s in X/Y mode; Tune/Octave remains
untouched):

- Copy of outgoing `SineOscillator` (or `{old_phase, old_freq}`): the oscillator
  is three `f32`s (12 bytes), and its LUT is shared static `OnceLock`, so copy
  is allocation-free and shares the LUT.
- `old_b: f32` (held at outgoing blend); `xf_remaining` and `xf_total`
  (`u16`/`u32`); `prev_b_target: f32`; and cleanly packed active/remaining
  flags that respect `Voice`/`SynthEngine` size budgets.

Per-sample pseudocode:

```text
1. Resolve exact raw target (rp_target, b_target) from raw X/Y and unsmoothed
   modulation using the existing pitch resolve path. Never write smoothed
   values into operator_pitches or host params.
2. Detect a seam with the existing handoff check (or a future geometric turn
   detector); compute db_step = |b_target - prev_b_target|.
3. If xf_remaining == 0 and db_step > b_thresh, snapshot the main oscillator
   (current phase and frequency, i.e. old sounding pitch) into old_osc; set
   old_b = b_prev_sounding; set xf_total = N(sr), xf_remaining = N(sr).
   Candidate b_thresh = 0.002 blend units/sample (studied range 0.002–0.004).
   Policy for jumps while xf_remaining > 0 is open; the simple non-overlap
   policy lets the current crossfade finish and treats the latest target via
   the main oscillator.
4. Set main oscillator frequency immediately from pitch_to_frequency(rp_target)
   with today's clamp. Apply seam phase remap
   fract(phase*2^turn_delta) if a seam wrap was detected.
5. If xf_remaining > 0, set k = xf_total - xf_remaining + 1 (1..=xf_total),
   t = k/xf_total, and Hann weight w = 0.5*(1 - cos(pi*t)). The last sample
   has w=1 exactly, so output equals y_new with no end step. Compute
   y_old = old_osc.next_sample(old_b), y_new = main_osc.next_blended_sample(b_target),
   output = (1-w)*y_old + w*y_new, then decrement xf_remaining. Otherwise
   output main_osc.next_blended_sample(b_target), the raw phase-handoff signal.
6. Update prev_b_target = b_target. Publish unchanged result_pitch/octave_up
   in pitch_snapshot; the crossfade never changes operator_pitches.
```

Properties if adopted: no pitch smoothing or portamento; the main oscillator
runs at exact target frequency from the first crossfade sample, so a sawtooth
pitch break remains an instantaneous frequency jump. Slow LFO ramps with
per-sample `|db| <= b_thresh` do not trigger and pass bit-identically. No heap
allocation, locks, `Box`, or dynamic dispatch; extra CPU is limited to the
roughly 0.7 ms crossfade window (one extra LUT lookup and blend). Tune/Octave
and static X/Y remain bit-identical to raw phase handoff.

Increment 15 confirmed the audio-only impact for scenario 3 in
`xy_declick_inc15.txt`; scenario 4 and all other scenarios remain unchanged.
`pitch_fnv64` and frame/metadata fields match the prior fixture. The three
historical fixtures remain frozen.

#### Why 32 samples (0.73 ms at 44.1 kHz) — and why not shorter or longer

32 samples was **not** derived from a closed-form equation and is not a magic
number. It came from an empirical 44.1 kHz sweep over `N ∈ {16,24,32,48,64,128}`
and thresholds 0.004/0.002, trading off (A) crossfade-envelope steepness
(short windows can generate click-band energy themselves) against (B) overlap
duration and retrigger collisions with block-quantized updates (long windows
keep old and new pitches overlapping longer).

Measured dBFS through the same >7 kHz high-pass filter at 44.1 kHz; threshold
0.004 except for the phase-only and `linear(10)` references:

| Path | Phase-only | `linear(10)` ref | Linear 16 (thr 0.004) | Hann 16 | Hann 24 | Hann 32 | Hann 48 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Circle MIDI60 moderate (blk64) | -88.0 | -120.8 | — (not run) | -104.6 | -104.6 | -104.6 | -104.6 |
| Circle MIDI60 fast 0.3s (blk128) | -71.7 | -117.6 | -95.4 | -105.9 | -112.8 | -116.3 | -118.6 |
| Circle MIDI60 fast (blk512) | -68.3 | -115.2 | -93.1 | -102.7 | -109.7 | -113.2 | -117.1 |
| Saw 4 Hz X host automation (blk64) | -70.0 | -106.6 | -93.1 | -101.1 | -106.0 | -107.9 | -108.5 |
| Saw 8 Hz X per-sample LFO (blk1) | -83.7 | -107.4 | -95.5 | -103.3 | -107.4 | -109.3 | -110.8 |
| Lissajous gentle MIDI60 (blk64) | -82.8 | -126.3 | -104.4 | -107.5 | -107.9 | -108.0 | -108.0 |

The sweep's lessons:

1. On moving paths, 16→32 samples reduced click-band noise by roughly 10–15 dB
   (fast circle blk128: -105.9→-116.3 dBFS; 4 Hz host saw: -101.1→-107.9).
   A shorter linear/Hann envelope changes slope over fewer samples and produces
   more high-frequency sidebands; 32 samples is gentle at audio frequencies
   while remaining under 1 ms.
2. The moderate blk64 path plateaued at -104.6 dBFS for Hann 16/24/32/48 at
   threshold 0.004. That residual was from knob steps with `|db| < 0.004` that
   never triggered, not crossfade length. Lowering the threshold to 0.002 with
   Hann 32 reduced that path from -104.6 to -113.7 dBFS and gentle Lissajous
   from -108.0 to -117.1 dBFS without changing `N`. Threshold and duration
   must be evaluated together.
3. Moving 32→48 samples bought only about 1–2 dB on already-quiet paths (all
   below roughly -107 dBFS, under the 16-bit CD noise floor near -96 dBFS), but
   increases overlap/retrigger collisions. A non-overlap simulation counted
   triggers skipped while a crossfade was active:

   | Case | N=32 skipped | N=64 Hann skipped | N=128 Hann skipped | clickEx N=32 / N=64 / N=128 (Hann) |
   | --- | --- | --- | --- | --- |
   | Saw 12 Hz X host automation, 32-sample updates | 0 of 1319 splices | 652 of 667 (only 667 ran) | 983 skipped | 0.0137 / 0.0896 / 0.1472 |
   | Lissajous MIDI62, 64-sample updates (1 s) | 0 skipped | 0 skipped (64 just fits) | 335 skipped | ~0.051 / ~0.051 / 0.107 |

   Keeping `N` at or below typical minimum sub-block/update intervals (64
   samples = 1.45 ms at 44.1 kHz; hosts often split at automation events or use
   64/128/256/512-sample blocks) avoids overlap under non-overlap scheduling.
   `N=32` also fits 32-sample fast automation updates without collisions, while
   `N=64` incurred 652. Shorter overlap also limits old/new pitch coexistence at
   sawtooth resets.
4. Hann/raised-cosine `w(t)=0.5*(1-cos(pi*t))` has `dw/dt=0` at both endpoints,
   removing the envelope-corner kink of a straight ramp. At N=16 it improved
   fast circle blk128 from -95.4 dBFS (linear) to -105.9 (~10.5 dB cleaner),
   and 4 Hz saw from -93.1 to -101.1 dBFS. Equal-power cosine/sine curves avoid
   a mid-crossfade dip for uncorrelated signals but have non-zero end slopes
   here; correlated octave sines behave differently, so equal-power remains a
   listening-study alternative, not a measured dBFS result.
5. Increment 15 uses a fixed duration `T=32/44,100` seconds and computes
   `N=round(sr*T)` on engine initialization/reset, clamped to 1..=255: 32, 35,
   and 70 samples at 44.1, 48, and 96 kHz, respectively. Voice start, steal,
   retirement, and reset clear active fade countdowns so old state cannot leak
   into a new note. See §17 for the implemented values and state policy.

#### Historical design alternatives considered before implementation

- **Trigger metric:** compare fixed per-sample `|db|` against waveform-step-aware
  `|db*g(theta)| = |db*(sin(2θ)-sin(θ))| > eps`, estimated from pre-sample
  phase. The latter predicts actual voltage discontinuity, triggering fewer
  large-`db` events near natural waveform zeroes. A per-sample step threshold
  on continuous slopes may need hysteresis/refractory time to avoid chatter.
- **Joint threshold and duration:** tune `(b_thresh, N, curve)` together; the
  plateau above shows that tuning `N` alone can miss below-threshold steps.
- **Overlap/retrigger policy:** (a) non-overlap hold lets a bounded current
  crossfade finish but delays/ignores jumps during it; (b) re-arm from the
  current mixed signal, which is not one sine and needs either an N-sample
  output ring buffer (32–64 `f32`, 128–256 bytes per operator per voice, a
  substantial polyphonic cost) or continued `old_osc` output; (c) shorten the
  remaining fade smoothly on retrigger. One extra sine oscillator state is
  only about 12–16 bytes and exactly continues the outgoing waveform because
  it sums two sines on one phase accumulator. Compare that with the memory and
  phase trade-offs of a 32-sample buffer.
- **Hybrid alternative:** test a short `b` ramp only on non-seam samples with
  exact geometric seam handling. Sims reduced inside-turn non-seam click excess
  to about 0.005–0.015 at 22–44 samples, but a `b` ramp alone left near-seam
  partial-landing excess up to 0.59–1.55 on fast block-stepped circle/Lissajous
  paths because `b` must snap to `b_curr` after phase remap. Audio crossfade
  suppressed those seam residuals too.
- **Phase handoff detector:** compare geometric turn-index crossing via
  `floor(s)` and unwrapped angle `u` with the current `|dp|>6 && dp*db<0`
  heuristic, which false-positive/misses on large continuous and multi-turn
  block jumps. Any detector change modifies phase remapping and must be tested
  together with crossfade and golden scenario 3.
- **Crossfade curve:** linear and Hann weights sum to one in amplitude
  (`(1-w)+w=1`), appropriate for correlated same-phase sines outside phase
  splice events. During a crossfade the old and new oscillators may differ in
  pitch/phase and be partially decorrelated. Listen-test linear, Hann, and
  square-root equal-power curves; equal-power avoids a dip for uncorrelated
  signals but the behavior of these related harmonics needs evaluation.

### 17. Increment 15: X/Y abrupt-blend micro-crossfade

#### Scope and observable contract

Increment 15 de-clicks abrupt octave-blend (`b`, `octave_up`) changes without
smoothing any control or pitch. Raw X/Y host positions, `base_pitch`,
`result_pitch`, the per-sample target `octave_up`, pitch snapshots, and spiral
markers remain immediate and exact. Only sounding-to-sounding X/Y samples
(`is_xy && was_xy`) whose `|delta_b| > 0.002` crossfade the audio `raw_signal`;
Tune/Octave audio remains bit-identical, including a Tune/Octave switch during
an active X/Y fade. The existing seam detector and phase remap are unchanged.
No host parameter, ID, range, default, unit, or 205-parameter fingerprint
changed.

#### Reusable DSP mechanism and per-sample algorithm

`src/dsp/crossfade.rs` separates waveform-agnostic mechanics (threshold,
duration, sample-count calculation, and Hann weight) from X/Y policy in
`src/engine/mod.rs`. It contains no engine, pitch, or spiral types.
`Generator::next_blended_sample` and `Generator::remap_phase_for_turns` use
static enum dispatch. Each voice stores a whole `Generator` copy per operator,
the old blend, and a bounded countdown. A whole-generator copy automatically
captures any future shape/duty/fold state added inside a generator; a sine →
square → saw shape knob can therefore reuse this mechanism without changing the
X/Y pitch/blend policy. Shape changes do not change `b` through `point_to_pitch`
and will not trigger the X/Y blend fade; a separate future shape-morph policy
can reuse the same generic length and Hann helpers.

The fixed duration is `T=32/44,100` seconds (~0.726 ms). The engine computes
`N=round(sample_rate_hz*T)`, clamped to 1..=255, once on default initialization
or reset: 32 samples at 44.1 kHz, 35 at 48 kHz, 70 at 96 kHz, and 6 at 8 kHz.
`SynthEngine` passes this cached count through stack-allocated `VoiceSettings`;
it is never rounded inside the operator/sample loop.

For each operator sample, the engine snapshots the complete main `Generator`
before frequency drive or the existing seam phase remap. It then drives the
main generator at exact `result_pitch`, applies the unchanged seam handoff, and
advances the main generator once at the exact target blend to produce `y_new`.
For an eligible X/Y jump with no active fade, that pre-drive copy becomes the
outgoing generator and the previous target blend becomes `old_b`. For
`k=N-xf_remaining+1`, `t=k/N`,
`w=0.5*(1-cos(pi*t))` (with exactly `w=1` at `k=N`), and
`raw_signal=(1-w)*y_old+w*y_new`. The outgoing copy advances with its
pre-sample frequency/phase and `old_b`; the main phase always advances at the
immediate target. An overlapping jump does not restart the timer or replace the
outgoing state. Tune/Octave cancels an active countdown on its first sample;
mode entry never starts a fade. Note start/retrigger/steal, voice retirement,
and reset clear countdowns. The crossfade does not touch routing history or
pitch state.

#### Size, regression, and click-band results

Measured x86_64 MSVC sizes and retained budgets:

| Structure | Before (debug/release) | Increment 15 (debug/release) | Budget |
| --- | ---: | ---: | ---: |
| `Voice` | 384 / 384 B | 484 / 484 B | 512 B |
| `SynthEngine` | 7,624 / 7,600 B | 9,232 / 9,208 B | 9,984 B |

The `Voice` budget leaves 28 B; the engine budget leaves about 8.2% headroom
over the debug instance. Exact-size and budget tests remain active.

Golden fixture impact is limited to `scenario_3` in
`tests/fixtures/xy_declick_inc15.txt`: audio hash changes from
`46aa596021cafa9e` (Increment 14) to `413d517becc0209b`. Both fixtures report
24,000 frames and output samples, `pitch_fnv64=2442ae0e4ea0c889`, and
`displayed_voice=Some(0)`. Historical baseline/Increment 13/Increment 14
fixtures, `tests/xy_unsmoothed.rs`, and the host-parameter fingerprint are
unchanged.

The integration click-band meter runs six cascaded one-pole high-pass sections
at 7 kHz (`y[n]=alpha*(y[n-1]+x[n]-x[n-1])`, `alpha=exp(-2*pi*7000/sr)`),
measures RMS after 100 ms settling, and compares BlockRunner audio against an
offline phase-handoff-only oscillator driven from the published per-block
pitch/blend trace. Measured values on the same deterministic paths:

| Path | Sample rate | Phase handoff only | Hann micro-crossfade | Second-difference peak, phase-only → Hann |
| --- | ---: | ---: | ---: | ---: |
| Circle MIDI 60, 0.3 s, block 128, `rx=30`, `ry=20` | 44.1 kHz | -84.36 dBFS | -137.09 dBFS | 0.180230 → 0.016113 |
| Circle MIDI 60, 0.3 s, block 128, `rx=30`, `ry=20` | 48 kHz | -82.37 dBFS | -127.19 dBFS | 0.165307 → 0.016120 |
| Saw 4 Hz X automation, MIDI 64, block 64, X=-20..20 | 44.1 kHz | -81.80 dBFS | -132.79 dBFS | 1.673949 → 0.025918 |

The declick regression asserts at most -122 dBFS and at least 40 dB improvement,
leaving about 5 dB margin against the least favorable measured path.

#### Clean Commit 1 validation and release artifacts

Commit 1: `7add42a4366433c1ff0b3c8cda20b21a0512eb7a`, created
2027-01-02 15:46:56 +01:00 (14:46:56 UTC). The full validation ran against
that clean tree with `CARGO_TARGET_DIR` unset:

- `cargo fmt --all -- --check`: exit 0.
- `cargo check --locked`: exit 0.
- `cargo clippy --locked`: exit 0, no warnings.
- `cargo clippy --locked --all-targets`: exit 0. The only three warnings are
  pre-existing (`src/dsp/envelope.rs`, `src/dsp/operator_pitch.rs`, and
  `src/gui/operator_panel.rs`); Increment 15 adds none.
- `cargo test --locked`: exit 0; 11 result groups, 329 passed, 0 failed,
  2 ignored.
- `cargo test --locked --features rt-paranoid`: exit 0; 11 result groups,
  328 passed, 0 failed, 2 ignored. The realtime-clean X/Y automation test
  passed with zero callback allocations.
- `cargo truce doctor`: exit 0.
- `cargo truce build --clap --vst3`: exit 0.
- `cargo build --release --locked --bin orbit-fm-standalone`: exit 0.

All three optimized artifacts were freshly written after Commit 1:

| Artifact | Exact path | Bytes | LastWriteTimeUtc |
| --- | --- | ---: | --- |
| Standalone | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\release\orbit-fm-standalone.exe` | 10,880,000 | 2027-01-02 14:47:58.740 UTC |
| CLAP | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bundles\OrbitFM.clap` | 10,571,776 | 2027-01-02 14:47:48.366 UTC |
| VST3 | `C:\Users\User\dev\OrbitFM-Worktrees\OrbitFM-A\target\bundles\OrbitFM.vst3\Contents\x86_64-win\OrbitFM.vst3` | 10,581,504 | 2027-01-02 14:47:52.475 UTC |

**A/B benchmark not run yet:** deferred at the user's request until the user
confirms heavy software is closed and the PC is plugged into power. No
performance comparison numbers are claimed; benchmark scripts and
`src/bin/perf_bench` were not modified.
