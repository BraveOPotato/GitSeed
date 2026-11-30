//! Collaboration (PLAN Phase 5): issues and patches as files on an orphan branch, `gitseed/issues`,
//! published and seeded with the code. Contributors file them on their own fork; every client
//! gathers the branch from the project and every fork it knows, labelled by publisher.
pub mod forks;
pub mod github;
pub use forks::*;
pub use github::*;
use crate::prelude::*;
use crate::{git, trust, ops};
use crate::net::{Net};
use std::io::Write;
use std::process::{Command, Stdio};

pub const BRANCH: &str = "refs/heads/gitseed/issues";

pub(crate) fn git_in(repo: &Path, args: &[&str], env_index: &Path, input: Option<&[u8]>) -> Result<String> {
    let mut c = Command::new("git").arg("-C").arg(repo).args(args).env("GIT_INDEX_FILE", env_index).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(i) = input {
        c.stdin.take().unwrap().write_all(i)?;
    }
    let o = c.wait_with_output()?;
    ensure!(o.status.success(), "git {} failed: {}", args.join(" "), String::from_utf8_lossy(&o.stderr).trim());
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Add files to the collaboration branch in one commit (signed when git signing is configured).
pub fn commit_files(repo: &Path, files: &[(String, Vec<u8>)], msg: &str) -> Result<String> {
    let idx = home().join("tmp").join(format!("issues-index-{}", std::process::id()));
    let _ = std::fs::remove_file(&idx);
    let parent = git::git(repo, &["rev-parse", "-q", "--verify", BRANCH]).ok().map(|s| s.trim().to_string());
    if let Some(p) = &parent {
        git_in(repo, &["read-tree", p], &idx, None)?;
    }
    for (path, content) in files {
        let blob = git_in(repo, &["hash-object", "-w", "--stdin"], &idx, Some(content))?;
        git_in(repo, &["update-index", "--add", "--cacheinfo", &format!("100644,{blob},{path}")], &idx, None)?;
    }
    let tree = git_in(repo, &["write-tree"], &idx, None)?;
    let _ = std::fs::remove_file(&idx);
    let mut args = vec!["commit-tree", tree.as_str(), "-m", msg];
    if let Some(p) = &parent {
        args.extend(["-p", p.as_str()]);
    }
    let signing = git::git(repo, &["config", "user.signingkey"]).is_ok();
    let commit = if signing {
        let mut signed = args.clone();
        signed.insert(1, "-S");
        git_in(repo, &signed, &idx, None).or_else(|_| git_in(repo, &args, &idx, None))?
    } else {
        git_in(repo, &args, &idx, None)?
    };
    let mut upd = vec!["update-ref", BRANCH, commit.as_str()];
    if let Some(p) = &parent {
        upd.push(p);
    }
    git::git(repo, &upd)?;
    Ok(commit)
}

pub(crate) fn me(repo: &Path) -> String {
    let name = git::git(repo, &["config", "user.name"]).map(|s| s.trim().to_string()).unwrap_or_else(|_| "anonymous".into());
    let email = git::git(repo, &["config", "user.email"]).map(|s| format!(" <{}>", s.trim())).unwrap_or_default();
    let key = load_key("default").map(|k| format!(" [{}]", fpr(&pk_hex(&k)))).unwrap_or_default();
    format!("{name}{email}{key}")
}

pub(crate) fn stamp() -> String {
    fmt_time(now_us()).replace([' ', ':'], "").replace("UTC", "")
}

pub(crate) fn new_id(seed: &str) -> String {
    let r: u64 = rand::random();
    sha256_hex(format!("{seed}{r}{}", now_us()).as_bytes())[..8].to_string()
}

pub(crate) fn hint(repo: &Path) {
    let included = ops::load_repo_config(repo).map(|c| c.include.iter().any(|p| git::glob(p, BRANCH))).unwrap_or(true);
    if !included {
        eprintln!("note: add \"gitseed/*\" to `include` in .gitseed, or this branch is not published");
    }
    eprintln!("publish it with `gitseed publish` (on someone else's project: `gitseed publish --fork`)");
}

pub fn new_issue(repo: &Path, title: &str, body: &str, patch: Option<Vec<u8>>) -> Result<String> {
    ensure!(!title.trim().is_empty() && !title.contains('\n'), "title must be one line");
    let id = new_id(title);
    let kind = if patch.is_some() { "patch" } else { "issue" };
    let mut files = vec![(format!("issues/{id}/issue.md"), format!("title: {}\nkind: {kind}\nauthor: {}\ncreated: {}\nstate: open\n\n{body}\n", title.trim(), me(repo), fmt_time(now_us())).into_bytes())];
    if let Some(p) = patch {
        files.push((format!("issues/{id}/patch.mbox"), p));
    }
    commit_files(repo, &files, &format!("{kind} {id}: {}", title.trim()))?;
    hint(repo);
    Ok(id)
}

pub fn comment(repo: &Path, id: &str, body: &str, state: Option<&str>) -> Result<()> {
    ensure!(id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric()), "bad issue id");
    let st = state.map(|s| format!("state: {s}\n")).unwrap_or_default();
    let name = format!("issues/{id}/{}-{}.md", stamp(), new_id(id));
    commit_files(repo, &[(name, format!("author: {}\ndate: {}\n{st}\n{body}\n", me(repo), fmt_time(now_us())).into_bytes())], &format!("comment on {id}"))?;
    hint(repo);
    Ok(())
}

