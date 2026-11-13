# Project Instructions — Rust FM Synthesizer

## 1. Project overview

We are building a professional, polyphonic FM synthesizer plugin using Rust and the Truce audio plugin framework.

The long-term vision is a modern FM synthesizer with a flexible modulation system inspired by the workflow of synthesizers such as Vital.

The project must be designed for long-term maintainability, audio reliability, performance and extensibility.

This is intended to become a potentially commercial-quality instrument, not a prototype or educational demo.

## 2. Technology stack

- Language: Rust
- Audio plugin framework: Truce
- Plugin formats: VST3 and CLAP
- GUI: egui, provided it is supported by the installed Truce version
- Build system: Cargo
- Testing: Rust unit tests and integration tests

Use the official documentation:
- https://truce.audio/docs/
- https://truce.audio/docs/guide/install/
- https://truce.audio/docs/guide/first-plugin/
- https://truce.audio/docs/

Important:
- Always use the current Truce API.
- Inspect the generated scaffold before modifying it.
- Never invent framework APIs or use outdated examples.
- Prefer official documentation and examples from the installed version.
- Do not replace Truce with another framework without explicit approval.

## 3. Architecture principles

Keep the project modular.

Separate the following responsibilities:

- Plugin integration
- Audio engine
- DSP components
- Voice management
- Modulation engine
- Parameter management
- GUI
- Preset management

The DSP engine must not depend on the GUI.

The GUI must not directly modify internal DSP structures.

Use explicit interfaces between components.

Prefer small, focused modules over large files.

Avoid unnecessary abstractions, but design the modulation system and DSP architecture for future extensibility.

## 4. Audio engine and real-time safety

Audio stability is a critical requirement.

Strict rules for the audio processing thread:

- No heap allocations during audio processing.
- No blocking mutexes or locks.
- No file operations.
- No logging or console output.
- No network operations.
- No unpredictable blocking operations.
- Avoid unnecessary dynamic dispatch.
- Avoid unnecessary calculations inside per-sample loops.

Preallocate buffers and reusable structures where necessary.

Use atomic parameters or appropriate lock-free communication between the GUI and audio engine.

Avoid sharing mutable DSP state directly with the GUI.

Handle:
- Sample rate changes.
- Variable buffer sizes.
- Mono and stereo configurations.
- Note-on and note-off events.
- Voice stealing.
- Plugin bypass.
- Reset and transport changes where relevant.

The audio callback must remain predictable under heavy polyphonic workloads.

## 5. DSP architecture

The synthesizer will use FM synthesis.

The initial implementation should support four operators, but the architecture must allow expansion to six or eight operators without redesigning the entire engine.

Each operator should eventually support:

- Frequency ratio.
- Fixed frequency mode.
- Output level.
- Phase.
- Waveform selection.
- Feedback.
- Amplitude envelope.
- Pitch envelope.
- Modulation inputs.

The operator architecture must support flexible routing.

Do not hardcode a single FM algorithm into the oscillator implementation.

Keep operator generation, modulation routing and output mixing separate.

Use deterministic and testable DSP components.

## 6. Envelope system

Build a reusable multi-segment envelope generator.

It should eventually support:

- Attack
- Decay
- Sustain
- Release
- Multiple editable breakpoints
- Adjustable segment curves
- Optional looping
- Retrigger behavior
- Tempo synchronization where appropriate

Envelopes must be usable as independent modulation sources.

Do not create separate envelope implementations for volume, pitch and other destinations.

The same envelope engine should be reusable everywhere.

## 7. Modulation architecture

This is one of the most important parts of the entire project.

Build a generic modulation system inspired by Vital.

Modulation sources may include:

- Envelopes
- LFOs
- Velocity
- Modulation wheel
- Key tracking
- Other MIDI controllers
- Future custom modulation sources

Modulation destinations may include any registered synthesizer parameter.

Examples:

- Operator level
- Operator pitch
- Frequency ratio
- FM amount
- Feedback
- Filter cutoff
- Filter resonance
- Master volume

Every modulation connection should contain:

- Source ID
- Destination parameter ID
- Modulation amount
- Polarity or modulation mode
- Optional response curve

The modulation engine must not contain hardcoded references to specific GUI controls.

New parameters should be able to become modulation destinations without requiring changes to the envelope or LFO implementations.

### Parameter model

Always distinguish between:

