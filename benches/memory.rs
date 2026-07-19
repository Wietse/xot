//! Allocation-accounting benchmark target (same pattern as
//! xbrlstd-rs `benches/memory.rs`).
//!
//! Installs a counting global allocator that delegates to [`System`]
//! and records counters while a measurement window is open. Columns:
//!
//! - `allocs` / `reallocs` / `deallocs`: counts of `alloc` / `realloc`
//!   / `dealloc` *calls* (a `realloc` is not also counted in `allocs`).
//! - `alloc_kib`: cumulative bytes requested across `alloc` and
//!   `realloc` — a churn measure, not live bytes (a grown buffer is
//!   counted at each size it passed through).
//! - `peak_kib`: high-water mark of live bytes during the window.
//! - `live_kib`: bytes still live when the workload returned — the
//!   footprint of the returned value (e.g. the parsed tree).
//!
//! Counters reset per case. A workload that frees memory allocated
//! before its window would drive the live counter negative; it is
//! floored at zero and the row flagged rather than silently
//! under-reported.
//!
//! Run with `cargo bench --bench memory`; filter with
//! `cargo bench --bench memory -- <substring>`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

mod support;
use support::{attributes_doc, deep_doc, flat_doc, mixed_doc, namespaces_doc};

struct CountingAllocator;

static ENABLED: AtomicBool = AtomicBool::new(false);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static REALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static DEALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);
static CURRENT_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);
/// Set when a dealloc/realloc would drive [`CURRENT_BYTES`] below zero
/// during a window — pre-window memory freed inside it, so peak/live
/// under-report. A flag rather than a panic: panicking inside
/// `GlobalAlloc` would re-enter the allocator.
static UNDERFLOW: AtomicBool = AtomicBool::new(false);

// SAFETY: delegates every operation to `System` unchanged and only
// updates counters around successful calls.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarding the request unchanged preserves the contract.
        let ptr = unsafe { System.alloc(layout) };
        if ENABLED.load(Ordering::Relaxed) && !ptr.is_null() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            ALLOCATED_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            add_current(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ENABLED.load(Ordering::Relaxed) {
            DEALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            subtract_current(layout.size());
        }
        // SAFETY: forwarding the original pointer/layout unchanged.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwarding the request unchanged preserves the contract.
        let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
        if ENABLED.load(Ordering::Relaxed) && !new_ptr.is_null() {
            REALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            ALLOCATED_BYTES.fetch_add(new_size, Ordering::Relaxed);
            if new_size >= layout.size() {
                add_current(new_size - layout.size());
            } else {
                subtract_current(layout.size() - new_size);
            }
        }
        new_ptr
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn add_current(size: usize) {
    let current = CURRENT_BYTES.fetch_add(size, Ordering::Relaxed) + size;
    PEAK_BYTES.fetch_max(current, Ordering::Relaxed);
}

fn subtract_current(size: usize) {
    let mut current = CURRENT_BYTES.load(Ordering::Relaxed);
    if size > current {
        UNDERFLOW.store(true, Ordering::Relaxed);
    }
    loop {
        let next = current.saturating_sub(size);
        match CURRENT_BYTES.compare_exchange_weak(
            current,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => current = actual,
        }
    }
}

const NAME_WIDTH: usize = 28;

/// Optional case-name substring filter, from the first non-flag
/// argument: `cargo bench --bench memory -- <substr>`.
fn name_filter() -> Option<&'static str> {
    static FILTER: OnceLock<Option<String>> = OnceLock::new();
    FILTER
        .get_or_init(|| std::env::args().skip(1).find(|a| !a.starts_with('-')))
        .as_deref()
}