#[derive(Debug, Default, Clone)]
pub struct Issue {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub author: String,
    pub created: String,
    pub state: String,
    pub body: String,
    /// (file name, text) sorted by name (= time).
    pub comments: BTreeMap<String, String>,
    pub patch: Option<Vec<u8>>,
    /// Where it was found: "this checkout", "project", or "fork <fingerprint>".
    pub from: Vec<String>,
}

pub(crate) fn header(text: &str, k: &str) -> Option<String> {
    text.lines().take_while(|l| !l.is_empty()).find_map(|l| l.strip_prefix(&format!("{k}: "))).map(|s| s.trim().to_string())
}

pub(crate) fn body(text: &str) -> String {
    text.split_once("\n\n").map(|x| x.1.trim().to_string()).unwrap_or_default()
}

/// Read the branch of one repository at `rev` into `out`.
pub fn read_branch(repo: &Path, rev: &str, from: &str, out: &mut BTreeMap<String, Issue>) {
    let Ok(list) = git::git(repo, &["ls-tree", "-r", "--name-only", rev, "issues/"]) else { return };
    for p in list.lines() {
        let parts: Vec<&str> = p.split('/').collect();
        let [_, id, file] = parts[..] else { continue };
        let Ok(raw) = Command::new("git").arg("-C").arg(repo).args(["cat-file", "blob", &format!("{rev}:{p}")]).output() else { continue };
        if raw.stdout.len() > 4 << 20 {
            continue;
        }
        let it = out.entry(id.to_string()).or_insert_with(|| Issue { id: id.into(), ..Default::default() });
        if !it.from.contains(&from.to_string()) {
            it.from.push(from.into());
        }
        let text = String::from_utf8_lossy(&raw.stdout).into_owned();
        match file {
            "issue.md" if it.title.is_empty() => {
                it.title = header(&text, "title").unwrap_or_default();
                it.kind = header(&text, "kind").unwrap_or_else(|| "issue".into());
                it.author = header(&text, "author").unwrap_or_default();
                it.created = header(&text, "created").unwrap_or_default();
                it.state = header(&text, "state").unwrap_or_else(|| "open".into());
                it.body = body(&text);
            }
            "patch.mbox" => it.patch = Some(raw.stdout),
            f if f.ends_with(".md") && f != "issue.md" => {
                it.comments.insert(f.to_string(), text);
            }
            _ => {}
        }
    }
    for it in out.values_mut() {
        if let Some(s) = it.comments.values().rev().find_map(|c| header(c, "state")) {
            it.state = s;
        }
    }
}

