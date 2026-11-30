//! Other publishers of a project's history, and pulling from them.
use super::*;
use crate::prelude::*;
use crate::{git, trust, ops};
use crate::net::{Net};

/// Another publisher of the same history, with what ranks it.
#[derive(Debug)]
pub struct Fork {
    pub address: Address,
    pub trusted: bool,
    /// When this machine first saw the key (`i64::MAX` if never).
    pub first_seen: i64,
    /// Snapshots in its `prev` chain that this machine holds.
    pub chain: usize,
    pub updated: i64,
    /// Domains its policy claims (unchecked).
    pub claims: Vec<String>,
    pub lookalike: bool,
    pub branches: Vec<String>,
    pub has_issues: bool,
}

/// What `gitseed forks` shows: the project, and its forks best-ranked first.
#[derive(Debug)]
pub struct Forks {
    pub address: Address,
    pub identity: String,
    pub forks: Vec<Fork>,
}

/// Other publishers of `a`'s history, ranked by key continuity: trusted first, then the key this
/// machine saw first, then the longest snapshot chain. Never by recency or seeders (free to fake).
pub async fn forks(net: &Net, a: &Address) -> Result<Forks> {
    let r = trust::resolve(net, a).await?;
    let m = r.manifest.clone().ok_or_else(|| anyhow!("no snapshot"))?;
    let mut forks = vec![];
    for (fa, fm) in trust::other_publishers(&m, &r.roots) {
        let mut chain = 1;
        let mut prev = fm.prev.clone();
        while let Some(p) = prev.filter(|_| chain < 10_000) {
            match get_doc::<Manifest>(&p) {
                Ok(x) => {
                    chain += 1;
                    prev = x.prev;
                }
                Err(_) => break,
            }
        }
        let (trusted, first_seen) = standing(&fa);
        forks.push(Fork {
            lookalike: trust::lookalike(&fa.root, &r.policy.root),
            claims: get_doc::<Policy>(&fm.policy).map(|p| p.proofs.iter().map(|u| proof_domain(u)).collect()).unwrap_or_default(),
            branches: fm.refs.keys().filter(|n| n.starts_with("refs/heads/") && *n != BRANCH).map(|n| short_ref(n).to_string()).collect(),
            has_issues: fm.refs.contains_key(BRANCH),
            updated: fm.seq,
            address: fa,
            trusted,
            first_seen,
            chain,
        });
    }
    forks.sort_by_key(|f| (!f.trusted, f.first_seen, std::cmp::Reverse(f.chain)));
    Ok(Forks { address: a.clone(), identity: ops::identity_line(&r), forks })
}

impl Forks {
    pub fn report(&self) -> String {
        use std::fmt::Write;
        let mut o = format!("{}  ·  {}  ({})\n", self.address.name, self.address, self.identity);
        if self.forks.is_empty() {
            o.push_str("no other publishers of this history are known here (follow more indexes to see more)\n");
        }
        for f in &self.forks {
            let _ = writeln!(
                o,
                "  {}  {:<16} snapshots {:<4} first seen {}  updated {}  claims (unchecked): {}{}\n      {}  branches: {}{}",
                fpr(&f.address.root),
                f.address.name,
                f.chain,
                if f.first_seen == i64::MAX { "?".into() } else { fmt_time(f.first_seen) },
                fmt_time(f.updated),
                if f.claims.is_empty() { "none".into() } else { f.claims.join(",") },
                if f.lookalike { "  ⚠ LOOKALIKE KEY" } else { "" },
                f.address,
                f.branches.join(" "),
                if f.has_issues { "  · has issues/patches" } else { "" }
            );
        }
        o
    }
}

/// Fetch a branch from another publisher into refs/remotes/<fingerprint>/<branch> for review.
pub async fn pull_from(net: &Net, repo: &Path, a: &Address, branch: &str) -> Result<()> {
    let r = trust::resolve(net, a).await?;
    ensure!(r.failures.is_empty(), "{a} failed verification:\n  {}", r.failure_text("\n  "));
    let m = r.manifest.clone().ok_or_else(|| anyhow!("no snapshot"))?;
    let full = format!("refs/heads/{branch}");
    ensure!(m.refs.contains_key(&full), "{a} publishes no branch {branch}");
    let (cache, _) = ops::sync_cache(net, &r, &[full.clone()]).await?;
    let dst = format!("refs/remotes/{}/{branch}", &a.root[..8]);
    git::git(repo, &["fetch", "-q", "--no-tags", cache.to_str().unwrap(), &format!("+{full}:{dst}")])?;
    println!("fetched {branch} from {} ({}) into {dst}", fpr(&a.root), ops::identity_line(&r));
    let log = git::git(repo, &["log", "--format=  %h %G? %an: %s", "-n", "30", &format!("HEAD..{dst}")]).unwrap_or_default();
    println!("commits not in your branch:\n{}", if log.trim().is_empty() { "  (none)".into() } else { log });
    println!("review: git log -p HEAD..{dst}    merge: git merge {dst}");
    Ok(())
}
