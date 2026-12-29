//! Full-callback CPU and memory benchmark for OrbitFM.
//!
//! Measures the exported `Plugin` wrapper through Truce's `process_chunked`
//! path over preallocated stereo buffers with scripted or held MIDI workloads.
//! Outputs long-format CSV (`scenario,metric,value`) and a Markdown summary,
//! and exits non-zero on real-time heap allocations, non-finite audio, broken
//! patch output, or invalid CLI arguments.

mod harness;
mod memory;
mod scenarios;

#[cfg(not(feature = "rt-paranoid"))]
#[global_allocator]
static GLOBAL_ALLOC: memory::CountingAllocator = memory::CountingAllocator;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use harness::{MemoryReport, RunConfig, ScenarioResult, format_metric_value};

struct Cli {
    mode: Mode,
    scenario_filters: Vec<String>,
    out_path: PathBuf,
    git_sha: Option<String>,
    git_dirty: Option<u8>,
    target_cpu: String,
    rustc_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Full,
    Smoke,
}

fn print_usage() {
    println!(
        "Usage: perf-bench [--mode full|smoke] [--scenario NAME ...] [--out CSV] \
         [--git-sha SHA] [--git-dirty 0|1] [--target-cpu CPU] [--rustc-version STR]"
    );
}

fn parse_cli() -> Result<Option<Cli>, String> {
    parse_cli_from(std::env::args().skip(1))
}

fn parse_cli_from<I>(args: I) -> Result<Option<Cli>, String>
where
    I: IntoIterator<Item = String>,
{
    let mut mode = Mode::Full;
    let mut scenario_filters = Vec::new();
    let mut out_path = PathBuf::from("target/bench-results/perf-bench-latest.csv");
    let mut git_sha = None;
    let mut git_dirty = None;
    let mut target_cpu = "unspecified".to_string();
    let mut rustc_version = None;

    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            print_usage();
            return Ok(None);
        }
        let value = match arg.as_str() {
            "--mode" | "--scenario" | "--out" | "--git-sha" | "--git-dirty" | "--target-cpu"
            | "--rustc-version" => args
                .next()
                .ok_or_else(|| format!("missing value for {arg}"))?,
            other => return Err(format!("unknown argument: {other}")),
        };
        match arg.as_str() {
            "--mode" => {
                mode = match value.as_str() {
                    "full" => Mode::Full,
                    "smoke" => Mode::Smoke,
                    other => {
                        return Err(format!("invalid --mode {other} (expected full or smoke)"));
                    }
                };
            }
            "--scenario" => scenario_filters.push(value),
            "--out" => out_path = PathBuf::from(value),
            "--git-sha" => git_sha = Some(value),
            "--git-dirty" => {
                git_dirty = Some(match value.as_str() {
                    "0" => 0,
                    "1" => 1,
                    other => return Err(format!("invalid --git-dirty {other} (expected 0 or 1)")),
                });
            }
            "--target-cpu" => target_cpu = sanitize_csv_field(&value),
            "--rustc-version" => rustc_version = Some(sanitize_csv_field(&value)),
            _ => {}
        }
    }

    Ok(Some(Cli {
        mode,
        scenario_filters,
        out_path,
        git_sha,
        git_dirty,
        target_cpu,
        rustc_version,
    }))
}

fn sanitize_csv_field(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            ',' | '\n' | '\r' => ' ',
            other => other,
        })
        .collect()
}

fn run_command_text(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(sanitize_csv_field(trimmed))
    }
}

fn push_row(csv: &mut String, scenario: &str, metric: &str, value: f64) {
    let _ = writeln!(csv, "{scenario},{metric},{}", format_metric_value(value));
}

