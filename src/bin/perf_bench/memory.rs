//! Heap allocation counters for the benchmark process.
//!
//! The counting allocator wraps `std::alloc::System` and keeps per-thread
//! allocation counters for the calling ("audio") thread plus global live-heap
//! tracking for per-instance footprint deltas. It is disabled under
//! `rt-paranoid` because Truce installs its own `#[global_allocator]` then;
//! in those builds the query functions return `None`.

#[cfg(not(feature = "rt-paranoid"))]
use std::alloc::{GlobalAlloc, Layout, System};
#[cfg(not(feature = "rt-paranoid"))]
use std::cell::Cell;
#[cfg(not(feature = "rt-paranoid"))]
use std::sync::atomic::{AtomicI64, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocCounts {
    pub calls: u64,
    pub bytes: u64,
}

#[cfg(not(feature = "rt-paranoid"))]
pub struct CountingAllocator;

#[cfg(not(feature = "rt-paranoid"))]
static LIVE_BYTES: AtomicI64 = AtomicI64::new(0);

#[cfg(not(feature = "rt-paranoid"))]
thread_local! {
    static THREAD_ALLOC_CALLS: Cell<u64> = const { Cell::new(0) };
    static THREAD_ALLOC_BYTES: Cell<u64> = const { Cell::new(0) };
}

#[cfg(not(feature = "rt-paranoid"))]
fn record_alloc(bytes: usize) {
    LIVE_BYTES.fetch_add(bytes as i64, Ordering::Relaxed);
    let bytes_u64 = u64::try_from(bytes).unwrap_or(u64::MAX);
    // `try_with` never panics if a thread-local destructor already ran.
    let _ = THREAD_ALLOC_CALLS.try_with(|c| c.set(c.get().saturating_add(1)));
    let _ = THREAD_ALLOC_BYTES.try_with(|c| c.set(c.get().saturating_add(bytes_u64)));
}

#[cfg(not(feature = "rt-paranoid"))]
fn record_dealloc(bytes: usize) {
    LIVE_BYTES.fetch_sub(bytes as i64, Ordering::Relaxed);
}

#[cfg(not(feature = "rt-paranoid"))]
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: layout is forwarded unchanged to the process system allocator.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: GlobalAlloc callers pass only pointers previously returned by
        // this allocator with the matching layout and size.
        unsafe { System.dealloc(ptr, layout) };
        record_dealloc(layout.size());
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: layout is forwarded unchanged to the process system allocator.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: caller guarantees ptr and layout refer to a live allocation
        // from this allocator and new_size is a valid non-zero size.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() {
            let old_size = layout.size();
            let delta = new_size as i64 - old_size as i64;
            LIVE_BYTES.fetch_add(delta, Ordering::Relaxed);
            let new_size_u64 = u64::try_from(new_size).unwrap_or(u64::MAX);
            let _ = THREAD_ALLOC_CALLS.try_with(|c| c.set(c.get().saturating_add(1)));
            let _ = THREAD_ALLOC_BYTES.try_with(|c| c.set(c.get().saturating_add(new_size_u64)));
        }
        new_ptr
    }
}

/// Returns allocation calls and allocated bytes on the calling thread since
/// thread start, or `None` when the counting allocator is not installed.
pub fn thread_alloc_counts() -> Option<AllocCounts> {
    #[cfg(feature = "rt-paranoid")]
    {
        None
    }
    #[cfg(not(feature = "rt-paranoid"))]
    {
        let calls = THREAD_ALLOC_CALLS.try_with(|c| c.get()).unwrap_or(0);
        let bytes = THREAD_ALLOC_BYTES.try_with(|c| c.get()).unwrap_or(0);
        Some(AllocCounts { calls, bytes })
    }
}

/// Returns current process live heap bytes tracked by this allocator, or
/// `None` when the counting allocator is not installed.
pub fn live_heap_bytes() -> Option<i64> {
    #[cfg(feature = "rt-paranoid")]
    {
        None
    }
    #[cfg(not(feature = "rt-paranoid"))]
    {
        Some(LIVE_BYTES.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::{live_heap_bytes, thread_alloc_counts};

    #[test]
    fn availability_matches_rt_paranoid_feature() {
        #[cfg(not(feature = "rt-paranoid"))]
        {
            assert!(thread_alloc_counts().is_some());
            assert!(live_heap_bytes().is_some());
        }
        #[cfg(feature = "rt-paranoid")]
        {
            assert!(thread_alloc_counts().is_none());
            assert!(live_heap_bytes().is_none());
        }
    }

    // Thread-local counters are isolated from other threads running tests in
    // parallel. Process-global live heap deltas are asserted in the
    // single-threaded child process via tests/perf_bench_smoke.rs instead.
    #[cfg(not(feature = "rt-paranoid"))]
    #[test]
    fn thread_counters_track_heap_allocation_on_calling_thread() {
        let before = thread_alloc_counts().expect("counting allocator active");
        let buffer = vec![0_u8; 4_096];
        let after_alloc = thread_alloc_counts().expect("counting allocator active");
        std::hint::black_box(&buffer);
        drop(buffer);

        assert!(after_alloc.calls > before.calls);
        assert!(after_alloc.bytes - before.bytes >= 4_096);
    }
}
