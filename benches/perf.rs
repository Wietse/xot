//! Wall-clock benchmark target (divan — same pattern as xee's
//! `xee-xpath/benches/xpath.rs`).
//!
//! Groups: parse, serialize, access (axes / iterators), names
//! (interning), build (creation / manipulation). Synthetic documents
//! only; a same-machine regression indicator, not a portable benchmark.
//!
//! Run with `cargo bench --bench perf`; filter with
//! `cargo bench --bench perf -- <substring>`.

use divan::{black_box, Bencher};

use xot::{output, Xot};

mod support;
use support::{attributes_doc, deep_doc, flat_doc, mixed_doc, namespaces_doc};

fn main() {
    if !support::invoked_via_cargo_bench() {
        return;
    }
    divan::main();
}

// ============================================================================
// Parse — string to tree. Includes `Xot::new()` (interning-table setup),
// matching the cost a fresh document load pays.
// ============================================================================

mod parse {
    use super::*;

    #[divan::bench(args = [100, 1_000, 10_000])]
    fn flat(bencher: Bencher, n: usize) {
        let doc = flat_doc(n);
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            xot.parse(black_box(&doc)).unwrap();
            xot
        });
    }

    #[divan::bench(args = [16, 64, 256])]
    fn deep(bencher: Bencher, depth: usize) {
        let doc = deep_doc(depth);
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            xot.parse(black_box(&doc)).unwrap();
            xot
        });
    }

    #[divan::bench]
    fn attributes_1k_x8(bencher: Bencher) {
        let doc = attributes_doc(1_000, 8);
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            xot.parse(black_box(&doc)).unwrap();
            xot
        });
    }

    #[divan::bench]
    fn namespaces_1k(bencher: Bencher) {
        let doc = namespaces_doc(1_000);
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            xot.parse(black_box(&doc)).unwrap();
            xot
        });
    }

    #[divan::bench]
    fn mixed_1k(bencher: Bencher) {
        let doc = mixed_doc(1_000);
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            xot.parse(black_box(&doc)).unwrap();
            xot
        });
    }
}

// ============================================================================
// Serialize — tree to string, parsed once in setup.
// ============================================================================

mod serialize {
    use super::*;

    #[divan::bench]
    fn flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let root = xot.parse(&flat_doc(10_000)).unwrap();
        bencher.bench_local(move || xot.to_string(black_box(root)).unwrap());
    }

    #[divan::bench]
    fn attributes_1k_x8(bencher: Bencher) {
        let mut xot = Xot::new();
        let root = xot.parse(&attributes_doc(1_000, 8)).unwrap();
        bencher.bench_local(move || xot.to_string(black_box(root)).unwrap());
    }

    #[divan::bench]
    fn namespaces_1k(bencher: Bencher) {
        let mut xot = Xot::new();
        let root = xot.parse(&namespaces_doc(1_000)).unwrap();
        bencher.bench_local(move || xot.to_string(black_box(root)).unwrap());
    }

    #[divan::bench]
    fn mixed_1k(bencher: Bencher) {
        let mut xot = Xot::new();
        let root = xot.parse(&mixed_doc(1_000)).unwrap();
        bencher.bench_local(move || xot.to_string(black_box(root)).unwrap());
    }

    #[divan::bench]
    fn pretty_flat_1k(bencher: Bencher) {
        let mut xot = Xot::new();
        let root = xot.parse(&flat_doc(1_000)).unwrap();
        bencher.bench_local(move || {
            xot.serialize_xml_string(
                output::xml::Parameters {
                    indentation: Some(Default::default()),
                    ..Default::default()
                },
                black_box(root),
            )
            .unwrap()
        });
    }
}

// ============================================================================
// Access — navigation and axis iterators over a parsed tree.
// ============================================================================

mod access {
    use super::*;

    #[divan::bench]
    fn children_flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&flat_doc(10_000)).unwrap();
        let root = xot.document_element(doc).unwrap();
        bencher.bench_local(move || xot.children(black_box(root)).count());
    }

    #[divan::bench]
    fn descendants_flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&flat_doc(10_000)).unwrap();
        let root = xot.document_element(doc).unwrap();
        bencher.bench_local(move || xot.descendants(black_box(root)).count());
    }

    #[divan::bench]
    fn traverse_flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&flat_doc(10_000)).unwrap();
        let root = xot.document_element(doc).unwrap();
        bencher.bench_local(move || xot.traverse(black_box(root)).count());
    }

    /// The `following` axis from the first child — visits nearly the
    /// whole tree. Custom iterator with a 0.31.x bug/optimization
    /// history; keep an eye on it.
    #[divan::bench]
    fn following_flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&flat_doc(10_000)).unwrap();
        let root = xot.document_element(doc).unwrap();
        let first = xot.first_child(root).unwrap();
        bencher.bench_local(move || xot.following(black_box(first)).count());
    }

    /// The `preceding` axis from the last child — the reverse-preorder
    /// counterpart of `following`.
    #[divan::bench]
    fn preceding_flat_10k(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&flat_doc(10_000)).unwrap();
        let root = xot.document_element(doc).unwrap();
        let last = xot.last_child(root).unwrap();
        bencher.bench_local(move || xot.preceding(black_box(last)).count());
    }

    #[divan::bench]
    fn ancestors_deep_256(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&deep_doc(256)).unwrap();
        let mut leaf = xot.document_element(doc).unwrap();
        while let Some(child) = xot.first_child(leaf) {
            leaf = child;
        }
        bencher.bench_local(move || xot.ancestors(black_box(leaf)).count());
    }

    /// One `get_attribute` per element over 1k elements with 8
    /// attributes each — the attribute-node scan path.
    #[divan::bench]
    fn attribute_lookup_1k_x8(bencher: Bencher) {
        let mut xot = Xot::new();
        let doc = xot.parse(&attributes_doc(1_000, 8)).unwrap();
        let root = xot.document_element(doc).unwrap();
        let a4 = xot.add_name("a4");
        bencher.bench_local(move || {
            xot.children(black_box(root))
                .filter_map(|child| xot.get_attribute(child, a4))
                .count()
        });
    }
}

