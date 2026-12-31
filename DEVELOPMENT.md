# Development

## Prerequisites

- Rust 1.92 or newer with the MSVC target on Windows
- Visual Studio 2019 or newer with the **Desktop development with C++**
  workload on Windows
- The official Truce CLI: `cargo install cargo-truce`

Check the environment with:

```powershell
cargo truce doctor
```

On Windows, run Cargo commands from a Visual Studio developer shell so `cl.exe`
and `link.exe` are available. For the D-drive Build Tools installation used on
this machine:

```powershell
& $env:ComSpec /c 'call "D:\ProgramFiles\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=x64 -host_arch=x64 && cargo truce doctor'
```

For Visual Studio 2026 Build Tools (or newer) installed on C:, use
`C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\Common7\Tools\VsDevCmd.bat`
instead and verify `cargo truce doctor` in that shell.

To keep build artifacts off the system drive, point Cargo's target directory to
D: in that same shell:

```powershell
$env:CARGO_TARGET_DIR = 'D:\ProgramFiles\OrbitFM-target'
```

## Build and test

Run these commands from the `OrbitFM` project directory:

```powershell
cargo fmt --all
cargo check
cargo test
cargo truce build --clap --vst3
```

Truce stages plugin bundles under `target/bundles/` (or
`$env:CARGO_TARGET_DIR\bundles` when the environment variable above is set).
The project enables CLAP, VST3, and standalone in its default Cargo features.

## Operator extensibility

Increment 12 establishes the current extensibility boundaries without changing
the four-operator sine sound:

- **Operator generation:** `Generator` in `src/dsp/generator.rs` is a bounded
  enum stored inline in each `Voice.generators` array
  (`src/engine/mod.rs`). Audio dispatch uses static `match` arms, not `Box`,
  `dyn`, or per-sample heap allocation. `OperatorGenerator` defines the common
  raw-signal/reset contract; `PitchedOperatorGenerator` is an opt-in capability,
  so a future unpitched kind would not be required to expose pitch.
  `SineGenerator` wraps `SineOscillator` in `src/dsp/oscillator.rs`, which
  remains unchanged. Unit tests in `src/` exercise test-only `Generator::Pulse`
  and `DestinationId::PulseWidth`; integration tests under `tests/` compile
  without `cfg(test)` and cannot use those variants.
- **Destinations and kind metadata:** `DestinationId` in
  `src/dsp/destination.rs` uses `#[repr(u8)]` with stable production
  discriminants `Carrier = 0` through `Y = 5`; append identities, never
  reorder them. `DestinationMetadata` describes labels, unit, assignment range
  and editor step, optional base-control metadata, the
  `supports_envelope`/`supports_operator` source flags, mode applicability,
  destination processing, and the validation error name. `HOST_DESTINATIONS`
  always contains the six host-backed identities; `ALL` and `COUNT` cover every
  identity compiled into that build. `OperatorKind` in
  `src/dsp/operator_kind.rs` declares each kind's active destinations, pitch
  destinations, and matrix destinations for a mode.
- **Routing and assignment sums:** `OperatorRoutingMatrix` and `EnvelopeConfig`
  keep destination-major amounts behind typed `amount`/`set_amount` accessors.
  The order is `(source operator, destination operator, DestinationId)` for
  routing and `(envelope, destination operator, DestinationId)` for envelope
  assignments. Both use the shared sequential `weighted_sum` fold. Coordinate
  contributions retain the separate `route_sum + envelope_sum` grouping for
  bit-exact floating-point behavior. Inactive-mode amounts remain stored but
  are not summed; `uses_envelope` checks all destinations when determining
  whether a release tail keeps a voice alive.
- **Host parameter bindings:** `src/plugin/bindings.rs` provides the shared
  `amount_param`, `amount_param_ref`, and `base_param` mappings used by the
  block-boundary readers and editor. Each host `FloatParam::read()` remains
  once per parameter per sub-block. With Truce 6.3, `#[param]` IDs are derived
  from field identifiers using FNV-1a masked to 24 bits, and
  `OrbitFmParamsParamId` follows those field names. Array fields and
  field-position macros are not supported, and `#[nested]` changes parameter
  ID membership. Therefore the 205 flat `#[param]` declarations remain
  explicit and verbatim; tests check metadata against host ranges, units,
  defaults, and representative golden IDs.
