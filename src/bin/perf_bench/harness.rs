//! Preallocated full-callback benchmark loop and summary statistics.
//!
//! Timing runs through `process_chunked` on the exported `Plugin` type, the same
//! sub-block chunking entry point every Truce format wrapper uses. Only the
//! `process_chunked` call is inside the `Instant` interval; event preparation,
//! buffer construction, percentile math, and allocation-counter bookkeeping all
//! run outside it.

use std::hint::black_box;
use std::mem::size_of;
use std::sync::Arc;
use std::time::Instant;

use orbit_fm::{OrbitFm, OrbitFmParams, Plugin};
use truce::core::chunked_process::{ChunkedProcess, process_chunked};
use truce::core::events::{EVENT_LIST_PREALLOC, Event, EventBody, EventList, TransportInfo};
use truce::core::plugin::PluginRuntime;
use truce::params::{ParamInfo, Params};
use truce::prelude::{
    AudioBuffer, AudioConfig, InitContext, PluginExport, PluginLogic, ProcessContext, ProcessMode,
};

use crate::memory;
use crate::scenarios::{
    SAMPLE_RATE, SCRIPT_PERIOD_SAMPLES, ScenarioSpec, Workload, build_stress_script,
    fill_script_block_events, held_note_events,
};

#[derive(Clone, Copy, Debug)]
pub struct RunConfig {
    pub warmup_blocks: usize,
    pub dynamic_warmup_blocks: usize,
    pub windows: usize,
    pub window_blocks: usize,
}

impl RunConfig {
    pub fn full() -> Self {
        Self {
            warmup_blocks: 128,
            // One full 0.8 s script period so stealing/release tails reach steady state.
            dynamic_warmup_blocks: SCRIPT_PERIOD_SAMPLES / 64,
            windows: 20,
            window_blocks: 64,
        }
    }

    pub fn smoke() -> Self {
        Self {
            warmup_blocks: 16,
            dynamic_warmup_blocks: 32,
            windows: 2,
            window_blocks: 8,
        }
    }
}

#[derive(Debug)]
pub struct ScenarioResult {
    pub name: &'static str,
    pub block_size: usize,
    pub sample_rate: f64,
    pub ns_per_sample_median: f64,
    pub core_pct_mean: f64,
    pub core_pct_median: f64,
    pub block_us_p50: f64,
    pub block_us_p95: f64,
    pub block_us_p99: f64,
    pub block_us_max: f64,
    pub block_budget_us: f64,
    pub deadline_miss_pct: f64,
    /// `-1` when the counting allocator is not installed (`rt-paranoid` builds).
    pub process_alloc_count: f64,
    /// `-1` when the counting allocator is not installed (`rt-paranoid` builds).
    pub process_alloc_bytes: f64,
    pub output_peak: f32,
    pub pitch_span_st: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct MemoryReport {
    pub size_of_params_bytes: usize,
    pub size_of_engine_bytes: usize,
    pub size_of_plugin_struct_bytes: usize,
    /// `-1` when the counting allocator is not installed (`rt-paranoid` builds).
    pub heap_bytes_per_instance: f64,
}

pub fn init_plugin_with_patch(
    sample_rate: f64,
    block_size: usize,
    patch: fn(&OrbitFmParams),
) -> Plugin {
    let mut plugin = <Plugin as PluginExport>::create();
    plugin.init();
    patch(plugin.params());
    let config = AudioConfig::new(sample_rate, block_size).with_process_mode(ProcessMode::Realtime);
    plugin.reset(&config);
    let params = plugin.params();
    params.set_sample_rate(sample_rate);
    params.snap_smoothers();
    plugin
}

/// Warms the `OnceLock` pitch and sine lookup tables with one active note block
/// before any benchmark timing, so first-ever LUT construction is not timed.
pub fn warm_static_luts() {
    let params = OrbitFmParams::default();
    let mut state = <OrbitFm as PluginLogic>::init(&params, &InitContext::new(None));
    <OrbitFm as PluginLogic>::reset(&mut state, &params, &AudioConfig::new(SAMPLE_RATE, 256));

    let mut channel = [0.0_f32; 256];
    let mut outputs: [&mut [f32]; 1] = [&mut channel[..]];
    let mut audio = AudioBuffer::from_slices_checked(&[], &mut outputs, 256);
    let mut events = EventList::with_capacity(4);
    events.push(Event::new(
        0,
        EventBody::NoteOn {
            group: 0,
            channel: 0,
            note: 69,
            velocity: 100,
        },
    ));
    let mut out_events = EventList::with_capacity(4);
    let transport = TransportInfo::default();
    let mut context = ProcessContext::new(&transport, SAMPLE_RATE, 256, &mut out_events);
    let status =
        <OrbitFm as PluginLogic>::process(&mut state, &params, &mut audio, &events, &mut context);
    black_box((status, audio.num_samples()));
}

/// Linear-interpolated percentile of an ascending-sorted slice (`p` in 0..=1).
/// Returns `0.0` for an empty slice.
pub fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let position = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = (lower + 1).min(sorted.len() - 1);
    let fraction = position - lower as f64;
    sorted[lower] + (sorted[upper] - sorted[lower]) * fraction
}