fn build_csv(
    cli: &Cli,
    git_sha: &str,
    git_dirty: u8,
    rustc_version: &str,
    memory: &MemoryReport,
    results: &[ScenarioResult],
) -> String {
    let mut csv = String::with_capacity(16_384);
    csv.push_str("scenario,metric,value\n");
    csv.push_str(&format!("meta,git_sha,{git_sha}\n"));
    push_row(&mut csv, "meta", "git_dirty", f64::from(git_dirty));
    csv.push_str(&format!("meta,rustc,{rustc_version}\n"));
    csv.push_str(&format!("meta,target_cpu,{}\n", cli.target_cpu));
    push_row(
        &mut csv,
        "meta",
        "counting_allocator_active",
        if memory.heap_bytes_per_instance >= 0.0 {
            1.0
        } else {
            0.0
        },
    );

    push_row(
        &mut csv,
        "global",
        "size_of_params_bytes",
        memory.size_of_params_bytes as f64,
    );
    push_row(
        &mut csv,
        "global",
        "size_of_engine_bytes",
        memory.size_of_engine_bytes as f64,
    );
    push_row(
        &mut csv,
        "global",
        "size_of_plugin_struct_bytes",
        memory.size_of_plugin_struct_bytes as f64,
    );
    push_row(
        &mut csv,
        "global",
        "heap_bytes_per_instance",
        memory.heap_bytes_per_instance,
    );

    for r in results {
        push_row(&mut csv, r.name, "block_size", r.block_size as f64);
        push_row(&mut csv, r.name, "sample_rate", r.sample_rate);
        push_row(
            &mut csv,
            r.name,
            "ns_per_sample_median",
            r.ns_per_sample_median,
        );
        push_row(&mut csv, r.name, "core_pct_mean", r.core_pct_mean);
        push_row(&mut csv, r.name, "core_pct_median", r.core_pct_median);
        push_row(&mut csv, r.name, "block_us_p50", r.block_us_p50);
        push_row(&mut csv, r.name, "block_us_p95", r.block_us_p95);
        push_row(&mut csv, r.name, "block_us_p99", r.block_us_p99);
        push_row(&mut csv, r.name, "block_us_max", r.block_us_max);
        push_row(&mut csv, r.name, "block_budget_us", r.block_budget_us);
        push_row(&mut csv, r.name, "deadline_miss_pct", r.deadline_miss_pct);
        push_row(
            &mut csv,
            r.name,
            "process_alloc_count",
            r.process_alloc_count,
        );
        push_row(
            &mut csv,
            r.name,
            "process_alloc_bytes",
            r.process_alloc_bytes,
        );
        push_row(&mut csv, r.name, "output_peak", f64::from(r.output_peak));
        push_row(
            &mut csv,
            r.name,
            "pitch_span_st",
            f64::from(r.pitch_span_st),
        );
    }
    csv
}

fn build_markdown(memory: &MemoryReport, results: &[ScenarioResult]) -> String {
    let mut md = String::with_capacity(4_096);
    md.push_str("| Scenario | Core % (median) | ns/sample (median) | Block p50 us | Block p99 us (budget) | Deadline miss % | Process alloc (calls / B) | Pitch span st |\n");
    md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|\n");
    for r in results {
        let alloc_text = if r.process_alloc_count >= 0.0 {
            format!(
                "{:.0} / {:.0}",
                r.process_alloc_count, r.process_alloc_bytes
            )
        } else {
            "n/a (rt-paranoid)".to_string()
        };
        md.push_str(&format!(
            "| {} | {:.3}% | {:.1} | {:.2} | {:.2} ({:.0}) | {:.2}% | {} | {:.2} |\n",
            r.name,
            r.core_pct_median,
            r.ns_per_sample_median,
            r.block_us_p50,
            r.block_us_p99,
            r.block_budget_us,
            r.deadline_miss_pct,
            alloc_text,
            r.pitch_span_st
        ));
    }
    if memory.heap_bytes_per_instance >= 0.0 {
        md.push_str(&format!(
            "\nMemory: params size = {} B, engine size = {} B, plugin wrapper inline size = {} B, measured heap per instance = {:.1} B ({:.1} KiB).\n",
            memory.size_of_params_bytes,
            memory.size_of_engine_bytes,
            memory.size_of_plugin_struct_bytes,
            memory.heap_bytes_per_instance,
            memory.heap_bytes_per_instance / 1024.0
        ));
    } else {
        md.push_str(&format!(
            "\nMemory: params size = {} B, engine size = {} B, plugin wrapper inline size = {} B; heap delta not measured under rt-paranoid.\n",
            memory.size_of_params_bytes, memory.size_of_engine_bytes, memory.size_of_plugin_struct_bytes
        ));
    }
    md
}

