# OrbitFM Project Instructions

## 1. Product direction

OrbitFM is a polyphonic FM synthesizer plugin built with Rust and Truce. The
completed MVP is a monophonic sine instrument with MIDI note handling, smoothed
master volume, and an egui editor. The feature requirements in
`FEATURE_REQUESTS.md` and the incremental priorities in `ROADMAP.md` are the
current product direction; do not rely on the older feature order.

The initial instrument has four operators. Keep the design extensible to six
or eight operators without building unrequested systems prematurely. Treat the
roadmap as a living backlog and implement one small, demonstrable increment at
a time.

Do not treat features absent from the current requirements as committed scope.
Examples include filters, preset management, arbitrary MIDI controllers, and
operator ratio/fixed-frequency modes. Ask before adding major features or
changing established signal semantics.

## 2. Technology and framework

- Language and build system: Rust and Cargo.
- Audio plugin framework: Truce, using the version and APIs present in the
  project dependencies.
- Plugin formats: VST3 and CLAP; retain standalone support used for local
  testing.
- GUI: egui through the Truce-supported integration already in the project.
- Tests: Rust unit and integration tests, including Truce validation tools
  where appropriate.

Use the official Truce documentation and inspect the installed version's
examples before changing framework integration:

- https://truce.audio/docs/
- https://truce.audio/docs/guide/install/
- https://truce.audio/docs/guide/first-plugin/

Do not invent framework APIs, copy obsolete examples, or replace Truce without
explicit approval.

## 3. Architecture boundaries

Keep focused boundaries between plugin integration, audio engine, DSP
components, voice management, modulation/routing, parameter management, and
GUI. Keep DSP independent of the GUI. The GUI must not read or mutate internal
DSP state directly; use explicit parameter or control interfaces.

Use Rust traits to define contracts when multiple implementations or
independent testing benefit from them. Prefer composition and static dispatch
in audio-critical paths over inheritance or unnecessary dynamic dispatch.
Inject dependencies through constructors or factories when that improves
testability and keeps components decoupled. Keep modules small and give each
component one clear responsibility.

Keep operator generation, modulation routing, and output mixing separate.
Routing must not hardcode a single FM algorithm into an oscillator.

## 4. Pitch, frequency, and operator references

Use `pitch` for semitone values and `frequency` for values in Hz. MIDI pitch 69
is 440 Hz, and one octave is 12 semitones:

```text
frequency_hz = 440 * 2^((frequency_pitch - 69) / 12)
frequency_pitch = min(result_pitch, 123)
base_pitch_j = knob_reference_pitch_j + tune_pitch_j        (Tune/Octave mode)
```

`tune_pitch` is expressed in semitones and has no fixed engine range (the host
knob spans -64..=64). `base_pitch` is the **knob-position pitch before envelope
assignments and operator-route modulation** (the pitch of the operator's
empty-circle marker on the spiral). In X/Y mode `base_pitch` resolves the knob
X and Y offsets in spiral space from `ref_pitch` mapped at blend 0, without
X/Y modulation.

`ref_pitch` can be the incoming MIDI note, constant pitch 60, Spiral center
(-64), or another operator's knob-only `base_pitch` (the pitch equivalent of
that operator's empty-circle marker, never its modulated `result_pitch` and
without radial `octave_up` offset). When another operator is referenced, its
`base_pitch` is resolved transitively from knob settings only (chains
accumulate knob offsets, never per-voice modulation). Validate
operator-reference dependencies with `reference_order` so self-references and
cycles are rejected deterministically rather than evaluated recursively.

Each operator's own modulation is applied to `base_pitch` to produce
`result_pitch` (the filled-marker pitch and oscillator pitch source). For
Tune/Octave mode, using each source operator's previous-sample signal:

```text
first_modulation_j  = sum(previous_modulator_signal_i * tune_route_amount[i][j])
                    + sum(envelope_output_e * tune_env_amount[e][j])
result_pitch_j      = base_pitch_j + first_modulation_j
```

For X/Y mode, add modulated X and Y (`knob_x + first_modulation` and
`knob_y + second_modulation`, in spiral units) to the blend-0 spiral point of
`ref_pitch` and inverse-map to `result_pitch` and effective blend. Keep host
knob values, `base_pitch`, and `result_pitch` separate; never overwrite host
parameters with derived or modulated pitches.