pub fn core_pct_from_ns_per_sample(ns_per_sample: f64, sample_rate: f64) -> f64 {
    ns_per_sample * sample_rate / 1e7
}

pub fn deadline_miss_pct(misses: usize, total_blocks: usize) -> f64 {
    if total_blocks == 0 {
        return 0.0;
    }
    misses as f64 * 100.0 / total_blocks as f64
}

/// Formats numbers compactly without losing timing precision: whole numbers
/// print as integers, others with six decimal places.
pub fn format_metric_value(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        format!("{value:.6}")
    }
}

struct EventBank {
    held_events: EventList,
    empty_events: EventList,
    stress_script: Vec<(usize, EventBody)>,
    dynamic_events: EventList,
    block_size: usize,
}

impl EventBank {
    fn new(workload: Workload, block_size: usize) -> Self {
        let (held_events, stress_script) = match workload {
            Workload::HeldNotes { voices } => (held_note_events(voices), Vec::new()),
            Workload::DynamicScript => (EventList::with_capacity(0), build_stress_script()),
        };
        Self {
            held_events,
            empty_events: EventList::with_capacity(EVENT_LIST_PREALLOC),
            stress_script,
            dynamic_events: EventList::with_capacity(EVENT_LIST_PREALLOC),
            block_size,
        }
    }

    fn events_for(
        &mut self,
        workload: Workload,
        block_index: usize,
        abs_start: usize,
    ) -> &EventList {
        match workload {
            Workload::HeldNotes { .. } => {
                if block_index == 0 {
                    &self.held_events
                } else {
                    &self.empty_events
                }
            }
            Workload::DynamicScript => {
                let block_pos = abs_start % SCRIPT_PERIOD_SAMPLES;
                fill_script_block_events(
                    &self.stress_script,
                    block_pos,
                    self.block_size,
                    &mut self.dynamic_events,
                );
                &self.dynamic_events
            }
        }
    }
}

struct BlockBuffers {
    out_storage: Vec<Vec<f32>>,
    sub_event_scratch: EventList,
    output_events: EventList,
    param_infos: Vec<ParamInfo>,
    params_arc: Arc<OrbitFmParams>,
    min_subblock_samples: u32,
    transport_template: TransportInfo,
    sample_rate: f64,
    block_size: usize,
}

struct BlockSample {
    ns: f64,
    alloc: Option<memory::AllocCounts>,
    peak: f32,
}

