//! Synthetic XML document generators shared by the two bench binaries
//! (`perf.rs` and `memory.rs`). Deterministic, no external corpus.

use std::fmt::Write;

/// `cargo bench` passes `--bench` to a `harness = false` binary;
/// `cargo test --all-targets` does not. Each bench `main` returns early
/// unless this holds, so a test sweep compiles the benches but does not
/// execute them.
#[must_use]
pub fn invoked_via_cargo_bench() -> bool {
    std::env::args().any(|arg| arg == "--bench")
}

/// `<root><p>0</p>…<p>N-1</p></root>` — a wide document of N flat children.
pub fn flat_doc(n: usize) -> String {
    let mut s = String::from("<root>");
    for i in 0..n {
        write!(s, "<p>{i}</p>").unwrap();
    }
    s.push_str("</root>");
    s
}

/// `<n0><n1>…<leaf>x</leaf>…</n1></n0>` — a single chain `depth` levels deep.
pub fn deep_doc(depth: usize) -> String {
    let mut open = String::new();
    let mut close = String::new();
    for i in 0..depth {
        write!(open, "<n{i}>").unwrap();
        let mut closer = String::new();
        write!(closer, "</n{i}>").unwrap();
        close.insert_str(0, &closer);
    }
    format!("{open}<leaf>x</leaf>{close}")
}

/// `n` elements each carrying `attrs` attributes.
pub fn attributes_doc(n: usize, attrs: usize) -> String {
    let mut s = String::from("<root>");
    for i in 0..n {
        s.push_str("<p");
        for a in 0..attrs {
            write!(s, " a{a}=\"v{i}\"").unwrap();
        }
        s.push_str("/>");
    }
    s.push_str("</root>");
    s
}

/// `n` elements spread over a default namespace and two prefixed ones,
/// each element carrying one prefixed attribute.
pub fn namespaces_doc(n: usize) -> String {
    let mut s = String::from(
        "<root xmlns=\"http://example.com/d\" \
         xmlns:a=\"http://example.com/a\" \
         xmlns:b=\"http://example.com/b\">",
    );
    for i in 0..n {
        match i % 3 {
            0 => write!(s, "<item a:k=\"{i}\">{i}</item>").unwrap(),
            1 => write!(s, "<a:item a:k=\"{i}\">{i}</a:item>").unwrap(),
            _ => write!(s, "<b:item a:k=\"{i}\">{i}</b:item>").unwrap(),
        }
    }
    s.push_str("</root>");
    s
}

/// `n` paragraphs of mixed content: interleaved text and inline elements.
pub fn mixed_doc(n: usize) -> String {
    let mut s = String::from("<root>");
    for i in 0..n {
        write!(
            s,
            "<p>start {i} <em>emphasis</em> middle <strong>bold {i}</strong> end.</p>"
        )
        .unwrap();
    }
    s.push_str("</root>");
    s
}