- **Assignment flags:** `AssignmentFlags` in `src/plugin/parameters.rs` is one
  inline packed store behind the persisted
  `assignment_flags: Mutex<AssignmentFlags>` field. Its release capacity is
  `ModulationSource::COUNT * OPERATOR_COUNT * DestinationId::COUNT` (192
  bits), replacing three `u64` masks and the operator-flag 64-bit limit. Its
  `StateField` codec writes a `u32` word count followed by little-endian words,
  tolerates shorter or longer word lists, and rejects truncated data.
  Assignment flags are GUI-only: `is_assigned` is a flag or a nonzero amount;
  DSP does not read flags. This pre-release refactor does not migrate the old
  flag keys: old assigned-zero marks load unassigned, while nonzero amounts
  still appear assigned (per ROADMAP's pre-release saved-state policy at
  lines 39-40). The 205 host parameter IDs, values, automation, and state
  round-tripping remain preserved.

Before proposing another kind, first agree on its signal and control contracts,
pitch-reference and spiral behavior if unpitched, source compatibility, state
switching, and host parameters as described in [ROADMAP.md](./ROADMAP.md).
Never reuse an existing host parameter for a destination with different units
or meaning. Add host `#[param]` fields only for genuinely new controls, and
keep generation, routing, and output mixing separate. Follow
[FEATURE_REQUESTS.md](./FEATURE_REQUESTS.md); validate each implementation
increment with formatting, Clippy, tests, and `rt-paranoid`.

## Continuous integration

The **Windows CI** workflow runs on pull requests targeting `develop` and on
pushes to `develop`. It uses a GitHub-hosted Windows 2022 runner and Rust 1.92
with the default plugin features and committed lockfile; it needs no repository
secrets. The **Windows Rust** job runs:

```powershell
cargo fmt --all -- --check
cargo check --locked
cargo clippy --locked
cargo test --locked
```

On Windows, `cargo test` also runs `tests/bench_scripts.rs`, which invokes
`scripts/test-bench-scripts.ps1` with Windows PowerShell 5.1. Those pure-assertion
self-tests (no external modules) cover the benchmark statistics, A/B verdict,
memory/allocation budget, and reference history helpers in `bench-lib.ps1`. They
do not run CPU benchmarks. You can also run `scripts/test-bench-scripts.ps1`
directly with either `powershell.exe` or `pwsh`.

The test command includes the oscillator, engine, and Truce plugin tests, plus
deterministic struct-size, heap-footprint, and callback-allocation budget checks
run by `tests/perf_bench_smoke.rs` against a `perf-bench --mode smoke` child
process. Truce's `assert_realtime_clean` assertions in ordinary `cargo test`
pass vacuously; they observe allocations, frees, and locks only when the
`rt-paranoid` feature is enabled. The separate **Windows rt-paranoid** job runs
`cargo test --locked --features rt-paranoid` to evaluate that real-time guard.

