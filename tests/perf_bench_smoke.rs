//! Integration smoke test for the `perf-bench` binary.
//!
//! Runs `perf-bench --mode smoke` in its own child process (single-threaded, so
//! global heap-footprint deltas are not perturbed by parallel unit-test threads)
//! and asserts structural, real-time allocation, and memory budget invariants.
//! Never asserts wall-clock timing thresholds so shared CI runners stay reliable.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

// Mirrors the measured heap footprint per instance (~119.5 KB on x86_64 MSVC
// release with ~80 KiB ScopeBuffer). ~20% headroom for small additions; catches
// large per-instance buffers or leaks.
#[cfg(not(feature = "rt-paranoid"))]
const HEAP_BYTES_PER_INSTANCE_BUDGET: f64 = 144_000.0;

const EXPECTED_SCENARIOS: [&str; 13] = [
    "idle_b64",
    "idle_b128",
    "idle_b256",
    "idle_b512",
    "voices1_b64",
    "voices4_b64",
    "voices8_b64",
    "voices16_b64",
    "voices16_b256",
    "heavy_tune_feedback_16_b64",
    "xy_modulated_16_b64",
    "env_pitch_mod_16_b64",
    "midi_automation_stress_b64",
];

fn parse_csv(csv_text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut lines = csv_text.lines();
    assert_eq!(
        lines.next(),
        Some("scenario,metric,value"),
        "unexpected CSV header"
    );
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split(',');
        let scenario = parts.next().expect("scenario field");
        let metric = parts.next().expect("metric field");
        let value = parts.next().expect("value field");
        assert!(parts.next().is_none(), "extra CSV column in line `{line}`");
        assert!(
            map.insert(format!("{scenario}:{metric}"), value.to_string())
                .is_none(),
            "duplicate metric row in line `{line}`"
        );
    }
    map
}

#[test]
fn perf_bench_smoke_respects_allocation_and_memory_budgets() {
    let out_path: PathBuf = std::env::temp_dir().join(format!(
        "orbitfm-perf-bench-smoke-{}.csv",
        std::process::id()
    ));
    let _ = fs::remove_file(&out_path);

    let output = Command::new(env!("CARGO_BIN_EXE_perf-bench"))
        .args([
            "--mode",
            "smoke",
            "--out",
            out_path.to_str().expect("utf8 temp path"),
            "--git-sha",
            "smoke-test",
            "--git-dirty",
            "0",
            "--target-cpu",
            "test-target",
            "--rustc-version",
            "test-rustc",
        ])
        .output()
        .expect("spawn perf-bench binary");

    assert!(
        output.status.success(),
        "perf-bench failed (status {:?})\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let csv_text = fs::read_to_string(&out_path).expect("read smoke CSV output");
    let _ = fs::remove_file(&out_path);
    let metrics = parse_csv(&csv_text);

    assert_eq!(
        metrics.get("meta:git_sha").map(String::as_str),
        Some("smoke-test")
    );
    assert_eq!(
        metrics.get("meta:rustc").map(String::as_str),
        Some("test-rustc")
    );

    let get = |scenario: &str, metric: &str| -> f64 {
        let key = format!("{scenario}:{metric}");
        metrics
            .get(&key)
            .unwrap_or_else(|| panic!("missing metric {metric} for scenario {scenario}"))
            .parse::<f64>()
            .unwrap_or_else(|e| panic!("non-numeric metric {key}: {e}"))
    };

    for scenario in EXPECTED_SCENARIOS {
        let p50 = get(scenario, "block_us_p50");
        let p95 = get(scenario, "block_us_p95");
        let p99 = get(scenario, "block_us_p99");
        let max = get(scenario, "block_us_max");
        assert!(p50 > 0.0, "{scenario}: p50 must be positive, got {p50}");
        assert!(
            p50 <= p95 && p95 <= p99 && p99 <= max,
            "{scenario}: percentiles out of order"
        );

        let core_pct = get(scenario, "core_pct_median");
        let ns_per_sample = get(scenario, "ns_per_sample_median");
        assert!(
            core_pct.is_finite() && core_pct > 0.0,
            "{scenario}: invalid core_pct {core_pct}"
        );
        assert!(
            ns_per_sample.is_finite() && ns_per_sample > 0.0,
            "{scenario}: invalid ns_per_sample {ns_per_sample}"
        );

        let deadline_miss = get(scenario, "deadline_miss_pct");
        assert!(
            (0.0..=100.0).contains(&deadline_miss),
            "{scenario}: deadline_miss_pct out of range: {deadline_miss}"
        );

        let peak = get(scenario, "output_peak");
        if scenario.starts_with("idle_") {
            assert!(peak < 1e-6, "{scenario}: expected silence, got peak {peak}");
            assert_eq!(get(scenario, "pitch_span_st"), 0.0);
        } else {
            assert!(peak > 1e-3, "{scenario}: expected sound, got peak {peak}");
        }

        if scenario.starts_with("voices") {
            assert!(
                get(scenario, "pitch_span_st") < 0.01,
                "{scenario}: default voice patch should not modulate pitch"
            );
        } else if scenario.starts_with("heavy_tune")
            || scenario.starts_with("xy_modulated")
            || scenario.starts_with("env_pitch_mod")
        {
            assert!(
                get(scenario, "pitch_span_st") > 1.0,
                "{scenario}: expected active pitch modulation, span={} st",
                get(scenario, "pitch_span_st")
            );
        }

        #[cfg(not(feature = "rt-paranoid"))]
        {
            assert_eq!(
                get(scenario, "process_alloc_count"),
                0.0,
                "{scenario}: heap allocation calls occurred in process"
            );
            assert_eq!(
                get(scenario, "process_alloc_bytes"),
                0.0,
                "{scenario}: heap bytes allocated in process"
            );
        }
        #[cfg(feature = "rt-paranoid")]
        {
            assert_eq!(get(scenario, "process_alloc_count"), -1.0);
            assert_eq!(get(scenario, "process_alloc_bytes"), -1.0);
        }
    }

    let size_params = get("global", "size_of_params_bytes");
    let size_engine = get("global", "size_of_engine_bytes");
    let size_plugin = get("global", "size_of_plugin_struct_bytes");
    assert!(
        size_params > 0.0 && size_params <= 44_000.0,
        "params size {size_params} out of budget"
    );
    assert!(
        size_engine > 0.0 && size_engine <= 8_448.0,
        "engine size {size_engine} out of budget"
    );
    assert!(
        size_plugin > 0.0 && size_plugin <= 8_512.0,
        "plugin wrapper size {size_plugin} out of budget"
    );

    #[cfg(not(feature = "rt-paranoid"))]
    {
        let heap_per_instance = get("global", "heap_bytes_per_instance");
        assert!(
            heap_per_instance > 0.0,
            "heap per instance should be positive"
        );
        assert!(
            heap_per_instance <= HEAP_BYTES_PER_INSTANCE_BUDGET,
            "heap per instance {heap_per_instance} B exceeds {HEAP_BYTES_PER_INSTANCE_BUDGET} B budget"
        );
        assert_eq!(get("meta", "counting_allocator_active"), 1.0);
    }
    #[cfg(feature = "rt-paranoid")]
    {
        assert_eq!(get("global", "heap_bytes_per_instance"), -1.0);
        assert_eq!(get("meta", "counting_allocator_active"), 0.0);
    }

    assert_eq!(get("meta", "git_dirty"), 0.0);
}