/// Everything known about a project's issues: this checkout, the project, and its forks.
pub async fn gather(net: &Net, repo: Option<&Path>, addr: &Address) -> Result<BTreeMap<String, Issue>> {
    let mut out = BTreeMap::new();
    if let Some(r) = repo {
        if git::ok(r, &["rev-parse", "-q", "--verify", BRANCH]) {
            read_branch(r, BRANCH, "this checkout", &mut out);
        }
    }
    let r = trust::resolve(net, addr).await?;
    let Some(m) = r.manifest.clone() else { return Ok(out) };
    if m.refs.contains_key(BRANCH) {
        if let Ok((cache, _)) = ops::sync_cache(net, &r, &[BRANCH.into()]).await {
            read_branch(&cache, BRANCH, "project", &mut out);
        }
    }
    for (fa, fm) in trust::other_publishers(&m, &r.roots) {
        if !fm.refs.contains_key(BRANCH) {
            continue;
        }
        if let Ok(fr) = trust::resolve(net, &fa).await {
            if fr.failures.is_empty() {
                if let Ok((cache, _)) = ops::sync_cache(net, &fr, &[BRANCH.into()]).await {
                    read_branch(&cache, BRANCH, &format!("fork {}", fpr(&fa.root)), &mut out);
                }
            }
        }
    }
    Ok(out)
}

pub fn print_list(issues: &BTreeMap<String, Issue>, all: bool, kind: Option<&str>) {
    let mut n = 0;
    for it in issues.values().filter(|i| (all || i.state == "open") && kind.is_none_or(|k| i.kind == k)) {
        n += 1;
        println!("{}  [{}{}]  {}\n    by {} · {} · {} comment(s) · from {}", it.id, it.kind, if it.state != "open" { format!(", {}", it.state) } else { String::new() }, it.title, it.author, it.created, it.comments.len(), it.from.join(", "));
    }
    if n == 0 {
        println!("nothing open (forks this machine knows are included; learn more with `gitseed index follow`)");
    }
}

pub fn print_issue(it: &Issue) {
    println!("{}  {}  [{} · {}]\n  by {} · {} · from {}\n\n{}\n", it.id, it.title, it.kind, it.state, it.author, it.created, it.from.join(", "), it.body);
    for c in it.comments.values() {
        println!("--- {} · {}{}\n{}\n", header(c, "author").unwrap_or_default(), header(c, "date").unwrap_or_default(), header(c, "state").map(|s| format!(" · set state {s}")).unwrap_or_default(), body(c));
    }
    if let Some(p) = &it.patch {
        println!("(patch: {} bytes — `gitseed patch apply {}`)", p.len(), it.id);
    }
    println!("note: authors are as claimed; fork entries come from other keys and are not the maintainers'.");
}

pub fn find<'a>(issues: &'a BTreeMap<String, Issue>, id: &str) -> Result<&'a Issue> {
    let hits: Vec<&Issue> = issues.values().filter(|i| i.id.starts_with(id)).collect();
    match hits[..] {
        [one] => Ok(one),
        [] => bail!("no issue {id}"),
        _ => bail!("{id} is ambiguous"),
    }
}

/// Record commits `range` as a patch on the collaboration branch of this checkout.
pub fn send_patch(repo: &Path, range: &str, title: Option<&str>, msg: &str) -> Result<String> {
    ensure!(!range.starts_with('-'), "bad range");
    let mbox = git::git(repo, &["format-patch", "--stdout", range])?;
    ensure!(!mbox.trim().is_empty(), "no commits in {range}");
    let subject = mbox.lines().find_map(|l| l.strip_prefix("Subject: ")).map(|s| s.trim_start_matches("[PATCH] ").to_string()).unwrap_or_else(|| range.into());
    let base = git::git(repo, &["rev-parse", &format!("{}^", range.split("..").next().unwrap_or(range))]).ok();
    let body = format!("{msg}\n\nrange: {range}{}", base.map(|b| format!("\nbase: {}", b.trim())).unwrap_or_default());
    new_issue(repo, title.unwrap_or(&subject), body.trim(), Some(mbox.into_bytes()))
}

pub fn apply_patch(repo: &Path, it: &Issue) -> Result<()> {
    let p = it.patch.as_ref().ok_or_else(|| anyhow!("{} has no patch", it.id))?;
    let mut c = Command::new("git").arg("-C").arg(repo).args(["am", "--3way"]).stdin(Stdio::piped()).spawn()?;
    c.stdin.take().unwrap().write_all(p)?;
    ensure!(c.wait()?.success(), "git am failed (resolve, then `git am --continue`, or `git am --abort`)");
    Ok(())
}

pub fn repo_here() -> Option<PathBuf> {
    ops::repo_root(&std::env::current_dir().ok()?).ok()
}