## 5. Operator signal and routing model

Each operator has two related oscillator outputs separated by one octave.
`octave_up` ranges from 0 to 1 and blends between the lower and upper octave
outputs.

In X/Y mode, crossing a spiral turn seam wraps `result_pitch` by ±12 semitones and
`octave_up` between 1 and 0. On consecutive sounding X/Y samples with that seam
wrap, rescale the shared phase by `fract(phase * 2^turn_delta)` (`fract(2*phase)`
outward, `0.5*phase` inward) so the sounding sine phase stays continuous without
resetting phase or clearing routing history. Host X/Y controls remain unsmoothed.

The signal stages are:

```text
raw_signal = oscillator output in [-1, 1]
base_signal = raw_signal * assigned envelope/LFO amplitude
modulator_signal = base_signal * modulator_amplitude
carrier_signal = base_signal * carrier_amplitude
final_signal = sum(operator.carrier_signal)
```

For consecutive sounding X/Y samples, abrupt blend-target jumps over 0.002 use
a ~0.726 ms Hann output micro-crossfade; it never alters pitches, `octave_up`
target state, host parameters, or routing history.

An operator's `modulator_signal` is interpreted in semitones when it modulates
another operator's pitch. `routing_amount` is a finite float in the range
-1..=1. Any operator may route to any operator, including itself.

Use the previous sample's `modulator_signal` for every operator-to-operator
route, including self-feedback. This one-sample delay is intentional: it
supports arbitrary routing cycles and makes operator evaluation deterministic
and independent of iteration order.

`carrier_amplitude` is the operator's audible output level and ranges from 0
to 1. Envelopes and LFOs shape `base_signal`, which feeds both the modulator
and carrier paths. Do not silently add an extra amplitude-modulation factor to
the final output. When multiple envelopes or LFOs are assigned, define and
test their combination and capacity before implementing that behavior.

Use an extensible routing representation so the system can grow beyond these
initial paths. Implement only the modulation sources and destinations in the
current requirements; do not introduce a broad modulation feature set without
an explicit product decision. Distinguish the host-controlled base parameter,
the modulated value, and the final DSP value after parameter-specific scaling
or clamping. Never overwrite host automation values with modulation results.

## 6. Audio-thread safety and reliability

The audio processing thread must remain predictable under polyphonic load:

- Do not allocate or free heap memory during processing.
- Do not use blocking locks, file or network operations, logging, or console
  output in the callback.
- Preallocate bounded voice, routing, and source state.
- Avoid unnecessary dynamic dispatch and repeated calculations inside
  per-sample loops.
- Use explicit, appropriate lock-free or host-parameter mechanisms to transfer
  control changes; do not share mutable DSP state with the GUI.

Handle sample-rate changes, variable buffer sizes, mono and stereo layouts,
note-on/note-off events, voice stealing, plugin bypass, reset behavior, and
transport changes where relevant. Keep DSP state deterministic and reset it
consistently when the audio configuration changes.

## 7. GUI and visualization

Build an original, component-based interface for operator controls, pitch
references, tuning, routing, envelope/LFO assignments, carrier/modulator
amplitudes, and octave blending. Keep the dataflow diagram in `ROADMAP.md`
consistent with the implementation.

Visualize each operator's current `result_pitch` on a spiral with one turn per
octave (12 semitones). Keep GUI rendering separate from audio processing and
use explicit controls to communicate with plugin parameters.

## 8. Code quality and tests

Follow Rust conventions. Use clear names, explicit types where they improve
clarity, small functions, and comments only for non-obvious behavior. Document
non-obvious DSP algorithms and public component contracts. Avoid unsafe code;
document every unsafe block and its safety invariants. Avoid unnecessary
dependencies and explain the need before adding one.

Test DSP components independently and add regression tests for audio bugs.
Include coverage for:

- Oscillator frequency, phase continuity, octave blending, and sample-rate
  changes.
