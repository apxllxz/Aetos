//! Opt-in CPU-side accounting for command submission.
//!
//! `AETOS_QUEUE_TRACE=1` turns on counters that sit beside the normal command
//! path. The report has three layers, so a long gap can be attributed rather
//! than inferred from the frame counter alone:
//!
//! - title calls into the queue proxy, split by graphics and compute lists;
//! - time spent in the host's `submit` for each real queue;
//! - time spent inside D3D12 `ExecuteCommandLists` itself, plus synchronous
//!   execute-and-wait groups.
//!
//! With the flag off this module does one cached boolean check at each hook.
//! The GPU timestamp gaps remain in [`crate::cardzones`]; these counters say
//! whether the CPU spent the corresponding wall time recording/translating,
//! waiting in the host, or outside the layer altogether.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const GFX: usize = 0;
const COMPUTE: usize = 1;
const OTHER: usize = 2;

struct Counter {
    calls: AtomicU64,
    lists: AtomicU64,
    ns: AtomicU64,
    max_ns: AtomicU64,
}

impl Counter {
    const fn new() -> Self {
        Self {
            calls: AtomicU64::new(0),
            lists: AtomicU64::new(0),
            ns: AtomicU64::new(0),
            max_ns: AtomicU64::new(0),
        }
    }

    fn add(&self, lists: usize, ns: u64) {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.lists.fetch_add(lists as u64, Ordering::Relaxed);
        self.ns.fetch_add(ns, Ordering::Relaxed);
        bump_max(&self.max_ns, ns);
    }

    fn take(&self) -> (u64, u64, u64, u64) {
        (
            self.calls.swap(0, Ordering::Relaxed),
            self.lists.swap(0, Ordering::Relaxed),
            self.ns.swap(0, Ordering::Relaxed),
            self.max_ns.swap(0, Ordering::Relaxed),
        )
    }
}

static TITLE: [Counter; 3] = [Counter::new(), Counter::new(), Counter::new()];
/// Indexed by the real host queue ([`crate::queues::GRAPHICS`], COMPUTE).
static HOST_SUBMIT: [Counter; 2] = [Counter::new(), Counter::new()];
static HOST_EXECUTE: [Counter; 2] = [Counter::new(), Counter::new()];
/// One synchronous execute-and-wait group, including the wait for its fence.
static SYNC_GROUP: Counter = Counter::new();
static TITLE_GAP_NS: AtomicU64 = AtomicU64::new(0);
static TITLE_GAP_CALLS: AtomicU64 = AtomicU64::new(0);
static TITLE_GAP_MAX_NS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Last return from a title ExecuteCommandLists call on this thread.
    static TITLE_LAST_RETURN: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn flag_on(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim).map(str::to_ascii_lowercase).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_on(std::env::var("AETOS_QUEUE_TRACE").ok().as_deref()))
}

fn bump_max(slot: &AtomicU64, value: u64) {
    let mut old = slot.load(Ordering::Relaxed);
    while value > old {
        match slot.compare_exchange_weak(old, value, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(now) => old = now,
        }
    }
}

fn title_slot(kind: u32) -> usize {
    // D3D12_COMMAND_LIST_TYPE_DIRECT = 0, COMPUTE = 2, COPY = 3.
    match kind {
        0 => GFX,
        2 => COMPUTE,
        _ => OTHER,
    }
}

/// An in-flight title `ExecuteCommandLists` call. Drop records its duration
/// and becomes the start of the same thread's outside-the-layer gap.
pub(crate) struct TitleCall {
    slot: usize,
    lists: usize,
    started: Instant,
}

pub(crate) fn title_call(kind: u32, lists: usize) -> Option<TitleCall> {
    if !enabled() {
        return None;
    }
    let started = Instant::now();
    TITLE_LAST_RETURN.with(|last| {
        if let Some(previous) = last.get() {
            let gap = started.saturating_duration_since(previous).as_nanos() as u64;
            TITLE_GAP_CALLS.fetch_add(1, Ordering::Relaxed);
            TITLE_GAP_NS.fetch_add(gap, Ordering::Relaxed);
            bump_max(&TITLE_GAP_MAX_NS, gap);
        }
    });
    Some(TitleCall {
        slot: title_slot(kind),
        lists,
        started,
    })
}

impl Drop for TitleCall {
    fn drop(&mut self) {
        let ended = Instant::now();
        TITLE[self.slot].add(
            self.lists,
            ended.duration_since(self.started).as_nanos() as u64,
        );
        TITLE_LAST_RETURN.with(|last| last.set(Some(ended)));
    }
}

/// Time from the entry of `Host::submit` until it returns (including lock or
/// fence waits when the selected path has them).
pub(crate) struct HostSubmit {
    queue: usize,
    lists: usize,
    started: Instant,
}

