//! Optional allocation and explicit-copy counters.
//!
//! The counting allocator exists only in builds with the `profiling` feature. It
//! may be installed as `#[global_allocator]` by a profiling binary (never by the
//! library itself), so production binaries are unaffected. Copy counting is
//! explicit: it must be called at a known copy site by an instrumented harness.

#[cfg(feature = "profiling")]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(feature = "profiling")]
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static DEALLOCATIONS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static REALLOCATIONS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static BYTES_ALLOCATED: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static BYTES_FREED: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static COPY_OPERATIONS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "profiling")]
static COPY_BYTES: AtomicU64 = AtomicU64::new(0);

/// Snapshot of allocation counters. All counters are exact for the process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocSnapshot {
    pub enabled: bool,
    pub allocations: u64,
    pub deallocations: u64,
    pub reallocations: u64,
    pub bytes_allocated: u64,
    pub bytes_freed: u64,
    pub live_bytes: u64,
    pub copy_operations: u64,
    pub copy_bytes: u64,
}

/// Records a known byte copy. No-op outside profiling builds.
#[inline]
pub fn count_copy(bytes: usize) {
    #[cfg(feature = "profiling")]
    {
        COPY_OPERATIONS.fetch_add(1, Ordering::Relaxed);
        COPY_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
    }
    #[cfg(not(feature = "profiling"))]
    let _ = bytes;
}

#[cfg(feature = "profiling")]
fn subtract_saturating(counter: &AtomicU64, value: u64) {
    let _ = counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        Some(current.saturating_sub(value))
    });
}

/// Returns the current counters, or an all-zero snapshot in non-profiling builds.
pub fn allocation_snapshot() -> AllocSnapshot {
    #[cfg(not(feature = "profiling"))]
    {
        AllocSnapshot {
            enabled: false,
            allocations: 0,
            deallocations: 0,
            reallocations: 0,
            bytes_allocated: 0,
            bytes_freed: 0,
            live_bytes: 0,
            copy_operations: 0,
            copy_bytes: 0,
        }
    }
    #[cfg(feature = "profiling")]
    {
        AllocSnapshot {
            enabled: true,
            allocations: ALLOCATIONS.load(Ordering::Relaxed),
            deallocations: DEALLOCATIONS.load(Ordering::Relaxed),
            reallocations: REALLOCATIONS.load(Ordering::Relaxed),
            bytes_allocated: BYTES_ALLOCATED.load(Ordering::Relaxed),
            bytes_freed: BYTES_FREED.load(Ordering::Relaxed),
            live_bytes: LIVE_BYTES.load(Ordering::Relaxed),
            copy_operations: COPY_OPERATIONS.load(Ordering::Relaxed),
            copy_bytes: COPY_BYTES.load(Ordering::Relaxed),
        }
    }
}

/// Global allocator wrapper that feeds the counters above.
///
/// Only a dedicated profiling binary should declare this as `#[global_allocator]`.
#[cfg(feature = "profiling")]
pub struct CountingAllocator;

#[cfg(feature = "profiling")]
unsafe impl std::alloc::GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        // SAFETY: forwards to System with the caller-provided layout.
        let pointer = unsafe { std::alloc::System.alloc(layout) };
        if !pointer.is_null() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            BYTES_ALLOCATED.fetch_add(layout.size() as u64, Ordering::Relaxed);
            LIVE_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: `pointer` was allocated with `layout` by this allocator.
        unsafe { std::alloc::System.dealloc(pointer, layout) };
        DEALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES_FREED.fetch_add(layout.size() as u64, Ordering::Relaxed);
        subtract_saturating(&LIVE_BYTES, layout.size() as u64);
    }

    unsafe fn realloc(
        &self,
        pointer: *mut u8,
        layout: std::alloc::Layout,
        new_size: usize,
    ) -> *mut u8 {
        // SAFETY: forwards to System with a valid layout and the old allocation.
        let new_pointer = unsafe { std::alloc::System.realloc(pointer, layout, new_size) };
        if !new_pointer.is_null() {
            REALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            BYTES_FREED.fetch_add(layout.size() as u64, Ordering::Relaxed);
            BYTES_ALLOCATED.fetch_add(new_size as u64, Ordering::Relaxed);
            subtract_saturating(&LIVE_BYTES, layout.size() as u64);
            LIVE_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        new_pointer
    }
}

#[cfg(all(test, feature = "profiling"))]
mod tests {
    use super::*;

    #[test]
    fn counters_track_live_bytes() {
        // The library never installs itself as the global allocator; call the
        // wrapper directly so the test does not depend on the test harness's allocator.
        use std::alloc::{GlobalAlloc, Layout};
        let layout = Layout::from_size_align(128, 8).unwrap();
        let before = allocation_snapshot();
        // SAFETY: `layout` has non-zero size and the pointer is released below.
        let pointer = unsafe { CountingAllocator.alloc(layout) };
        assert!(!pointer.is_null());
        let during = allocation_snapshot();
        assert_eq!(during.allocations, before.allocations + 1);
        assert_eq!(during.bytes_allocated, before.bytes_allocated + 128);
        assert_eq!(during.live_bytes, before.live_bytes + 128);
        // SAFETY: `pointer` came from this allocator with the same layout.
        unsafe { CountingAllocator.dealloc(pointer, layout) };
        let after = allocation_snapshot();
        assert_eq!(after.deallocations, during.deallocations + 1);
        assert_eq!(after.bytes_freed, during.bytes_freed + 128);
        assert_eq!(after.live_bytes, before.live_bytes);
    }

    #[test]
    fn copy_counter_is_explicit() {
        let before = allocation_snapshot();
        count_copy(1234);
        count_copy(2);
        let after = allocation_snapshot();
        assert_eq!(after.copy_operations, before.copy_operations + 2);
        assert_eq!(after.copy_bytes, before.copy_bytes + 1236);
    }
}
