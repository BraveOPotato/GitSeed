//! Per-ref verdicts (needs the objects locally), other publishers, lookalike keys.
use super::*;
use crate::prelude::*;
use crate::git;
use crate::git::{SigStatus};

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Signed by a listed signer AND the author's identity is proven.
    Verified,
    /// Signed by a listed signer; identity only pinned/unknown.
    Signed,
    /// No signature.
    Unsigned,
    /// Has a signature, but not one by a signer listed in the policy (and none was required).
    Unverified(String),
    Fail(String),
}

impl Verdict {
    pub fn word(&self) -> &'static str {
        match self {
            Verdict::Verified => "verified",
            Verdict::Signed => "signed",
            Verdict::Unsigned => "unsigned",
            Verdict::Unverified(_) => "unverified",
            Verdict::Fail(_) => "fail",
        }
    }
}

pub struct RefReport {
    pub name: String,
    pub sha: String,
    pub date: String,
    pub sig: SigStatus,
    pub verdict: Verdict,
    pub note: Note,
    pub latest: bool,
    /// sha256 values listed in the (signed) tag message: release files the tag signer vouches for.
    pub tag_files: Vec<String>,
}

/// Release-file hashes a tag message lists (`sha256 <hex>  <name>` lines, written by `gitseed release`).
pub fn listed_files(tag_body: &str) -> Vec<String> {
    tag_body.lines().filter_map(|l| l.trim().strip_prefix("sha256 ")).filter_map(|l| l.split_whitespace().next()).filter(|h| is_hex(h, 64)).map(str::to_lowercase).collect()
}

pub fn ref_reports(repo: &Path, r: &Resolved, old_tips: &BTreeMap<String, String>) -> Vec<RefReport> {
    let Some(m) = &r.manifest else { return vec![] };
    let mut out = vec![];
    for (name, e) in &m.refs {
        if !git::has_object(repo, &e.sha) {
            continue;
        }
        let is_tag = name.starts_with("refs/tags/");
        let sig = git::verify_sig(repo, &e.sha, is_tag, &r.policy.git_signers);
        let required = r.policy.requires_sig(name);
        let mut note = Note::None;
        // an annotated tag names itself inside the signed object; it must match the ref it is published as
        let tag_body = if is_tag && git::git(repo, &["cat-file", "-t", &e.sha]).unwrap_or_default().trim() == "tag" { git::git(repo, &["cat-file", "tag", &e.sha]).unwrap_or_default() } else { String::new() };
        let inner_name = tag_body.lines().find_map(|l| l.strip_prefix("tag ")).map(str::to_string);
        let renamed = inner_name.as_ref().filter(|n| n.as_str() != name.trim_start_matches("refs/tags/")).cloned();
        let tag_files = listed_files(&tag_body);
        let mut verdict = match (&sig, required) {
            (SigStatus::Bad(why), true) => Verdict::Fail(format!("signature not valid for this project: {why}")),
            (SigStatus::Bad(why), false) => Verdict::Unverified(why.clone()),
            (SigStatus::Unsigned, true) => Verdict::Fail("unsigned, but the project requires signatures".into()),
            (SigStatus::Unsigned, false) => Verdict::Unsigned,
            (SigStatus::Good(_), _) if matches!(r.identity, Identity::Verified(_)) => Verdict::Verified,
            (SigStatus::Good(_), _) => Verdict::Signed,
        };
        if let Some(f) = r.failures.iter().find(|f| f.ref_name() == Some(name.as_str())) {
            verdict = Verdict::Fail(f.to_string());
        }
        if let Some(inner) = renamed {
            verdict = Verdict::Fail(format!("this is the signed tag `{inner}` re-published under another name (downgrade attempt)"));
        }
        if verdict == Verdict::Unsigned && is_tag && r.policy.unsigned_ok.contains(name) {
            note = Note::LegacyTag;
        }
        if let Some(old) = old_tips.get(name) {
            if old != &e.sha && git::has_object(repo, old) && !git::is_ancestor(repo, old, &e.sha) {
                note = Note::Rewritten { prev: old.clone() };
            }
        }
        if !is_tag && note.is_none() && !matches!(verdict, Verdict::Fail(_)) {
            let nearest = m.refs.iter().filter(|(n, t)| n.starts_with("refs/tags/") && git::is_ancestor(repo, &t.sha, &e.sha))
                .filter_map(|(n, t)| git::git(repo, &["rev-list", "--count", &format!("{}..{}", t.sha, e.sha)]).ok().and_then(|c| c.trim().parse::<u64>().ok()).map(|c| (c, n)))
                .min();
            note = match nearest {
                Some((0, t)) => Note::AtTag(t.trim_start_matches("refs/tags/").into()),
                Some((c, t)) => Note::PastTag { commits: c, tag: t.trim_start_matches("refs/tags/").into() },
                None => Note::None,
            };
        }
        let date = git::git(repo, &["log", "-1", "--format=%cs", &e.sha]).unwrap_or_default().trim().to_string();
        out.push(RefReport { name: name.clone(), sha: e.sha.clone(), date, sig, verdict, note, latest: false, tag_files });
    }
    // tags first, newest version first; then branches
    out.sort_by(|a, b| (!a.name.starts_with("refs/tags/")).cmp(&!b.name.starts_with("refs/tags/")).then(version_cmp(&b.name, &a.name)));
    if let Some(first) = out.iter_mut().find(|x| x.name.starts_with("refs/tags/") && matches!(x.verdict, Verdict::Verified | Verdict::Signed)) {
        first.latest = true;
    }
    out
}

/// Other publishers of the same history (same root commits, different key) that this machine knows of.
pub fn other_publishers(m: &Manifest, roots: &[String]) -> Vec<(Address, Manifest)> {
    let pid = m.project_id();
    known_projects()
        .into_iter()
        .filter(|(a, om)| !roots.contains(&a.root) && !roots.contains(&om.root) && !m.root_commits.is_empty() && om.project_id() == pid)
        .collect()
}

/// Keys that look alike at a glance (same first 4 hex) but differ.
pub fn lookalike(a: &str, b: &str) -> bool {
    a != b && a.get(..4) == b.get(..4)
}
