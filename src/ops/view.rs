//! The verification view the cautious user reads in the terminal.
use crate::prelude::*;
use crate::trust;
use crate::git::{SigStatus};
use crate::trust::{Identity, Resolved, Verdict};

pub fn identity_line(r: &Resolved) -> String {
    match &r.identity {
        Identity::Verified(d) => format!("✔ VERIFIED — the owner of {} publishes this key", d.join(", ")),
        Identity::Pinned => "● PINNED — same key you trusted before on this machine (no public proof)".into(),
        Identity::Unknown => "? UNKNOWN — never seen before and no proof: this could be anyone".into(),
    }
}

pub(crate) fn status_text(x: &trust::RefReport) -> String {
    let is_tag = x.name.starts_with("refs/tags/");
    match &x.verdict {
        Verdict::Verified => "✔ VERIFIED".into(),
        Verdict::Signed => "✔ SIGNED (author identity unproven)".into(),
        Verdict::Unsigned if !is_tag => "○ branch, not signed — verify a signed tag instead".into(),
        Verdict::Unsigned => "⚠ UNSIGNED".into(),
        Verdict::Unverified(_) => "⚠ signed by a key the project does not list".into(),
        Verdict::Fail(why) => format!("✖ FAIL: {why}"),
    }
}

/// The verification view (CLI). The same facts are rendered by web::project_html.
pub fn view(r: &Resolved, reports: &[trust::RefReport]) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    let m = r.manifest.as_ref();
    let p = &r.policy;
    let _ = writeln!(o, "\n{}  ·  {}", r.addr.name, r.addr);
    let rotated = if p.root != r.addr.root { format!("  (rotated from {})", fpr(&r.addr.root)) } else { String::new() };
    let _ = writeln!(o, "  AUTHOR     {}", identity_line(r));
    let _ = writeln!(o, "             key {}{rotated}", fpr(&p.root));
    for (u, res) in &r.proof_results {
        let _ = writeln!(o, "             {} {u}{}", if res.is_ok() { "✔" } else { "✖" }, res.as_ref().err().map(|e| format!("  ({e})")).unwrap_or_default());
    }
    let _ = writeln!(
        o,
        "  POLICY     signatures required on: {} · maintainers: {}",
        p.require_signed,
        p.maintainers.iter().map(|m| format!("{}{}", r.signer_label(&m.key), m.scope.as_ref().map(|s| format!(" [only {s}]")).unwrap_or_default())).collect::<Vec<_>>().join(", ")
    );
    if let Some(m) = m {
        let days = (now_us() - m.seq) / 86_400_000_000;
        let _ = writeln!(o, "  SNAPSHOT   {} signed by {} on {}{}", &r.manifest_sha.as_deref().unwrap_or("")[..16], r.signer_label(&m.signer), fmt_time(m.seq), if days > 30 { format!("  (newest available is {days} days old)") } else { String::new() });
    }
    if !reports.is_empty() {
        let _ = writeln!(o, "\n  {:<22} {:<11} {:<10} {:<30} STATUS", "RELEASE / REF", "DATE", "COMMIT", "SIGNED BY");
        let mut last_kind = "";
        for x in reports {
            let is_tag = x.name.starts_with("refs/tags/");
            let kind = if is_tag { "releases & tags" } else { "branches" };
            if kind != last_kind {
                let _ = writeln!(o, "  -- {kind} --");
                last_kind = kind;
            }
            let signer = match &x.sig {
                SigStatus::Good(w) => w.clone(),
                SigStatus::Unsigned => "—".into(),
                SigStatus::Bad(_) => "✖ not a project signer".into(),
            };
            let name = format!("{}{}", short_ref(&x.name), if x.latest { " ★" } else { "" });
            let _ = writeln!(o, "  {:<22} {:<11} {:<10} {:<30} {}{}", name, x.date, &x.sha[..10], signer, status_text(x), if x.note.is_none() { String::new() } else { format!("  ({})", x.note) });
            if let Some(m) = m {
                for a in m.assets.iter().filter(|a| is_tag && a.tag == short_ref(&x.name)) {
                    let cov = if x.tag_files.contains(&a.blob.sha256) { "✔ listed in the signed tag" } else { "⚠ NOT in the tag signature (vouched only by the snapshot signer)" };
                    let _ = writeln!(o, "     └ {:<32} {:>9}  sha256 {}  {cov}", a.path, human(a.blob.size), a.blob.sha256);
                }
            }
        }
        if let Some(m) = m {
            if reports.len() == m.refs.len() {
                for a in m.assets.iter().filter(|a| !m.refs.contains_key(&format!("refs/tags/{}", a.tag))) {
                    let _ = writeln!(o, "  ⚠ release file {} (sha256 {}) belongs to no published tag", a.path, a.blob.sha256);
                }
            }
        }
        let _ = writeln!(o, "  ★ = newest signed release. Check a downloaded file with: gitseed verify-file {} <file>", r.addr);
        if let Some(b) = reports.iter().find(|x| !x.name.starts_with("refs/tags/") && matches!(x.note, trust::Note::PastTag { .. })) {
            let _ = writeln!(o, "  ⓘ {} has unsigned commits after the newest release ({}); only signed releases are covered by the author's signature", short_ref(&b.name), b.note);
        }
    }
    if let Some(m) = m {
        let others = trust::other_publishers(m, &r.roots);
        if !others.is_empty() {
            let _ = writeln!(o, "\n  OTHER PUBLISHERS of this history — different keys, NOT this author:");
            for (a, om) in others {
                let look = if trust::lookalike(&a.root, &p.root) { "  ⚠ LOOKALIKE KEY" } else { "" };
                let doms: Vec<String> = get_doc::<Policy>(&om.policy).ok().map(|pp| pp.proofs.iter().map(|u| proof_domain(u)).collect()).unwrap_or_default();
                let same = match &r.identity {
                    Identity::Verified(mine) => doms.iter().any(|d| mine.contains(d)),
                    _ => false,
                };
                let claim = if doms.is_empty() { "no identity".to_string() } else { doms.join(",") };
                let flag = if same { "  ✖ claims the SAME domain as the verified author, whose page lists a different key: IMPOSTOR" } else { "" };
                let _ = writeln!(o, "    {}  {:<16} claims (unchecked): {:<20} last update {}{look}{flag}", fpr(&a.root), a.name, claim, fmt_time(om.seq));
            }
        }
    }
    for w in &r.warnings {
        let _ = writeln!(o, "  ⚠ {w}");
    }
    for f in &r.failures {
        let _ = writeln!(o, "  ✖ {f}");
    }
    o
}

pub fn print_view(r: &Resolved, reports: &[trust::RefReport]) {
    print!("{}", view(r, reports));
}
