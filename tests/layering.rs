//! The module layering documented in src/lib.rs: each layer may use only the layers before it.
//! A module that reaches upward (e.g. `trust` calling into `seed`) fails this test.
use std::collections::BTreeSet;

const ORDER: &[&str] = &["model", "store", "fmt", "git", "net", "trust", "seed", "ops", "collab", "release", "web", "index", "daemon", "cli"];

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Modules a file refers to: `crate::x` paths, and `use crate::{x, y}` imports that are actually used as `x::`.
fn uses(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (i, _) in text.match_indices("crate::") {
        let rest = &text[i + 7..];
        if let Some(group) = rest.strip_prefix('{') {
            for m in group.split('}').next().unwrap_or("").split(',').map(str::trim) {
                let qualified = format!("{m}::");
                if text.match_indices(&qualified).any(|(j, _)| j == 0 || !text[..j].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':')) {
                    out.insert(m.to_string());
                }
            }
        } else {
            out.insert(rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect());
        }
    }
    out
}

#[test]
fn layers_only_depend_downward() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    rust_files(&src, &mut files);
    let rank = |m: &str| ORDER.iter().position(|x| *x == m);
    let mut bad = vec![];
    for f in files {
        let rel = f.strip_prefix(&src).unwrap().to_string_lossy().to_string();
        let top = rel.split('/').next().unwrap().trim_end_matches(".rs").to_string();
        let Some(me) = rank(&top) else { continue };
        for m in uses(&std::fs::read_to_string(&f).unwrap()) {
            if rank(&m).is_some_and(|r| r > me) {
                bad.push(format!("{rel} uses {m} (a higher layer than {top})"));
            }
        }
    }
    assert!(bad.is_empty(), "layering violated:\n  {}", bad.join("\n  "));
}