1. Base value: the value set by the user.
2. Modulated value: base value combined with modulation sources.
3. Final DSP value: the result after scaling, clamping and parameter-specific transformations.

Never overwrite the base value with a modulation result.

Modulation must not destroy host automation or parameter synchronization.

## 8. LFO architecture

Create reusable LFO components.

Planned capabilities:

- Sine
- Triangle
- Saw
- Square
- Custom waveforms
- Free-running mode
- Tempo synchronization
- Phase control
- Offset
- Unipolar and bipolar modes
- Retrigger and free-running behavior

Keep the LFO implementation independent from its destinations.

## 9. GUI principles

The GUI should be inspired by the usability and modulation workflow of Vital.

Do not copy Vital's artwork, branding or proprietary assets.

The visual design should be original.

Important interface features:

- Clear operator controls
- Visual FM routing
- Editable envelope curves
- Editable LFO shapes
- Central modulation source management
- Visual indication of modulation assignments
- Modulation depth controls
- Drag-and-drop modulation assignment where supported
- Clear distinction between base and modulated parameter values

The GUI should be modular and component-based.

Avoid putting the entire interface into one large rendering function.

The GUI must never execute DSP processing.

## 10. Code quality

Follow Rust conventions.

Requirements:

- Meaningful names.
- Explicit types where they improve clarity.
- Small and focused functions.
- Document non-obvious DSP algorithms.
- Avoid unnecessary dependencies.
- Avoid unsafe Rust unless absolutely necessary.
- Document every use of unsafe code.
- Avoid premature optimization.
- Do not duplicate logic.

Prefer well-tested and maintained crates.

Before introducing a dependency, explain why it is needed.

## 11. Testing

Every DSP component should have independent tests.

Important tests include:

- Oscillator frequency accuracy.
- Phase continuity.
- Envelope stage transitions.
- Envelope retrigger behavior.
- Modulation range and scaling.
- FM frequency relationships.
- Voice allocation and stealing.
- Parameter smoothing.
- Sample rate independence.

Add regression tests whenever fixing a DSP bug.

Run cargo fmt and cargo clippy regularly.

Use Truce's plugin validation tools when appropriate.

## 12. Development workflow

Work incrementally.

Before implementing a feature:

1. Inspect the existing architecture.
2. Explain the intended changes briefly.
3. Identify affected modules.
4. Implement the smallest complete solution.
5. Compile the project.
6. Run relevant tests.
7. Report what changed and what remains.

Never rewrite working components without a clear reason.

Never implement several major systems simultaneously.

Do not silently change architecture decisions.

If a decision could significantly affect future development, explain the trade-offs before proceeding.

## 13. Priority order

Development should follow this general order:

1. Working Truce plugin scaffold.
2. Minimal audio processing.
3. Basic GUI.
4. Polyphonic voice management.
5. Single sine-wave operator.
6. Multiple FM operators.
7. Operator routing.
8. Generic envelope engine.
9. Generic modulation engine.
10. LFO system.
11. Modulation GUI.
12. Presets and state persistence.
13. Advanced DSP features and optimization.

The project should remain compilable and testable throughout development.

## 14. General rule

Do not optimize for the number of features implemented.

Optimize for a clean, reliable and extensible foundation.

Correct audio behavior is more important than visual polish.

Maintainability is more important than clever abstractions.

Never sacrifice real-time audio safety for convenience.

## 15. Command lines
When running command line, always preceed command with a comment (starting with `#` when in powershell) explaining its purpose.
For commands chained with `&&` or `;`, split each command onto its own line with a preceding comment explaining its purpose.

## 16. Git

- Make changes on a task-specific `agent/` branch, reusing an existing session
  branch when appropriate. Do not switch branches or overwrite uncommitted work
  without checking the working tree.
- Before starting new work, fetch the relevant remote base branch and check
  whether the task branch is up to date. The current default base is `develop`,
  not `main`. Do not rebase or merge without checking for conflicting work.
- Use a separate Git worktree when parallel work would otherwise interfere, or
  when the user requests one. Reuse an existing isolated session worktree rather
  than creating a nested one. Worktrees are optional, not a security boundary,
  and share Git history and external resources such as installed plugins.
- Keep commits small and focused, with descriptive messages. Do not rewrite
  existing history without explicit approval.
- Do not push or merge into the base branch directly. See `DEVELOPMENT.md` for
  an example worktree workflow.