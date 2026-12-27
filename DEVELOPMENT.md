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

The test command includes the oscillator, engine, and Truce plugin tests. The
separate **Windows rt-paranoid** job runs
`cargo test --locked --features rt-paranoid` to evaluate Truce's real-time
allocation guard in the existing plugin test driver.

An administrator may select **Windows Rust** as a required status check in the
`develop` branch protection rules or ruleset after it has appeared on a pull
request. Configuring enforcement is an administrator decision. Do not require
**Windows rt-paranoid** until its Windows runner result has been reviewed. If
it fails or cannot run, follow up by inspecting that job's log, recording the
failure, and resolving the runner or Truce limitation before requiring it.
The [initial PR run](https://github.com/ManuGira/OrbitFM/actions/runs/43527615199)
reported `action_required` with no jobs, so neither Windows test outcome was
demonstrated. An administrator should inspect and resolve the required action,
then rerun the workflow and review both jobs' logs, including `rt-paranoid`.
These checks do not build or validate installed plugin bundles or exercise a
physical audio device.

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

###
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
`-C target-cpu=x86-64-v3`.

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