fn measure<T>(name: &str, workload: impl FnOnce() -> T) {
    if name_filter().is_some_and(|f| !name.contains(f)) {
        return;
    }
    ALLOCATIONS.store(0, Ordering::SeqCst);
    REALLOCATIONS.store(0, Ordering::SeqCst);
    DEALLOCATIONS.store(0, Ordering::SeqCst);
    ALLOCATED_BYTES.store(0, Ordering::SeqCst);
    CURRENT_BYTES.store(0, Ordering::SeqCst);
    PEAK_BYTES.store(0, Ordering::SeqCst);
    UNDERFLOW.store(false, Ordering::SeqCst);

    ENABLED.store(true, Ordering::SeqCst);
    let value = workload();
    let allocations = ALLOCATIONS.load(Ordering::SeqCst);
    let reallocations = REALLOCATIONS.load(Ordering::SeqCst);
    let deallocations = DEALLOCATIONS.load(Ordering::SeqCst);
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::SeqCst);
    let current_bytes = CURRENT_BYTES.load(Ordering::SeqCst);
    let peak_bytes = PEAK_BYTES.load(Ordering::SeqCst);
    let underflow = UNDERFLOW.load(Ordering::SeqCst);
    ENABLED.store(false, Ordering::SeqCst);
    black_box(&value);

    let marker = if underflow {
        "  [!] peak/live under-reported (freed pre-window memory)"
    } else {
        ""
    };
    println!(
        "{name:<NAME_WIDTH$} {allocations:>10} {reallocations:>10} {deallocations:>10} \
         {:>10.1} {:>10.1} {:>10.1}{marker}",
        kib(allocated_bytes),
        kib(peak_bytes),
        kib(current_bytes),
    );
    drop(value);
}

fn kib(bytes: usize) -> f64 {
    bytes as f64 / 1024.0
}

fn main() {
    if !support::invoked_via_cargo_bench() {
        return;
    }
    if let Some(f) = name_filter() {
        eprintln!("filtering cases by substring: {f:?}");
    }
    println!(
        "{:<NAME_WIDTH$} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
        "case", "allocs", "reallocs", "deallocs", "alloc_kib", "peak_kib", "live_kib"
    );

    // Parse: workload returns the Xot, so live_kib is the resident
    // footprint of the parsed tree (arena + interning tables).
    let flat = flat_doc(10_000);
    measure("parse/flat_10k", || {
        let mut xot = xot::Xot::new();
        let root = xot.parse(&flat).unwrap();
        (xot, root)
    });
    let deep = deep_doc(256);
    measure("parse/deep_256", || {
        let mut xot = xot::Xot::new();
        let root = xot.parse(&deep).unwrap();
        (xot, root)
    });
    let attrs = attributes_doc(1_000, 8);
    measure("parse/attributes_1k_x8", || {
        let mut xot = xot::Xot::new();
        let root = xot.parse(&attrs).unwrap();
        (xot, root)
    });
    let ns = namespaces_doc(1_000);
    measure("parse/namespaces_1k", || {
        let mut xot = xot::Xot::new();
        let root = xot.parse(&ns).unwrap();
        (xot, root)
    });
    let mixed = mixed_doc(1_000);
    measure("parse/mixed_1k", || {
        let mut xot = xot::Xot::new();
        let root = xot.parse(&mixed).unwrap();
        (xot, root)
    });

    // Build: same shape as parse/flat_10k but constructed
    // programmatically — compares builder-path churn to parser-path
    // churn for an equivalent tree.
    measure("build/flat_10k", || {
        let mut xot = xot::Xot::new();
        let root_name = xot.add_name("root");
        let p_name = xot.add_name("p");
        let root = xot.new_element(root_name);
        for i in 0..10_000 {
            let p = xot.new_element(p_name);
            xot.append(root, p).unwrap();
            xot.append_text(p, if i % 2 == 0 { "even" } else { "odd" })
                .unwrap();
        }
        (xot, root)
    });

    // Serialize: tree parsed before the window; the workload returns
    // the output String, so live_kib is the output and alloc_kib the
    // serializer's churn.
    let mut ser_xot = xot::Xot::new();
    let ser_root = ser_xot.parse(&flat).unwrap();
    measure("serialize/flat_10k", || {
        ser_xot.to_string(ser_root).unwrap()
    });
    measure("serialize_pretty/flat_10k", || {
        ser_xot
            .serialize_xml_string(
                xot::output::xml::Parameters {
                    indentation: Some(Default::default()),
                    ..Default::default()
                },
                ser_root,
            )
            .unwrap()
    });

    // Names: interning-table cost for 1k distinct names.
    measure("names/add_1k_fresh", || {
        let mut xot = xot::Xot::new();
        for i in 0..1_000 {
            xot.add_name(&format!("name{i}"));
        }
        xot
    });
}
