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

## Standalone

Run the plugin in Truce's standalone host for local audio/MIDI testing:

```powershell
cargo truce run
```

Use `cargo truce run --debug` for faster development builds.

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
