---
name: Benchmark Compare
description: Run OrbitFM A/B CPU and memory benchmarks against origin/develop with scripts/bench.ps1, interpret verdicts versus noise, and report results. Use when asked to benchmark, compare performance, check CPU or memory regressions, or record and inspect develop benchmark history.
---

# Benchmark Compare

Use the existing PowerShell benchmark harness and compiled `perf-bench`
binary. The script produces the measurements and verdicts; do not reimplement
its statistics or edit Rust/DSP code unless the user explicitly asks for an
optimization or fix.

## Ask before running

Do not start any benchmark run (`-Mode Compare`, `Quick`, or `Record`) without
the user's explicit confirmation unless their current request already asks for
it. Read-only `-Mode History` is fine when requested.

- When work touches audio-thread code (`src/dsp/`, `src/engine/`,
  `src/plugin/`, or audio-thread code in `src/visualization.rs`), ask while
  planning or implementing: "As this implementation touches DSP and/or
  audio-thread code, the performance may be affected. Should I run the
  benchmark comparison when implementation is finished?"
- Before running a comparison that was not already approved, ask:
  "Should I run the benchmark comparison against `origin/develop` now?"
- Wait for an explicit yes. If the user declines, do not run it and note:
  `A/B benchmark skipped (declined by user)`.

## Guardrails

- Work from the current worktree only. Do not switch branches, reset, clean,
  or create git worktrees.
- Only run the benchmark scripts and read their output. Do not edit source,
  benchmark scenarios, thresholds, or `AGENTS.md` to change results.
- Never run two benchmark or `perf-bench` jobs at once on the same machine;
  concurrent runs corrupt each other's timings.
- Release builds only. Never benchmark debug builds or `--features rt-paranoid`.
- Never cite `-Smoke`, `-Pairs 1`, or `-Mode Quick` as A/B regression evidence.
- Do not push, merge, or open a PR unless the user asks.
- Run `git status --short` first and include the `dirty=0/1` flag in the report
  (uncommitted edits are included in the candidate build and marked dirty).
- If `origin/develop` may be stale, run `git fetch origin develop` before
  comparing so the merge-base is current. Do not merge or rebase it into the
  branch.

## Standard PR comparison

From the repo root:

```powershell
# Full 8-pair interleaved A/B comparison vs origin/develop merge-base.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/bench.ps1 -Mode Compare
```

Wait for completion (roughly under a minute with warm Cargo caches, longer
when dependencies recompile). The script prints a Markdown summary and saves:

- `target/bench-results/compare-<timestamp>/summary.md`
- `target/bench-results/compare-<timestamp>/comparison.csv`
- raw pair CSVs plus `bin/base-perf-bench.exe` and
  `bin/candidate-perf-bench.exe` in the same run folder.

Use these options only when needed:

- `-OverlayHarness`: run the candidate's `perf-bench` harness on the base side
  too. Use when the branch changed `src/bin/perf_bench` or the script warned
  harness files differ. The script auto-overlays if the base commit predates
  `perf-bench`.
- `-CoreIndex N`: pin another logical processor if the user asks or core 0 is
  unsuitable. Default is `0`.
- `-Pairs 12`: rerun with more pairs when an important scenario is
  `Inconclusive`; do not reuse the previous run's numbers.
- `-FailOnRegression`: only when the user requests strict exit code 1 on a
  real regression.
- `-TargetCpu baseline`: only when requested; never mix target-cpu values in
  one comparison.
- Never pass `-Smoke` for PR evidence; it is only for fast script self-checks.

## Quick snapshot and reference history

- One-sided quick report (not A/B evidence):
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/bench.ps1 -Mode Quick`
- Record a `develop` reference run: only on clean `develop` after merge, on a
  consistent reference machine:
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/bench.ps1 -Mode Record`
  (refuses a dirty tree unless `-AllowDirtyRecord` is passed).
- Inspect recorded steps:
  `powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/bench.ps1 -Mode History`
  History lives outside git at
  `%LOCALAPPDATA%\OrbitFM\bench-history\develop-history.csv` and is filtered to
  the latest environment (`rustc`, `target_cpu`, `core_index`).

## Reading and reporting results

Include in the reply:

1. Headline counts from the script summary:
   `N regressed, M improved; memory changed: ...; callback allocation regression: ...`.
2. Environment details: base and candidate SHAs, `dirty=` flags, `rustc`
   version, `target-cpu`, pinned logical core, pair count, harness overlay
   note, and every script warning (especially the Balanced power plan warning
   or affinity/priority warnings).
3. The scenario table and memory comparison table from `summary.md`
   verbatim (same columns and numbers).
4. The saved report path.

Verdict meanings:

- `Improved` / `Regressed`: paired median delta exceeds both the relative
  threshold (default 5%) and the paired noise band (`max(2% floor, IQR/2)`).
  Only these are confirmed CPU changes.
- `Inconclusive`: exceeds the 5% threshold but is inside the noise band. It
  proves neither improvement nor regression; never call it a regression. If
  the scenario matters, suggest a fresh run with more pairs, AC power plus a
  High Performance plan, and/or a P-core `-CoreIndex`.
- `Unchanged`: within threshold.
- Callback allocations: `perf-bench` exits non-zero on any callback allocation,
  and any candidate `process_alloc_count`/`bytes` above zero overrides a
  scenario verdict to `Regressed`. Treat this as a hard failure.
- Memory comparison: report median byte deltas for `heap_bytes_per_instance`
  (default 256 B tolerance) and exact struct sizes `size_of_params_bytes`,
  `size_of_engine_bytes`, `size_of_plugin_struct_bytes`. Report
  `MemoryIncreased` / memory-changed status honestly.
- `n/a` / `NotMeasured` means the metric was not collected; do not guess.
- Only compare runs from the same `rustc` version, `target-cpu`, release
  profile, and machine/power state. Raw CPU percentages from different
  environments are not comparable.

If a confirmed `Regressed` verdict or callback allocation regression appears,
report the affected scenarios and numbers, suggest profiling with `samply`
(see `DEVELOPMENT.md`) or a follow-up fix, and ask before editing DSP/source.

## Example user request

> `@benchmark-compare` Compare this branch against `origin/develop`, paste the
> tables, and list warnings. Do not edit files.
