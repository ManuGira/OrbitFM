# Architecture

## Current foundation

- `plugin/` owns the Truce plugin implementation and its host-visible
  parameters.
- `engine/` owns per-instance, audio-thread synth state and MIDI note handling.
- `dsp/` contains independent DSP primitives, including a sample-rate-aware
  double-output sine oscillator. Each operator and voice stores one phase;
  its lower and upper outputs use that phase and twice that phase respectively.
- `gui/` owns the egui editor. It accesses host parameters through Truce's
  editor context and does not access engine or oscillator state. Its `widgets/`
  folder contains reusable, project-independent Truce/egui controls; OrbitFM
  panels and parameter bindings stay outside it.
- `src/lib.rs` connects the modules to Truce's plugin export and validation
  macros.

Truce owns host automation synchronization and automatically serializes the
parameter struct as plugin state. The oscillator, active note, and phase are
runtime DSP state; they are reset when Truce resets the audio configuration.
The per-operator `octave_up` host control is applied at block boundaries and
does not reset phase or routing history. The audio callback uses pre-existing
state and host-provided buffers only.

## Planned synthesis systems

1. **Polyphonic voice manager** — a fixed-capacity voice pool will process
   sample-accurate note events, allocate idle voices, and apply a deterministic
   voice-stealing policy. Capacity is reserved before audio processing so the
   callback never allocates.
2. **FM operators** — each voice will own operator state such as phase and
   envelope state. Operator generation will be separate from routing and
   output mixing so the design can grow from four to six or eight operators.
3. **Operator routing** — a routing description will express carrier and
   modulator connections independently of oscillator generation. Algorithms
   will combine operator outputs without embedding a fixed algorithm in the
   oscillator.
4. **Multi-segment envelopes** — one reusable envelope component will expose
   a time-varying source for amplitude, pitch, and other destinations. Segment
   curves, loop/retrigger behavior, and release will be envelope configuration,
   not separate implementations.
5. **LFOs** — reusable LFO sources will provide configured waveforms, phase,
   rate, and polarity. LFOs will not know about the parameters they modulate.
6. **Generic modulation matrix** — modulation sources will produce values
   identified independently of their consumers. Connections will reference a
   source ID and a registered destination parameter ID, with amount, mode, and
   optional response curve. Adding a compatible parameter or source will not
   require destination-specific changes to envelopes or LFOs.
7. **Parameter management** — Truce remains responsible for host-facing base
   values, automation, and synchronization. Modulation will be evaluated
   separately for DSP use: base value, modulated value, and final scaled or
   clamped DSP value remain distinct. A modulation result must never overwrite
   the host's base parameter.
8. **GUI modulation assignment** — the editor will present registered sources
   and destinations and edit routing data through an explicit control/state
   interface. It will not mutate DSP structures or embed parameter-specific
   modulation logic.

The current monophonic sine instrument is a pipeline-validation milestone,
not the final voice or modulation architecture.