impl BlockBuffers {
    fn new(plugin: &Plugin, sample_rate: f64, block_size: usize) -> Self {
        let params_arc = plugin.params_arc();
        let param_infos = params_arc.param_infos();
        Self {
            out_storage: vec![vec![0.0_f32; block_size]; 2],
            sub_event_scratch: EventList::with_capacity(EVENT_LIST_PREALLOC),
            output_events: EventList::with_capacity(EVENT_LIST_PREALLOC),
            param_infos,
            params_arc,
            min_subblock_samples: <Plugin as PluginRuntime>::info()
                .automation
                .min_subblock_samples,
            transport_template: TransportInfo::default(),
            sample_rate,
            block_size,
        }
    }

    fn process_block(&mut self, plugin: &mut Plugin, events: &EventList) -> BlockSample {
        self.output_events.clear();
        let mut transport = self.transport_template;
        let mut alloc = None;
        let ns;

        {
            // Disjoint channel halves from split_at_mut; each slice is block_size long.
            let (ch0, ch1) = self.out_storage.split_at_mut(1);
            let mut out_refs: [&mut [f32]; 2] = [ch0[0].as_mut_slice(), ch1[0].as_mut_slice()];
            let mut audio = AudioBuffer::from_slices_checked(&[], &mut out_refs, self.block_size);
            let args = ChunkedProcess {
                events,
                sub_event_scratch: &mut self.sub_event_scratch,
                transport: &mut transport,
                sample_rate: self.sample_rate,
                process_mode: ProcessMode::Realtime,
                output_events: &mut self.output_events,
                params_fn: None,
                meters_fn: None,
                param_infos: &self.param_infos,
                min_subblock_samples: self.min_subblock_samples,
            };

            let counts_before = memory::thread_alloc_counts();
            let start = Instant::now();
            let status = process_chunked(
                plugin,
                self.params_arc.as_ref() as &dyn Params,
                &mut audio,
                args,
            );
            ns = start.elapsed().as_secs_f64() * 1e9;
            let counts_after = memory::thread_alloc_counts();

            black_box(status);
            if let (Some(before), Some(after)) = (counts_before, counts_after) {
                alloc = Some(memory::AllocCounts {
                    calls: after.calls.saturating_sub(before.calls),
                    bytes: after.bytes.saturating_sub(before.bytes),
                });
            }
        }

        let mut peak = 0.0_f32;
        for &sample in &self.out_storage[0] {
            assert!(
                sample.is_finite(),
                "non-finite audio sample in benchmark output"
            );
            peak = peak.max(sample.abs());
        }

        BlockSample { ns, alloc, peak }
    }
}