fn main() -> ExitCode {
    let cli = match parse_cli() {
        Ok(Some(cli)) => cli,
        Ok(None) => return ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("perf-bench argument error: {message}");
            return ExitCode::FAILURE;
        }
    };

    let mut specs = scenarios::scenario_specs();
    if !cli.scenario_filters.is_empty() {
        specs.retain(|spec| cli.scenario_filters.iter().any(|name| name == spec.name));
    }
    if specs.is_empty() {
        let valid = scenarios::scenario_specs()
            .iter()
            .map(|s| s.name)
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!("perf-bench: no scenarios matched. Available scenarios: {valid}");
        return ExitCode::FAILURE;
    }

    // Touch lazy DSP lookup tables before scenario timing (mirrors steady state
    // after the first note rather than first-ever process cold start).
    harness::warm_static_luts();

    let cfg = match cli.mode {
        Mode::Full => RunConfig::full(),
        Mode::Smoke => RunConfig::smoke(),
    };

    let mut results = Vec::with_capacity(specs.len());
    for spec in &specs {
        let result = harness::run_scenario(spec, cfg);
        if spec.expect_sound {
            if result.output_peak <= 1e-3 {
                eprintln!(
                    "perf-bench: scenario {} produced near-silent output (peak {}); patch may be muted or invalid",
                    spec.name, result.output_peak
                );
                return ExitCode::FAILURE;
            }
        } else if result.output_peak >= 1e-6 {
            eprintln!(
                "perf-bench: idle scenario {} produced non-silent output (peak {})",
                spec.name, result.output_peak
            );
            return ExitCode::FAILURE;
        }
        if result.process_alloc_count >= 0.0
            && (result.process_alloc_count > 0.0 || result.process_alloc_bytes > 0.0)
        {
            eprintln!(
                "perf-bench: real-time heap allocation detected in {}: {} allocation calls, {} bytes",
                spec.name, result.process_alloc_count, result.process_alloc_bytes
            );
            return ExitCode::FAILURE;
        }
        results.push(result);
    }

    let memory = harness::measure_memory_report(scenarios::SAMPLE_RATE, 64);
    let git_sha = cli
        .git_sha
        .clone()
        .or_else(|| run_command_text("git", &["rev-parse", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());
    let git_dirty = match cli.git_dirty {
        Some(value) => value,
        None => {
            let dirty = Command::new("git")
                .args(["status", "--porcelain", "--untracked-files=no"])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .is_some_and(|out| !out.stdout.is_empty());
            u8::from(dirty)
        }
    };
    let rustc_version = cli
        .rustc_version
        .clone()
        .or_else(|| run_command_text("rustc", &["--version"]))
        .unwrap_or_else(|| "unknown".to_string());

    let csv = build_csv(&cli, &git_sha, git_dirty, &rustc_version, &memory, &results);
    if let Some(parent) = cli.out_path.parent().filter(|p| !p.as_os_str().is_empty())
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!("perf-bench: could not create {}: {error}", parent.display());
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(&cli.out_path, csv) {
        eprintln!(
            "perf-bench: could not write {}: {error}",
            cli.out_path.display()
        );
        return ExitCode::FAILURE;
    }

    println!("{}", build_markdown(&memory, &results));
    println!(
        "Metadata: commit={git_sha}, dirty={git_dirty}, rustc={rustc_version}, target_cpu={}, mode={}",
        cli.target_cpu,
        match cli.mode {
            Mode::Full => "full",
            Mode::Smoke => "smoke",
        }
    );
    println!("CSV written to {}", cli.out_path.display());

    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parser_handles_filters_modes_and_invalid_values() {
        let cli = parse_cli_from([
            "--mode".to_string(),
            "smoke".to_string(),
            "--scenario".to_string(),
            "idle_b64".to_string(),
            "--scenario".to_string(),
            "xy_modulated_16_b64".to_string(),
            "--git-dirty".to_string(),
            "1".to_string(),
            "--target-cpu".to_string(),
            "x86-64-v3".to_string(),
        ])
        .expect("valid args")
        .expect("run action");
        assert_eq!(cli.mode, Mode::Smoke);
        assert_eq!(
            cli.scenario_filters,
            vec!["idle_b64", "xy_modulated_16_b64"]
        );
        assert_eq!(cli.git_dirty, Some(1));
        assert_eq!(cli.target_cpu, "x86-64-v3");
        assert_eq!(cli.rustc_version, None);

        assert!(parse_cli_from(["--mode".to_string(), "debug".to_string()]).is_err());
        assert!(parse_cli_from(["--git-dirty".to_string(), "2".to_string()]).is_err());
        assert!(parse_cli_from(["--unknown-flag".to_string()]).is_err());
        assert!(parse_cli_from(["--mode".to_string()]).is_err());
    }

    #[test]
    fn csv_sanitization_strips_commas_and_newlines() {
        assert_eq!(sanitize_csv_field("a,b\nc"), "a b c");
    }
}