- Semitone pitch conversion, operator references, and pitch modulation.
- Envelope/LFO behavior and assignment semantics.
- Routing amount scaling, arbitrary cycles, and one-sample feedback behavior.
- Voice allocation/stealing, parameter smoothing, and plugin state.
- Audio finiteness and real-time allocation constraints where tooling permits.

Run formatting, relevant tests, checks, and Truce validation for each coherent
increment. Keep the project buildable and testable throughout development.

## 9. Agile development workflow

For each increment:

1. Read the relevant code and current requirements.
2. Agree on the observable behavior and acceptance tests, resolving any
   important ambiguity before implementation.
3. Identify affected modules and make the smallest complete vertical slice.
4. Run formatting and the narrowest relevant tests/checks; broaden validation
   when results require it.
5. Summarize the changes, validation, and remaining roadmap work.

### Performance regression checks

Wall-clock timing comparisons must use release builds and compare base and
candidate on the same machine, toolchain, target-cpu, and pinned logical
processor. CI deliberately does not run wall-clock benchmarks or block PRs on
GitHub-hosted VM timings.

- **Ask before running A/B.** For changes touching `src/dsp/`,
  `src/engine/`, `src/plugin/` (DSP, voice allocation, or parameter processing),
  or audio-thread code in `src/visualization.rs`, tell the user while planning
  or implementing that performance may be affected and ask whether to run the
  benchmark comparison when implementation finishes, for example:
  "As this implementation touches DSP and/or audio-thread code, the
  performance may be affected. Should I run the benchmark comparison when
  implementation is finished?" Do not run `scripts/bench.ps1` without explicit
  user approval (or a direct request to run it). If approved, run before
  handoff or PR review:

  ```powershell
  # Compare merge-base of origin/develop and current worktree (includes uncommitted edits, marked dirty=1).
  scripts/bench.ps1 -Mode Compare
  ```

  Include the Markdown summary table and memory/allocation results in the
  handoff or PR description. Run alongside `cargo test --locked` and
  `cargo test --locked --features rt-paranoid` (`perf-bench` itself also fails
  non-zero on callback heap allocations). If the user declines, note
  `A/B benchmark skipped (declined by user)` and still complete the normal
  tests and checks.

- **Interpret verdicts honestly:** `Improved` / `Regressed` exceed both the
  relative threshold and the paired noise band; `Inconclusive` exceeds the
  threshold but is within the noise band and proves neither improvement nor
  regression; `Unchanged` is within threshold. Report any Balanced power-plan
  or scheduler warnings with the numbers. Do not claim a real-time CPU
  regression from a single un-paired run or from an `Inconclusive` row. For
  script sanity checks only, `-Smoke` is faster but must never be cited as PR
  performance evidence.

- **Skip rule:** pure GUI widget styling/layout edits without audio-thread
  changes, docs-only edits, and non-DSP test/script changes may skip A/B with an
  explicit note `A/B benchmark skipped (no audio-thread changes)`. Changes that
  alter benchmark scenarios themselves should ask for A/B and, when approved,
  run with `-OverlayHarness` (same harness on base and candidate) to separate
  DSP cost changes from workload changes.

- **Reference trend history on `develop`:** after merging on a clean `develop`
  checkout on a consistent reference machine, append a reference run with
  `scripts/bench.ps1 -Mode Record` and inspect step increases with
  `scripts/bench.ps1 -Mode History`. History is stored per machine outside git
  (default `%LOCALAPPDATA%\OrbitFM\bench-history\develop-history.csv`); never
  mix rows from different rustc versions, target-cpus, or logical cores into
  conclusions (`History` filters to the latest environment signature
  automatically).

Do not rewrite working components without a clear reason, implement several
major systems at once, or silently change architecture or signal semantics.
Update `ROADMAP.md` when priorities or requirements change.

## 10. Command-line and Git practices

Before every command-line command, add a short comment describing its purpose.
In PowerShell, use a `#` comment. Put chained commands on separate lines, each
with its own explanatory comment. Follow `DEVELOPMENT.md` for environment and
build details.

Work on an `agent/` branch, inspect the worktree before editing, and preserve
unrelated user changes. Pull the latest changes from the main branch before
starting new work. Commit regularly in small, focused changes with descriptive
messages. Rebase or squash when appropriate to keep history clear. Do not push
or merge directly to the main branch.