pub fn run_scenario(spec: &ScenarioSpec, cfg: RunConfig) -> ScenarioResult {
    let sample_rate = SAMPLE_RATE;
    let block_size = spec.block_size;
    let mut plugin = init_plugin_with_patch(sample_rate, block_size, spec.patch);
    let mut buffers = BlockBuffers::new(&plugin, sample_rate, block_size);
    let mut bank = EventBank::new(spec.workload, block_size);

    let total_warmup_blocks = match spec.workload {
        Workload::HeldNotes { .. } => cfg.warmup_blocks,
        Workload::DynamicScript => cfg.dynamic_warmup_blocks,
    };

    for warmup_block in 0..total_warmup_blocks {
        let abs_start = warmup_block * block_size;
        let events = bank.events_for(spec.workload, warmup_block, abs_start);
        black_box(buffers.process_block(&mut plugin, events).ns);
    }

    let timed_block_count = cfg.windows * cfg.window_blocks;
    assert!(
        timed_block_count > 0,
        "benchmark must time at least one block"
    );
    let window_samples = (cfg.window_blocks * block_size) as f64;
    let budget_ns = block_size as f64 / sample_rate * 1e9;

    let mut block_ns = Vec::with_capacity(timed_block_count);
    let mut window_ns = Vec::with_capacity(cfg.windows);
    let mut deadline_misses = 0_usize;
    let mut alloc_calls = 0_u64;
    let mut alloc_bytes = 0_u64;
    let mut counting_active = true;
    let mut output_peak = 0.0_f32;
    let mut pitch_min = f32::INFINITY;
    let mut pitch_max = f32::NEG_INFINITY;

    for window in 0..cfg.windows {
        let mut window_total_ns = 0.0_f64;
        for in_window in 0..cfg.window_blocks {
            let block_index = total_warmup_blocks + window * cfg.window_blocks + in_window;
            let abs_start = block_index * block_size;
            let events = bank.events_for(spec.workload, block_index, abs_start);
            let sample = buffers.process_block(&mut plugin, events);
            block_ns.push(sample.ns);
            window_total_ns += sample.ns;
            if sample.ns > budget_ns {
                deadline_misses += 1;
            }
            if sample.peak > output_peak {
                output_peak = sample.peak;
            }
            match sample.alloc {
                Some(delta) => {
                    alloc_calls = alloc_calls.saturating_add(delta.calls);
                    alloc_bytes = alloc_bytes.saturating_add(delta.bytes);
                }
                None => counting_active = false,
            }
        }
        window_ns.push(window_total_ns / window_samples);

        if let Some(frame) = plugin.params().pitch_snapshot.read_latest()
            && let Some(voice) = frame
                .displayed_voice
                .filter(|v| *v < frame.result_pitches.len())
        {
            for &pitch in &frame.result_pitches[voice] {
                pitch_min = pitch_min.min(pitch);
                pitch_max = pitch_max.max(pitch);
            }
        }
    }

    block_ns.sort_by(f64::total_cmp);
    window_ns.sort_by(f64::total_cmp);

    let ns_per_sample_median = percentile_sorted(&window_ns, 0.5);
    let mean_ns_per_sample = window_ns.iter().sum::<f64>() / window_ns.len() as f64;
    let pitch_span_st = if pitch_min.is_finite() && pitch_max.is_finite() {
        (pitch_max - pitch_min).max(0.0)
    } else {
        0.0
    };

    ScenarioResult {
        name: spec.name,
        block_size,
        sample_rate,
        ns_per_sample_median,
        core_pct_mean: core_pct_from_ns_per_sample(mean_ns_per_sample, sample_rate),
        core_pct_median: core_pct_from_ns_per_sample(ns_per_sample_median, sample_rate),
        block_us_p50: percentile_sorted(&block_ns, 0.5) / 1e3,
        block_us_p95: percentile_sorted(&block_ns, 0.95) / 1e3,
        block_us_p99: percentile_sorted(&block_ns, 0.99) / 1e3,
        block_us_max: block_ns.last().copied().unwrap_or(0.0) / 1e3,
        block_budget_us: budget_ns / 1e3,
        deadline_miss_pct: deadline_miss_pct(deadline_misses, timed_block_count),
        process_alloc_count: alloc_metric(counting_active, alloc_calls),
        process_alloc_bytes: alloc_metric(counting_active, alloc_bytes),
        output_peak,
        pitch_span_st,
    }
}

fn alloc_metric(counting_active: bool, value: u64) -> f64 {
    if counting_active { value as f64 } else { -1.0 }
}