Both **Windows Rust** and **Windows rt-paranoid** have passed on `develop` in
recent workflow runs (verified on `ea69b25`, run
[52107004985](https://github.com/ManuGira/OrbitFM/actions/runs/52107004985)). The
earlier initial-run `action_required` blocker is resolved. Selecting either job
as a required status check in the `develop` branch protection rules or ruleset
remains an administrator decision. These checks do not build or validate
installed plugin bundles or exercise a physical audio device.

## Standalone

### Knob playground

Run the standalone knob design playground with:

```powershell
cargo run --locked --bin knob-playground
```

It uses the plugin's knob and lets you adjust its colors, angles, arc origin,
radius, stroke widths, and scale live. Drag the knob (hold Shift for finer
adjustment), use Up/Down to step its value (Left/Right jumps 10 steps), or
double-click it to reset its value. Appearance changes are preview-only and are
not saved or applied to the plugin. Reset appearance restores the plugin's
default geometry and colors. The Truce standalone host requires an audio
output device even though the playground is silent and output is muted.

### Plugin

Run the plugin in Truce's standalone host for local audio/MIDI testing:

```powershell
cargo truce run
```

Use `cargo truce run --debug` for faster development builds.

Debug builds include a Debug tab with an optional MIDI sequencer. It loops
notes 60, 64, 67, and 72 at velocity 120, one note per beat at 120 BPM.
Enabling starts the sequence immediately; disabling releases its current note.
It runs independently of host transport. Its note-offs do not release host
notes, though both sources share the voice pool. The switch is per plugin
instance and is not saved. Release builds do not include the tab or sequencer.

To start the standalone debug build with the checkbox already enabled, use:

```powershell
cargo truce run --debug --features debug-sequencer
```

The option applies only to the standalone executable, and the checkbox can
still be switched off. Without `--debug`, it has no effect.

The live pitch spiral requests a repaint only when its displayed snapshot
changes. An editor-side worker checks for changes every 5 ms while the editor
is open; spiral-triggered requests are spaced at least 33 ms apart. Mouse,
host, and other editor events can independently repaint the interface.
Compare CPU usage under the same audio, MIDI, window, and build-profile
conditions when evaluating GUI optimizations.

### Synthetic DSP benchmark

Run the optimized benchmark from the repository root:

```powershell
# Measure the engine and individual DSP components.
cargo bench --locked --bench dsp_bench
```

It measures held voices at 48 kHz with three carrier operators and the first
two envelopes assigned to their modulators, with and without Tune routing, as
well as isolated component calls. It reports the
median and range of five runs and estimates the percentage of one CPU core
needed for real-time processing. These are elapsed-time microbenchmarks, not
call-stack profiles or total process CPU usage. They omit the plugin callback,
MIDI, GUI, and audio device; component timings cannot be added to attribute
engine costs. Repeat comparisons under the same compiler, build flags, and
machine conditions. Cargo's benchmark profile uses its normal target CPU;
results may differ from the earlier `rustc` measurement using
`-C target-cpu=x86-64-v3`. It benchmarks `SynthEngine::next_sample()` directly,
so it omits block-boundary parameter reads and validation, oscilloscope ring
buffer writes, pitch-snapshot atomic publication, and sub-block chunking. Treat
`dsp_bench` as a quick engine-only diagnostic, not a measure of total plugin CPU.

### Full-callback CPU and memory benchmark (`perf-bench`)

Build and run the release benchmark from the repository root with the same
`target-cpu` that `cargo truce build` uses by default on x86_64 (`x86-64-v3`):

```powershell
# Benchmark with AVX2/FMA target parity (restore RUSTFLAGS afterwards).
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'
cargo run --release --locked --bin perf-bench -- --out target/bench-results/latest.csv
Remove-Item Env:RUSTFLAGS
```

Options (`--help` lists them): `--mode full` (default) or `smoke` (tiny windows
for tests), repeatable `--scenario <name>` to run a subset, and `--out <path>`
for the CSV output. The command prints a Markdown table and writes long-format
CSV (`scenario,metric,value` plus `meta` and `global` rows). Output under
`target/bench-results/` is gitignored. Never benchmark debug builds.

`perf-bench` runs the exported `Plugin` wrapper through Truce's
`process_chunked` (the same sub-block chunking path every format wrapper uses)
over preallocated stereo buffers at 48 kHz. Host lifecycle setup
(`set_sample_rate`, `snap_smoothers`, `init`, `reset`) and lookup-table warmup
happen before timing; only `process_chunked` calls are timed with `Instant`.

Scenarios (48 kHz stereo, block size in suffix):

- `idle_b64`, `idle_b128`, `idle_b256`, `idle_b512`: no notes; isolates fixed
  callback cost (parameter reads and validation, scope ring-buffer writes,
  pitch-snapshot atomic publication, chunking).
- `voices1_b64`, `voices4_b64`, `voices8_b64`, `voices16_b64`, `voices16_b256`:
  default Tune/Octave patch with held voices, showing polyphony scaling.
- `heavy_tune_feedback_16_b64`: four carriers, self-feedback and cyclic Tune
  routes, Octave routes, non-zero modulator levels and `octave_up` blend.
- `xy_modulated_16_b64`: all four operators in X/Y coordinate mode with pitch
  references and X/Y modulation (exercises per-sample spiral trig).
- `env_pitch_mod_16_b64`: envelope Tune/Octave assignments with zero operator
  routes, forcing per-sample modulated pitch resolution.
- `midi_automation_stress_b64`: dense chord onsets and note-offs that saturate
  the 16-voice pool and trigger voice stealing and release tails, plus plain-unit
  `ParamChange` events positioned both to coalesce and to split sub-blocks.

Timing metrics per scenario:

- `core_pct_median` and `core_pct_mean`: share of **one CPU core** needed for
  real-time processing (`window ns/sample * 48000 / 1e7`). This is the DAW-style
  real-time load metric, not Task Manager's process CPU %, which divides across
  all logical processors.
- `ns_per_sample_median`: median of per-window mean nanoseconds per sample.
- `block_us_p50`, `block_us_p95`, `block_us_p99`, `block_us_max`: host-block
  callback duration percentiles in microseconds, compared against
  `block_budget_us` (`block_size / sample_rate`, e.g. 1333 us for 64 frames at
  48 kHz). `deadline_miss_pct` is the share of timed blocks exceeding that
  budget. Tail metrics reveal sporadic spikes that mean/median hide.

Memory and real-time allocation metrics:

- `size_of_params_bytes`, `size_of_engine_bytes`, `size_of_plugin_struct_bytes`:
  inline struct sizes (`global` rows).
- `heap_bytes_per_instance` (`global` row): process live-heap delta divided by
  16 freshly created plugin instances after a warm-up create/drop cycle (about
  116-120 KB per instance at baseline, including an ~80 KiB scope ring buffer
  allocated per instance even when no editor is open).
- `process_alloc_count` and `process_alloc_bytes`: heap allocation calls and
  bytes performed on the calling thread **inside** `process_chunked` only, using
  a benchmark-only counting allocator. `0` is required; `perf-bench` exits with
  failure on any non-zero count, non-finite audio, silence in a sounding
  scenario, or sound in an idle scenario. Under `--features rt-paranoid`, Truce
  installs its own global allocator, so these metrics report `-1` (not measured)
  and Truce's allocation guard governs instead.

Deterministic budgets enforced automatically by `cargo test` (and by
`cargo test --features rt-paranoid` for size budgets) run in existing CI:

- Struct size upper bounds: `Voice` (448 B), `SynthEngine` (8,448 B),
  `OrbitFmParams` (44,000 B), and the `Plugin` wrapper inline struct (8,512 B),
  each set ~20-27% above measured baseline sizes to catch large per-voice or
  per-instance field additions.
- `tests/perf_bench_smoke.rs` spawns `perf-bench --mode smoke` in its own
  single-threaded child process and verifies expected scenarios, pitch
  modulation activity, sound/silence expectations, percentile ordering, zero
  `process_chunked` allocations, and the per-instance heap budget (144,000 B).
  It never asserts wall-clock timing thresholds, which are noisy on CI VMs.

Interpreting and comparing runs:

- A single run is a snapshot on the current machine, toolchain, and power
  state. On hybrid CPUs (performance/efficiency cores) and turbo-boosted CPUs,
  unpinned back-to-back runs of identical code can vary by 20-30% or more.
- Only compare runs with the **same `rustc` version** (CI pins Rust 1.92.0 while
  local default toolchains may be newer), the **same `RUSTFLAGS` / target-cpu**,
  and the same release profile. The CSV records `rustc`, `target_cpu`,
  `git_sha`, and `git_dirty` for traceability.
- To attribute a CPU change to a specific change set, use `scripts/bench.ps1`
  (below) to compare base and candidate binaries interleaved on the same
  machine and pinned to the same logical processor rather than comparing
  against an old saved number. Run with AC power, a High Performance power
  mode, and close DAWs and heavy background applications. The script warns if
  the active Windows power plan/power mode is not a high-performance mode.
- For real-time bundle checks run `cargo truce build --clap --vst3`; Truce's
  standalone `--no-playback` offline bounce is not available for instruments
  in Truce 6.3 (effect plugins only), which is why `perf-bench` drives the
  plugin callback directly without a sound card or MIDI loopback.

### A/B comparison and reference history (`scripts/bench.ps1`)

`scripts/bench.ps1` orchestrates building, pinning, interleaving, comparing, and
recording `perf-bench` in PowerShell (works in both Windows PowerShell 5.1 and
PowerShell 7; no external modules and no Python). Default `TargetCpu` is
`x86-64-v3` to match `cargo truce build`; pass `-TargetCpu baseline` for baseline
x86-64 builds. Benchmark builds use persistent per-side Cargo target directories
under the target root: `<TargetRoot>/base` and `<TargetRoot>/candidate`.
`-TargetDir` sets that root; otherwise the root is
`$env:CARGO_TARGET_DIR\bench-targets` when `CARGO_TARGET_DIR` is set, or
`<worktree>\target\bench-targets`. `RUSTFLAGS` and `CARGO_TARGET_DIR` are passed
only to child cargo processes, so the calling shell's environment is never
modified. To avoid PowerShell `-File` switch-argument quirks, omit a switch for
false (for example do not pass `-OverlayHarness:$false` to
`powershell.exe -File`).

One-click tasks and OpenChamber actions mirror each other:

- `BENCH quick-report` (`-Mode Quick`): builds the current worktree and runs one
  pinned full report (`perf-bench` still fails non-zero on callback allocations).
- `BENCH compare-vs-develop` (`-Mode Compare`): interleaved A/B comparison
  against `-BaseRef` (default `origin/develop`) using merge-base of `HEAD` and
  `BaseRef`.
- `BENCH record-develop-reference` (`-Mode Record`): appends one clean reference
  run to the local history CSV.
- `BENCH history-trend` (`-Mode History`): summarizes step increases in that
  history.

Agents can load the same workflow on demand with the project skill
`@benchmark-compare` (`.opencode/skills/benchmark-compare/SKILL.md`). Agents ask
for confirmation before running a benchmark, ideally while planning an
audio-thread change. It is small enough to delegate to a low-cost agent: run
these scripts after approval, read the results, and report verdicts without
editing source.

```powershell
# Quick report on the current worktree (about 15-30s once its candidate cache is warm;
# the first build compiles dependencies into that cache).
scripts/bench.ps1 -Mode Quick

# Full pre-merge PR comparison: 8 interleaved AB/BA pairs on logical core 0.
# Builds candidate from the current worktree (uncommitted edits included, marked dirty=1)
# and base from an exported merge-base source snapshot without creating a git worktree.
scripts/bench.ps1 -Mode Compare

# Pin to a specific performance core (verify which logical indices are P-cores on hybrid CPUs).
scripts/bench.ps1 -Mode Compare -CoreIndex 6 -Pairs 10

# Force strict exit code 1 when a CPU, callback-allocation, or memory increase regresses
# (by default local runs are advisory and exit 0 after printing results).
scripts/bench.ps1 -Mode Compare -FailOnRegression

# Use the candidate's benchmark harness on base too (isolates DSP changes when a PR
# edits benchmark scenarios, or tests harness parity itself).
scripts/bench.ps1 -Mode Compare -OverlayHarness

# Append a clean develop reference run to local history and view step increases.
# Run on a consistent reference machine after merging to develop.
git switch develop
# Pull latest develop before recording references (updates working tree cleanly).
git pull --ff-only origin develop
scripts/bench.ps1 -Mode Record
scripts/bench.ps1 -Mode History
```

How `Compare` works and where it stores files:

- **Source snapshot (no git worktree):** base source is exported with
  `git archive` into a plain folder under `%LOCALAPPDATA%\OrbitFM\perf-bench-work\base-src`
  (override the parent folder with `-WorkDir`). It is NOT a git worktree: nothing
  is added to `git worktree list` or `scripts/clean-worktree.ps1`, and your
  current checkout is never switched or modified. A small state file records
  what was extracted; when the base commit (and overlay harness content) have
  not changed, extraction is skipped entirely so file timestamps stay untouched
  and Cargo sees no source changes.
- **Isolated Cargo target caches:** builds use persistent `<TargetRoot>/base`
  and `<TargetRoot>/candidate` directories, where `-TargetDir` sets
  `TargetRoot`; otherwise it is `$env:CARGO_TARGET_DIR\bench-targets` or
  `<worktree>\target\bench-targets`. The directories are never shared between
  different source trees: only the base snapshot is built in `base`, and only
  the current worktree is built in `candidate`. This isolation prevents a
  correctness bug where building base then candidate in one shared
  `CARGO_TARGET_DIR` made Cargo treat the root `perf-bench` package unit as
  `Fresh` after base overwrote `target/release/perf-bench.exe`, silently
  reusing base's binary for candidate. Increment 12 confirmed identical
  executable SHA256 hashes and base struct sizes in the candidate report.
  Separate target directories make that Cargo collision impossible by
  construction, and the script asserts that each reported executable is inside
  its requested target directory.

  On the first run, third-party dependencies compile once per side. Later runs
  reuse each side's cache: an unchanged base snapshot is a Cargo `Fresh`
  no-op, while candidate rebuilds only changed crate sources. `Quick` and
  `Record` use the `candidate` cache for the current worktree. Builds remain
  **sequential** and both executables are copied into the run's `bin/` folder
  before warm-up and interleaved runs. Legacy `target-base` and `target-head`
  folders from earlier script versions are removed automatically inside the
  marker-verified `-WorkDir`; the persistent per-side target directories are
  not removed.
- **Harness availability on base:** if the merge-base commit predates
  `perf-bench`, the script automatically overlays the candidate's benchmark
  harness onto base source so both sides still run the exact same scenarios and
  label the report `[candidate harness overlaid]`. If base has `perf-bench` and
  candidate edited `src/bin/perf_bench`, it warns that deltas may reflect changed
  benchmark code; pass `-OverlayHarness` to force identical harness code.
- **Execution:** one warm-up base/candidate pair is discarded, then `-Pairs`
  (default 8) measured pairs run pinned to logical processor `-CoreIndex` at
  `High` process priority with counterbalanced order (`base -> head` on odd
  pairs, `head -> base` on even pairs). Both sides get identical `rustc`,
  `RUSTFLAGS`, and environment. Raw per-run CSVs, `comparison.csv`, and
  `summary.md` are saved in `target/bench-results/compare-<timestamp>/`
  (gitignored). `-Smoke` uses tiny windows to verify the script quickly in a few
  seconds and must never be used for PR verdicts.
- **Verdicts and thresholds:** per scenario, `core_pct_median` is compared by
  paired per-pair percentage deltas (base vs candidate run of the same pair
  index), reporting median paired delta and effective threshold
  `max(ThresholdPct, NoiseFloorPct, paired IQR / 2)` (default `-ThresholdPct 5.0`,
  `-NoiseFloorPct 2.0`). Verdicts are `Improved`, `Regressed`, `Inconclusive`
  (above threshold but inside noise band), or `Unchanged`. Any non-zero head
  `process_alloc` count/bytes overrides CPU verdict to `Regressed` (and already
  makes `perf-bench` exit non-zero immediately). Memory metrics are compared
  separately by median byte delta (default tolerance 256 bytes for per-instance
  heap; struct sizes report their exact change). If scenario lists differ between
  base and candidate, unmatched scenarios are listed as skipped rather than
  silently dropped.
- **History storage and environment matching:** `Record` refuses a dirty working
  tree unless `-AllowDirtyRecord` is passed and appends to
  `%LOCALAPPDATA%\OrbitFM\bench-history\develop-history.csv` (override folder with
  `-HistoryDir`). History CSV is outside git and survives `cargo clean`. Because
  per-PR thresholds can miss many small cumulative increases (ten PRs each +3%
  combine to ~+34%), `History` compares consecutive recorded commits to find
  step increases, and only compares rows matching the latest recorded run's
  `rustc` version, `target_cpu`, and `core_index` (reporting how many rows were
  excluded for different environment settings). `-HistoryCount` (default 20)
  limits how many recent commits are shown.

### Profiling on demand (not per PR)

Profilers answer *where* CPU or heap time goes; they are too invasive to gate PRs
and perturb absolute timings. Run one when A/B or `History` confirms a real
regression, or before an optimization increment, then confirm any fix with
`scripts/bench.ps1 -Mode Compare`. The benchmark executable is ideal to profile
because its MIDI workload is deterministic and needs no sound card, GUI, or MIDI
loopback.

```powershell
# 1. Install samply once (sampling profiler producing Firefox Profiler flamegraphs/timelines).
cargo install samply

# 2. Build release with PDB line symbols WITHOUT disabling optimizations.
$env:CARGO_PROFILE_RELEASE_DEBUG = '1'
cargo build --release --locked --bin perf-bench

# 3. Restore default release debug info setting for subsequent builds.
Remove-Item Env:CARGO_PROFILE_RELEASE_DEBUG

# 4. Run samply from an ADMINISTRATOR PowerShell terminal (Windows ETW requires elevation).
# Find the built binary path (plain release profile lands at target/release/perf-bench.exe):
samply record target/release/perf-bench.exe --mode full --scenario xy_modulated_16_b64 --out target/bench-results/profile.csv
```

Other profiler options on Windows:

- **wpr.exe** (already installed at `C:\Windows\system32\wpr.exe`): built-in ETW
  CPU recording with Windows Performance Analyzer (`wpr -start CPU`, run
  workload, `wpr -stop trace.etl` — run elevated).
- **Intel VTune Profiler**: optional heavier tool with hardware counters (IPC,
  cache/branch metrics) and thread timelines useful for multi-instance spikes.
- For heap call-site details beyond the benchmark's exact allocation counts and
  byte budgets, DHAT/Callgrind via Linux or WSL2 can profile a Linux build; keep
  that separate from native Windows MSVC wall-time baselines.

## Install into a host

The official CLI installs enabled formats with:

```powershell
cargo truce install --clap --vst3
```

On Windows, VST3 installation defaults to the system directory and may require
an elevated shell. To install VST3 for the current user without elevation, run
`cargo truce install --vst3 --user`. See the README for its install location and
Ableton Live setup. Use `cargo truce build --clap --vst3` to build and inspect
bundles without installing them into host plugin directories.

## Parallel work with Git worktrees

A branch isolates commits; a worktree also gives that branch its own working
directory. A separate worktree is useful when working on multiple tasks at once,
but is unnecessary for a single task. The worktrees share the Git repository,
not uncommitted files. A branch can normally be checked out in only one
worktree at a time.

For example, from the main project directory, create a sibling worktree on a
new agent branch based on the latest remote `develop`:

```powershell
# Fetch the base branch without changing the current checkout.
git fetch origin develop
# Create an isolated directory and branch for the task.
git worktree add -b agent/example C:\ProgrammationSSD\OrbitFM-agent-example origin/develop
# Inspect the new worktree before starting work.
git -C C:\ProgrammationSSD\OrbitFM-agent-example status
```

Replace `example` and the directory name with a unique task name. Open the new
directory in VS Code and work there; the original checkout remains on its
current branch. The branches share history, so review and integrate the task
branch through your normal workflow after committing.

By default, Cargo builds in each worktree's own `target` directory, which uses
additional disk space. An explicitly shared `CARGO_TARGET_DIR` also shares build
outputs. Installing a plugin writes to a shared host location, so installing
from one worktree can replace the version installed from another.

When finished, inspect the worktree and ensure its changes are committed and
integrated before removing it. Removal also deletes that worktree's files,
including ignored build artifacts:

```powershell
# Check all worktrees and the task's working tree.
git worktree list
# Check for changes before removal.
git -C C:\ProgrammationSSD\OrbitFM-agent-example status --short
# Remove the clean worktree only after verifying its contents and integration.
git worktree remove C:\ProgrammationSSD\OrbitFM-agent-example
```

Removing the worktree does not delete its branch. Worktrees isolate working
files, not access to the filesystem or network.

To reuse the configured agent worktrees instead, select **WORKTREE clean** from
the Agents Run button and enter a worktree number in the task terminal. The
script refuses worktrees with uncommitted or untracked changes, fetches
`origin/develop`, and checks it out in detached HEAD mode. It then lists local
branches merged into that commit and
asks for confirmation before deleting them. It excludes `develop` and
branches checked out in any worktree. Branches are shared across worktrees;
Git may refuse deletion if a branch has unmerged upstream commits. The script
does not delete build artifacts, remove worktrees, or delete remote branches.
Stop any agent using the selected worktree before running it. Run `git fetch`
again before starting a new task if `develop` may have advanced.
The task and script run from the main checkout, not from the worktree being
switched. The script also accepts `-WorktreePath` for direct use.

The task and script need to be present in the workspace from which the task is
run; switching that workspace to a commit that does not contain them removes
their tracked copies from that checkout.

## Other useful Truce commands

```powershell
cargo truce new <name> --instrument
cargo truce doctor
cargo truce build --debug
cargo truce install --clap
cargo truce install --vst3
cargo truce run
```

See the [Truce CLI reference](https://truce.audio/docs/reference/cli/) for the
complete command and option set.