// ============================================================================
// Names — interning miss and hit paths.
// ============================================================================

mod names {
    use super::*;

    fn name_strings() -> Vec<String> {
        (0..1_000).map(|i| format!("name{i}")).collect()
    }

    /// 1k distinct names into a fresh Xot — the miss/insert path
    /// (includes `Xot::new()`).
    #[divan::bench]
    fn add_1k_fresh(bencher: Bencher) {
        let names = name_strings();
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            for name in &names {
                black_box(xot.add_name(name));
            }
            xot
        });
    }

    /// Re-adding 1k already-interned names — the lookup/hit path.
    #[divan::bench]
    fn add_1k_existing(bencher: Bencher) {
        let names = name_strings();
        let mut xot = Xot::new();
        for name in &names {
            xot.add_name(name);
        }
        bencher.bench_local(move || {
            for name in &names {
                black_box(xot.add_name(name));
            }
        });
    }
}

// ============================================================================
// Build — programmatic creation and manipulation. Mutating benches get a
// fresh input per iteration via `with_inputs` so state never accumulates
// across iterations; generator cost is excluded from the measurement.
// ============================================================================

mod build {
    use super::*;

    /// Build `<root>` with 1k `<p>text</p>` children from scratch.
    #[divan::bench]
    fn flat_1k(bencher: Bencher) {
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            let root_name = xot.add_name("root");
            let p_name = xot.add_name("p");
            let root = xot.new_element(root_name);
            for i in 0..1_000 {
                let p = xot.new_element(p_name);
                xot.append(root, p).unwrap();
                xot.append_text(p, if i % 2 == 0 { "even" } else { "odd" })
                    .unwrap();
            }
            xot
        });
    }

    /// 1k `append_text` calls onto one element — exercises text
    /// consolidation (all appends merge into a single text node).
    #[divan::bench]
    fn append_text_consolidated_1k(bencher: Bencher) {
        bencher.bench_local(|| {
            let mut xot = Xot::new();
            let name = xot.add_name("doc");
            let el = xot.new_element(name);
            for _ in 0..1_000 {
                xot.append_text(el, "chunk ").unwrap();
            }
            xot
        });
    }

    #[divan::bench]
    fn clone_node_flat_1k(bencher: Bencher) {
        let doc_str = flat_doc(1_000);
        bencher
            .with_inputs(|| {
                let mut xot = Xot::new();
                let doc = xot.parse(&doc_str).unwrap();
                let root = xot.document_element(doc).unwrap();
                (xot, root)
            })
            .bench_local_values(|(mut xot, root)| {
                black_box(xot.clone_node(root));
                xot
            });
    }

    /// Detach every child from one tree and append it to another.
    #[divan::bench]
    fn move_children_flat_1k(bencher: Bencher) {
        let doc_str = flat_doc(1_000);
        bencher
            .with_inputs(|| {
                let mut xot = Xot::new();
                let doc = xot.parse(&doc_str).unwrap();
                let source = xot.document_element(doc).unwrap();
                let target_name = xot.add_name("target");
                let target = xot.new_element(target_name);
                (xot, source, target)
            })
            .bench_local_values(|(mut xot, source, target)| {
                while let Some(child) = xot.first_child(source) {
                    xot.detach(child).unwrap();
                    xot.append(target, child).unwrap();
                }
                xot
            });
    }

    /// Set one attribute on each of 1k elements.
    #[divan::bench]
    fn set_attribute_flat_1k(bencher: Bencher) {
        let doc_str = flat_doc(1_000);
        bencher
            .with_inputs(|| {
                let mut xot = Xot::new();
                let doc = xot.parse(&doc_str).unwrap();
                let root = xot.document_element(doc).unwrap();
                let name = xot.add_name("state");
                let children: Vec<_> = xot.children(root).collect();
                (xot, children, name)
            })
            .bench_local_values(|(mut xot, children, name)| {
                for child in &children {
                    xot.set_attribute(*child, name, "on");
                }
                xot
            });
    }

    /// Remove every child of a 1k-wide element.
    #[divan::bench]
    fn remove_children_flat_1k(bencher: Bencher) {
        let doc_str = flat_doc(1_000);
        bencher
            .with_inputs(|| {
                let mut xot = Xot::new();
                let doc = xot.parse(&doc_str).unwrap();
                let root = xot.document_element(doc).unwrap();
                (xot, root)
            })
            .bench_local_values(|(mut xot, root)| {
                while let Some(child) = xot.first_child(root) {
                    xot.remove(child).unwrap();
                }
                xot
            });
    }
}
