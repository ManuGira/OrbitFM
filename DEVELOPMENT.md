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

Run the plugin in Truce's standalone host for local audio/MIDI testing:

```powershell
cargo truce run
```

Use `cargo truce run --debug` for faster development builds.

The live pitch spiral requests a repaint only when its displayed snapshot
changes. An editor-side worker checks for changes every 5 ms while the editor
is open; spiral-triggered requests are spaced at least 33 ms apart. Mouse,
host, and other editor events can independently repaint the interface.
Compare CPU usage under the same audio, MIDI, window, and build-profile
conditions when evaluating GUI optimizations.

### MIDI and CPU benchmark

The Python benchmark requires [uv](https://docs.astral.sh/uv/) and a MIDI
loopback device. On Windows, create a loopback port using a MIDI loopback
driver, then select that port as the standalone's MIDI input. The Python output
port and Truce input port must refer to the same loopback connection; opening
an unrelated MIDI device will not send notes to OrbitFM.

```powershell
# List available MIDI output ports.
uv run --script tools\midi_cpu_benchmark.py --list-ports
# Start the debug standalone and route its input to the loopback port.
cargo truce run --debug -- --midi-input "OrbitFM Loop"
```

In another terminal, find the standalone process ID and run the benchmark:

```powershell
# Find the process ID of the standalone, not cargo or the Truce CLI.
Get-Process OrbitFM.standalone
# Send ten notes per second and record CPU samples to a new CSV file.
uv run --script tools\midi_cpu_benchmark.py --pid 1234 --port "OrbitFM Loop" --output benchmark.csv
```

Replace the port name and PID with the actual values. The script runs a
10-second idle baseline, 30 seconds of playback and a 5-second cooldown by
default; `--help` lists the rate, note length, sampling and timing options.
It releases active notes on exit and refuses to overwrite an existing CSV.
The CPU column is process CPU time divided by wall time and the number of
logical CPUs, comparable to Windows Task Manager's process CPU percentage.
Samples are labeled by their interval's starting phase and split at phase
boundaries when scheduling permits. The script reports time-weighted average
CPU for each phase, late note scheduling and how many note-ons were sent; it
cannot confirm MIDI was received. Port names can differ between the Python
output list and the standalone's input list.
GPU usage is not recorded. Keep the preset, audio device, buffer size, build
profile, editor tab and MIDI routing identical when comparing runs.

### Synthetic DSP benchmark

Run the optimized benchmark from the repository root:

```powershell
# Measure the engine and individual DSP components.
cargo bench --locked --bench dsp_bench
```

It measures held voices at 48 kHz with three carrier operators, both with and
without pitch routing, as well as isolated component calls. It reports the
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