pub fn measure_memory_report(sample_rate: f64, block_size: usize) -> MemoryReport {
    let size_of_params_bytes = size_of::<OrbitFmParams>();
    let size_of_engine_bytes = size_of::<<OrbitFm as PluginLogic>::DspState>();
    let size_of_plugin_struct_bytes = size_of::<Plugin>();

    let heap_bytes_per_instance = match memory::live_heap_bytes() {
        None => -1.0,
        Some(_) => {
            const COUNT: usize = 16;
            // Prewarm create/init/reset/process/drop cycles so shared lazy caches
            // and system allocator free lists are warm before baseline.
            for _ in 0..COUNT {
                let mut plugin = init_plugin_with_patch(sample_rate, block_size, |_| {});
                let mut buffers = BlockBuffers::new(&plugin, sample_rate, block_size);
                let empty_events = EventList::with_capacity(EVENT_LIST_PREALLOC);
                black_box(buffers.process_block(&mut plugin, &empty_events).ns);
            }

            let mut live_holders = Vec::with_capacity(COUNT);
            let before = memory::live_heap_bytes().unwrap_or(0);
            for _ in 0..COUNT {
                live_holders.push(init_plugin_with_patch(sample_rate, block_size, |_| {}));
            }
            black_box(&live_holders);
            let after = memory::live_heap_bytes().unwrap_or(0);
            let delta = (after - before).max(0) as f64 / COUNT as f64;
            drop(live_holders);
            delta
        }
    };

    MemoryReport {
        size_of_params_bytes,
        size_of_engine_bytes,
        size_of_plugin_struct_bytes,
        heap_bytes_per_instance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_handles_empty_single_and_even_length_inputs() {
        assert_eq!(percentile_sorted(&[], 0.5), 0.0);
        assert_eq!(percentile_sorted(&[5.0], 0.99), 5.0);
        let values = [10.0, 20.0, 30.0, 40.0];
        assert_eq!(percentile_sorted(&values, 0.0), 10.0);
        assert_eq!(percentile_sorted(&values, 1.0), 40.0);
        assert_eq!(percentile_sorted(&values, 0.5), 25.0);
        assert_eq!(percentile_sorted(&values, 0.25), 17.5);
        assert_eq!(percentile_sorted(&values, -1.0), 10.0);
        assert_eq!(percentile_sorted(&values, 2.0), 40.0);
    }

    #[test]
    fn core_percentage_and_deadline_math_match_realtime_budgets() {
        assert!((core_pct_from_ns_per_sample(1_000.0, 48_000.0) - 4.8).abs() < 1e-12);
        assert!((core_pct_from_ns_per_sample(0.0, 48_000.0)).abs() < 1e-12);
        assert!((deadline_miss_pct(2, 200) - 1.0).abs() < 1e-12);
        assert_eq!(deadline_miss_pct(0, 0), 0.0);
    }

    #[test]
    fn metric_value_formatting_keeps_integers_exact_and_floats_precise() {
        assert_eq!(format_metric_value(0.0), "0");
        assert_eq!(format_metric_value(-1.0), "-1");
        assert_eq!(format_metric_value(81_920.0), "81920");
        assert_eq!(format_metric_value(3.25), "3.250000");
    }
}

#[cfg(test)]
mod size_budget_tests {
    use super::*;

    // Measured on x86_64 MSVC (Dec 2026): OrbitFmParams = 35,704 B, engine = 6,856 B,
    // Plugin wrapper inline struct = 6,928 B. Budgets leave ~23% headroom.
    const PARAMS_SIZE_BUDGET_BYTES: usize = 44_000;
    const ENGINE_SIZE_BUDGET_BYTES: usize = 8_448;
    const PLUGIN_STRUCT_SIZE_BUDGET_BYTES: usize = 8_512;

    #[test]
    fn params_and_plugin_struct_sizes_stay_within_budget() {
        let params_size = size_of::<OrbitFmParams>();
        let engine_size = size_of::<<OrbitFm as PluginLogic>::DspState>();
        let plugin_size = size_of::<Plugin>();
        assert!(
            params_size <= PARAMS_SIZE_BUDGET_BYTES,
            "OrbitFmParams size {params_size} B exceeds {PARAMS_SIZE_BUDGET_BYTES} B budget"
        );
        assert!(
            engine_size <= ENGINE_SIZE_BUDGET_BYTES,
            "engine size {engine_size} B exceeds {ENGINE_SIZE_BUDGET_BYTES} B budget"
        );
        assert!(
            plugin_size <= PLUGIN_STRUCT_SIZE_BUDGET_BYTES,
            "Plugin struct size {plugin_size} B exceeds {PLUGIN_STRUCT_SIZE_BUDGET_BYTES} B budget"
        );
    }
}