pub(crate) fn host_submit(queue: usize, lists: usize) -> Option<HostSubmit> {
    if !enabled() {
        return None;
    }
    Some(HostSubmit {
        queue: queue.min(COMPUTE),
        lists,
        started: Instant::now(),
    })
}

impl Drop for HostSubmit {
    fn drop(&mut self) {
        HOST_SUBMIT[self.queue].add(self.lists, self.started.elapsed().as_nanos() as u64);
    }
}

/// One real D3D12 `ExecuteCommandLists` call, excluding the fence signal
/// that follows it.
pub(crate) struct HostExecute {
    queue: usize,
    lists: usize,
    started: Instant,
}

pub(crate) fn host_execute(queue: usize, lists: usize) -> Option<HostExecute> {
    if !enabled() {
        return None;
    }
    Some(HostExecute {
        queue: queue.min(COMPUTE),
        lists,
        started: Instant::now(),
    })
}

impl Drop for HostExecute {
    fn drop(&mut self) {
        HOST_EXECUTE[self.queue].add(self.lists, self.started.elapsed().as_nanos() as u64);
    }
}

pub(crate) struct SyncGroup {
    started: Instant,
}

pub(crate) fn sync_group() -> Option<SyncGroup> {
    enabled().then(|| SyncGroup {
        started: Instant::now(),
    })
}

impl Drop for SyncGroup {
    fn drop(&mut self) {
        SYNC_GROUP.add(1, self.started.elapsed().as_nanos() as u64);
    }
}

fn ms_per_frame(ns: u64, frames: f64) -> f64 {
    ns as f64 / 1_000_000.0 / frames
}

/// Logs one window and clears its counters. Called from the same periodic
/// report as the GPU timestamp gaps, so both lines cover the same frame span.
pub(crate) fn report(frames: f64) {
    if !enabled() {
        return;
    }
    let frames = frames.max(1.0);
    let title: Vec<_> = TITLE.iter().map(Counter::take).collect();
    let submit: Vec<_> = HOST_SUBMIT.iter().map(Counter::take).collect();
    let execute: Vec<_> = HOST_EXECUTE.iter().map(Counter::take).collect();
    let (sync_calls, _, sync_ns, sync_max_ns) = SYNC_GROUP.take();
    let gap_ns = TITLE_GAP_NS.swap(0, Ordering::Relaxed);
    let gap_calls = TITLE_GAP_CALLS.swap(0, Ordering::Relaxed);
    let gap_max_ns = TITLE_GAP_MAX_NS.swap(0, Ordering::Relaxed);
    let async_active = crate::queues::async_compute_active();
    tracing::info!(
        async_compute = async_active,
        "aetos-queue-trace (over {frames:.0}f; ms/f, max per call): \
         title in-layer gfx={:.2} compute={:.2} other={:.2} | calls gfx={}/{} compute={}/{} lists | \
         outside title-calls={:.2} (max {:.2}ms, {} gaps) | \
         host submit gfx={:.2} compute={:.2} (max {:.2}ms) | \
         D3D12 ExecuteCommandLists gfx={:.2} compute={:.2} (max {:.2}ms) | \
         sync groups={} {:.2}ms/f (max {:.2}ms)",
        ms_per_frame(title[GFX].2, frames),
        ms_per_frame(title[COMPUTE].2, frames),
        ms_per_frame(title[OTHER].2, frames),
        title[GFX].0,
        title[GFX].1,
        title[COMPUTE].0,
        title[COMPUTE].1,
        ms_per_frame(gap_ns, frames),
        gap_max_ns as f64 / 1_000_000.0,
        gap_calls,
        ms_per_frame(submit[GFX].2, frames),
        ms_per_frame(submit[COMPUTE].2, frames),
        submit.iter().map(|c| c.3).max().unwrap_or(0) as f64 / 1_000_000.0,
        ms_per_frame(execute[GFX].2, frames),
        ms_per_frame(execute[COMPUTE].2, frames),
        execute.iter().map(|c| c.3).max().unwrap_or(0) as f64 / 1_000_000.0,
        sync_calls,
        ms_per_frame(sync_ns, frames),
        sync_max_ns as f64 / 1_000_000.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_spelling_is_explicit() {
        for on in ["1", "true", "TRUE", " yes ", "On"] {
            assert!(flag_on(Some(on)), "{on:?}");
        }
        for off in ["", "0", "false", "off", "2", "enabled"] {
            assert!(!flag_on(Some(off)), "{off:?}");
        }
        assert!(!flag_on(None));
    }

    #[test]
    fn title_queue_kinds_are_kept_apart() {
        assert_eq!(title_slot(0), GFX);
        assert_eq!(title_slot(2), COMPUTE);
        assert_eq!(title_slot(1), OTHER);
        assert_eq!(title_slot(3), OTHER);
    }
}
