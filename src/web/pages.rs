//! Search, project and file-browser pages.
use super::*;
use crate::prelude::*;
use crate::{trust, seed};
use crate::git::{SigStatus};
use crate::net::{Net};
use crate::trust::{Identity, Verdict};

pub(crate) fn search_results(q: &str, base: &str) -> String {
    let res = search(q); // ranked: trusted first, then first seen by this machine
    // group by project id so the user sees when several keys publish the same history
    let mut order: Vec<String> = vec![];
    let mut groups: BTreeMap<String, Vec<(Address, Manifest)>> = BTreeMap::new();
    for (a, m) in res {
        let pid = m.project_id();
        if !groups.contains_key(&pid) {
            order.push(pid.clone());
        }
        groups.entry(pid).or_default().push((a, m));
    }
    let mut out = String::new();
    for pid in order {
        let g = &groups[&pid];
        let (a, m) = &g[0];
        let (trusted, _) = standing(a);
        let claims = claims_of(&m.policy);
        out.push_str(&format!(
            "<article class=rec>{}<div><h3><a href='{base}p/{}.{}.html'><span class=owner>{}</span> <span class=muted>/</span> <span class=taxon>{}</span></a></h3><p class=desc>{}</p>{}",
            seed_glyph(&a.root, 56, false),
            a.root,
            esc(&a.name),
            &fpr(&a.root)[..9],
            esc(&a.name),
            if m.description.is_empty() { "<span class=muted>No description.</span>".into() } else { esc(&m.description) },
            meta(&[
                ("Key", format!("<span class=mono>{}</span>", fpr(&a.root))),
                ("On this machine", if trusted { "trusted".into() } else { "not verified yet".into() }),
                ("Claims", if claims.is_empty() { String::new() } else { format!("{claims} (unchecked)") }),
                ("Updated", fmt_time(m.seq)),
                ("License", esc(&m.license)),
            ])
        ));
        if g.len() > 1 {
            out.push_str(&format!("<p class=alert>{} different keys publish this history. Check which one is the author before you clone.</p>", g.len()));
            for (a2, m2) in g.iter().skip(1) {
                out.push_str(&format!("<p class=also>Also published as “{}” by <a class=mono href='{base}p/{}.{}.html'>{}</a>, updated {}</p>", esc(&a2.name), a2.root, esc(&a2.name), fpr(&a2.root), fmt_time(m2.seq)));
            }
        }
        out.push_str(&copy_cmd(&format!("gitseed clone {a}"), "Copy"));
        out.push_str("</div></article>");
    }
    if out.is_empty() {
        out = if q.trim().is_empty() {
            "<div class=empty><p>This machine doesn't know any projects yet.</p><p>Projects appear here after you clone or seed them, or when you follow an index: <code>gitseed index follow &lt;key or URL&gt;</code>.</p></div>".into()
        } else {
            format!("<div class=empty><p>No project matches “{}”.</p><p>Search covers projects this machine knows. Follow more indexes to know more: <code>gitseed index follow &lt;key or URL&gt;</code>.</p></div>", esc(q))
        };
    }
    out
}

pub(crate) fn status_html(x: &trust::RefReport, is_tag: bool) -> String {
    let s = match &x.verdict {
        Verdict::Verified => "<span class='st ok'>Verified</span>".to_string(),
        Verdict::Signed => "<span class='st ok'>Signed</span> <span class=muted>author unproven</span>".into(),
        Verdict::Unsigned if !is_tag => "<span class=st>Branch, not signed</span>".into(),
        Verdict::Unsigned => "<span class='st warn'>Unsigned</span>".into(),
        Verdict::Unverified(_) => "<span class='st warn'>Signed by an unlisted key</span>".into(),
        Verdict::Fail(w) => format!("<span class='st fail'>Failed: {}</span>", esc(w)),
    };
    if x.note.is_none() { s } else { format!("{s} <span class=muted>{}</span>", esc(&x.note.to_string())) }
}

// Layout follows GitHub's repository pages, so people find things where they expect them:
// owner / name, Code · Commits · Releases tabs, a branch menu, a file box with the README under it,
// and an About column. The publisher key plays the owner, its glyph the avatar.
const I_DIR: &str = "<svg class='ic dir' viewBox='0 0 16 16' width=16 height=16 aria-hidden=true><path fill=currentColor d='M1.75 2h4.1l1.6 1.6h6.8c.4 0 .75.35.75.75v8.9c0 .4-.35.75-.75.75H1.75A.75.75 0 0 1 1 13.25V2.75c0-.4.35-.75.75-.75z'/></svg>";
const I_FILE: &str = "<svg class=ic viewBox='0 0 16 16' width=16 height=16 aria-hidden=true><path fill=none stroke=currentColor stroke-width=1.2 stroke-linejoin=round d='M3.6 1.6h5.6l3.2 3.2v9a.6.6 0 0 1-.6.6H3.6a.6.6 0 0 1-.6-.6V2.2c0-.33.27-.6.6-.6zM9 1.6v3.4h3.4'/></svg>";
const I_BRANCH: &str = "<svg class=ic viewBox='0 0 16 16' width=16 height=16 aria-hidden=true><g fill=none stroke=currentColor stroke-width=1.3><circle cx=4.5 cy=3.5 r=1.6 /><circle cx=4.5 cy=12.5 r=1.6 /><circle cx=11.5 cy=4.5 r=1.6 /><path d='M4.5 5.1v5.8M11.5 6.1c0 3.4-7 2.2-7 4.8'/></g></svg>";
const I_TAG: &str = "<svg class=ic viewBox='0 0 16 16' width=16 height=16 aria-hidden=true><path fill=none stroke=currentColor stroke-width=1.3 stroke-linejoin=round d='M1.8 2.4v4.5l7 7 5-5-7-7H2.4a.6.6 0 0 0-.6.5z'/><circle cx=5 cy=5 r=1.1 fill=currentColor /></svg>";
const I_BOOK: &str = "<svg class=ic viewBox='0 0 16 16' width=16 height=16 aria-hidden=true><path fill=none stroke=currentColor stroke-width=1.3 stroke-linejoin=round d='M2 2.5h4a2 2 0 0 1 2 2v9a1.5 1.5 0 0 0-1.5-1.5H2zM14 2.5h-4a2 2 0 0 0-2 2v9a1.5 1.5 0 0 1 1.5-1.5H14z'/></svg>";

/// A query-string value: everything but unreserved characters and '/' percent-encoded, so file
/// names with &, #, + or spaces survive the round trip.
fn qv(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Published refs a person can browse (the project's own gitseed/* branches are internal).
fn visible_refs(m: &Manifest) -> (Vec<&str>, Vec<&str>) {
    let mut tags: Vec<&String> = m.refs.keys().filter(|n| n.starts_with("refs/tags/")).collect();
    tags.sort_by(|x, y| version_cmp(y, x));
    let heads = m.refs.keys().filter(|n| n.starts_with("refs/heads/") && !n.starts_with("refs/heads/gitseed/")).map(|n| short_ref(n)).collect();
    (heads, tags.into_iter().map(|n| short_ref(n)).collect())
}

fn top(live: bool, note: &str) -> String {
    let find = if live { "<form class=find action='/' role=search><input type=search name=q placeholder='Search projects' aria-label='Search projects'></form>" } else { "" };
    format!("<nav class=top><a class=brand href='{}'>gitseed</a>{find}<p>{note}</p></nav>", if live { "/" } else { "../index.html" })
}

/// owner / name, then the tabs (only where the other tab pages exist: the local UI).
fn repo_head(a: &Address, m: Option<&Manifest>, tab: &str, live: bool) -> String {
    let id = a.file_id();
    let tabs = match m.filter(|_| live) {
        Some(m) => {
            let (heads, tags) = visible_refs(m);
            let def = heads.first().or(tags.first()).copied().unwrap_or("");
            let t = |k: &str, href: String, label: String| format!("<a href='{href}'{}>{label}</a>", if k == tab { " aria-current=page" } else { "" });
            format!(
                "<nav class=tabs aria-label=Project>{}{}{}</nav>",
                t("code", format!("/p/{id}.html"), format!("{}Code", I_FILE)),
                t("log", format!("/p/{id}/log?ref={}", qv(def)), format!("{}Commits", I_BRANCH)),
                t("releases", format!("/p/{id}/releases"), format!("{}Releases and tags <span class=count>{}</span>", I_TAG, heads.len() + tags.len()))
            )
        }
        None => String::new(),
    };
    let f = fpr(&a.root);
    format!(
        "<header class=repohead>{}<span class=owner title='Publisher key {f}'>{}</span><span class=muted>/</span><h1 class=taxon><a href='/p/{id}.html'>{}</a></h1></header>{tabs}",
        seed_glyph(&a.root, 32, false),
        &f[..9],
        esc(&a.name)
    )
}

/// GitHub's branch/tag picker, as a native <details> menu (no script needed).
fn ref_menu(a: &Address, m: &Manifest, r: &str, kind: &str, path: &str) -> String {
    let id = a.file_id();
    let (heads, tags) = visible_refs(m);
    let path = if kind == "log" || path.is_empty() { String::new() } else { format!("&path={}", qv(path)) };
    let item = |n: &&str| format!("<a href='/p/{id}/{kind}?ref={}{path}'{}>{}</a>", qv(n), if *n == r { " aria-current=true" } else { "" }, esc(n));
    let group = |label: &str, v: &[&str]| if v.is_empty() { String::new() } else { format!("<p class=pophead>{label}</p>{}", v.iter().map(item).collect::<String>()) };
    format!(
        "<details class=menu><summary class=btn title='Switch branches or tags'>{}<b>{}</b></summary><div class=pop>{}{}</div></details>",
        if tags.contains(&r) { I_TAG } else { I_BRANCH },
        esc(r),
        group("Branches", &heads),
        group("Tags", &tags)
    )
}

fn code_menu(a: &Address) -> String {
    format!("<details class='menu right'><summary class='btn primary'>Code</summary><div class='pop pad'><p class=pophead>Clone with gitseed</p>{}<p class=muted>Or with plain git, once git-remote-gitseed is installed:</p>{}</div></details>", copy_cmd(&format!("gitseed clone {a}"), "Copy"), copy_cmd(&format!("git clone {a}"), "Copy"))
}

/// project / dir / file, every part but the last a link.
fn crumbs(a: &Address, r: &str, path: &str) -> String {
    let id = a.file_id();
    let mut out = format!("<a class=taxon href='/p/{id}/tree?ref={}'>{}</a>", qv(r), esc(&a.name));
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    for (i, p) in parts.iter().enumerate() {
        out.push_str(if i + 1 == parts.len() { "<span class=muted>/</span><b>" } else { "<span class=muted>/</span>" });
        if i + 1 == parts.len() {
            out.push_str(&format!("{}</b>", esc(p)));
        } else {
            out.push_str(&format!("<a href='/p/{id}/tree?ref={}&path={}'>{}</a>", qv(r), qv(&parts[..=i].join("/")), esc(p)));
        }
    }
    format!("<nav class=path aria-label=Path>{out}</nav>")
}

/// "author  message  sha · date" of the newest commit touching `path`, like the head of GitHub's file box.
fn last_commit(a: &Address, cache: &std::path::Path, r: &str, sha: &str, path: &str, count: bool) -> String {
    let mut args = vec!["log", "-1", "--format=%H%x09%an%x09%cs%x09%s", sha];
    if !path.is_empty() {
        args.extend(["--", path]);
    }
    let Ok(out) = crate::git::git(cache, &args) else { return String::new() };
    let f: Vec<&str> = out.trim_end().splitn(4, '\t').collect();
    if f.len() < 4 {
        return String::new();
    }
    let id = a.file_id();
    let c = format!("/p/{id}/commit?ref={}&sha={}", qv(r), f[0]);
    let n = if count { crate::git::git(cache, &["rev-list", "--count", sha]).map(|n| n.trim().to_string()).unwrap_or_default() } else { String::new() };
    format!(
        "<div class=boxhead><b>{}</b><a class=clip href='{c}'>{}</a><span class=grow></span><a class=mono href='{c}'>{}</a><span class=muted>{}</span>{}</div>",
        esc(f[1]),
        esc(f[3]),
        &f[0][..7],
        esc(f[2]),
        if n.is_empty() { String::new() } else { format!("<a href='/p/{id}/log?ref={}'>{I_BRANCH} <b>{n}</b> commits</a>", qv(r)) }
    )
}

fn readme_box(title: &str, href: Option<String>, body: &str) -> String {
    let t = match href {
        Some(h) => format!("<a href='{h}'>{}</a>", esc(title)),
        None => esc(title),
    };
    format!("<section class=box id=readme><div class=boxhead>{I_BOOK}<b>{t}</b></div><article class=md>{body}</article></section>")
}

/// Project page. `live` = rendered by the local client, which verified everything itself.
/// `tab` is "code" (files, README, About) or "releases" (every ref and other publishers).
pub async fn project_html(net: &Net, a: &Address, live: bool, token: Option<&str>, tab: &str) -> String {
    let r = match trust::resolve(net, a).await {
        Ok(r) => r,
        Err(e) => {
            return page(&a.name, &format!("{}<div class=err><h1 class=taxon style='font-size:3rem'>{}</h1><p>This project could not be loaded: {}</p><p class=muted>{}</p></div>", top(live, ""), esc(&a.name), esc(&format!("{e:#}")), esc(&a.to_string())), token);
        }
    };
    let m = r.manifest.as_ref();
    let mut b = top(live, if live { "Checked by this machine" } else { "Public mirror page" });
    b.push_str(&repo_head(a, m, tab, live));

    let cache = cache_dir(a);
    let reports = if live && cache.exists() { trust::ref_reports(&cache, &r, &BTreeMap::new()) } else { vec![] };
    b.push_str(&verdict_band(a, &r, &reports, live));
    let Some(m) = m else { return page(&a.name, &b, token) };
    if tab == "releases" {
        b.push_str(&refs_section(a, m, &reports, live));
        b.push_str(&others_section(&r, m, live));
        return page(&format!("Releases · {}", a.name), &b, token);
    }

    let mut main = String::new();
    let others = trust::other_publishers(m, &r.roots).len();
    if others > 0 {
        main.push_str(&format!("<p class=alert>{others} other key{} publish this same history. <a href='{}#others'>Compare them</a> before you clone.</p>", if others == 1 { "" } else { "s" }, if live { format!("/p/{}/releases", a.file_id()) } else { String::new() }));
    }
    let none = BTreeMap::new();
    let files = if live { resolve(a, &none).and_then(|(m, cache, r, sha, _)| tree_view(a, &m, &cache, r, &sha, "", true)).ok() } else { None };
    match files {
        Some(f) => main.push_str(&f),
        None => {
            if live {
                main.push_str(&format!("<div class='box pad'><p>The files are not on this machine yet. Clone the project to browse them here.</p>{}</div>", copy_cmd(&format!("gitseed clone {a}"), "Copy")));
            }
            if !m.readme.is_empty() {
                main.push_str(&readme_box("README", None, &md_html(&m.readme)));
            }
        }
    }
    if !live {
        main.push_str(&refs_section(a, m, &reports, live));
        main.push_str(&others_section(&r, m, live));
    }
    b.push_str(&format!("<div class=layout><div>{main}</div><aside class=rail>{}</aside></div>", about(a, &r, m, &reports, live)));
    page(&a.name, &b, token)
}

/// The right-hand column: About, Releases, Get and verify, Host it.
fn about(a: &Address, r: &trust::Resolved, m: &Manifest, reports: &[trust::RefReport], live: bool) -> String {
    let id = a.file_id();
    let mut b = format!(
        "<section><h2>About</h2><p class=desc>{}</p><div class=idcard>{}<dl class=facts><dt>Publisher key</dt><dd class=mono>{}</dd>{}<dt>Updated</dt><dd>{}</dd></dl></div>{}</section>",
        if m.description.is_empty() { "<span class=muted>No description.</span>".into() } else { esc(&m.description) },
        seed_glyph(&r.policy.root, 72, true),
        fpr(&r.policy.root),
        if m.license.is_empty() { String::new() } else { format!("<dt>License</dt><dd>{}</dd>", esc(&m.license)) },
        fmt_time(m.seq),
        meta(&[("Snapshot", format!("<span class=mono>{}</span>", &r.manifest_sha.as_deref().unwrap_or("")[..16])), ("Signed by", esc(&r.signer_label(&m.signer))), ("Segments", m.segs.len().to_string())])
    );
    let (heads, tags) = visible_refs(m);
    if let Some(t) = tags.first() {
        let rep = reports.iter().find(|x| short_ref(&x.name) == *t);
        b.push_str(&format!(
            "<section><h2>Releases <span class=count>{}</span></h2><p class=rel>{I_TAG}<b>{}</b>{}</p>{}</section>",
            tags.len(),
            esc(t),
            rep.map(|x| format!(" {} <span class=muted>{}</span>", if x.latest { "<span class='pill ok'>Latest</span>" } else { "" }, esc(&x.date))).unwrap_or_default(),
            if live { format!("<p><a href='/p/{id}/releases'>All {} releases, tags and branches</a></p>", tags.len() + heads.len()) } else { String::new() }
        ));
    }
    b.push_str(&format!(
        "<section><h2>Get and verify</h2><div class=cmds>{}{}{}</div></section>",
        if live { String::new() } else { copy_cmd(&format!("gitseed clone {a}"), "Copy") }, // live pages have the Code menu
        copy_cmd(&format!("gitseed verify {a} --ref <tag>"), "Copy"),
        copy_cmd(&format!("gitseed verify-file {a} <downloaded file>"), "Copy")
    ));
    if live {
        b.push_str(&host_section(a));
    }
    b
}

pub(crate) fn home_html(q: &str, token: Option<&str>) -> String {
    let n = known_projects().len();
    let body = format!(
        "<nav class=top><a class=brand href='/'>gitseed</a><p>{n} project{} known to this machine</p></nav>
<form class=hero role=search><label for=q>Search the projects this machine knows</label><input class=big id=q type=search name=q value='{}' placeholder='Name or topic' autofocus>
<p class=note>Everything here was checked by your own client. Trusted publishers come first, then the keys this machine saw first.</p></form>
<div class=layout><div class=results>{}</div><aside class=rail><section><h2>Find more</h2><p>Follow an index to search everything it lists, offline:</p>{}<p>Or learn one mirror's projects:</p>{}<p>Share what you know as a static site:</p>{}</section></aside></div>",
        if n == 1 { "" } else { "s" },
        esc(q),
        search_results(q, "/"),
        copy_cmd("gitseed index follow <key or URL>", "Copy"),
        copy_cmd("gitseed import <mirror URL or folder>", "Copy"),
        copy_cmd("gitseed export <folder>", "Copy")
    );
    page("gitseed", &body, token)
}

fn is_md(n: &str) -> bool {
    let n = n.to_lowercase();
    n.ends_with(".md") || n.ends_with(".markdown")
}

/// The verified snapshot, ref, commit and path a browse/raw request points at.
fn resolve(a: &Address, q: &BTreeMap<String, String>) -> Result<(Manifest, PathBuf, String, String, String)> {
    use crate::git;
    use anyhow::{anyhow, ensure};
    let pin = load_pin(a)?.ok_or_else(|| anyhow!("this machine has not downloaded {a}"))?;
    let m: Manifest = get_doc(pin.manifest.as_deref().ok_or_else(|| anyhow!("no snapshot"))?)?;
    let cache = cache_dir(a);
    let (heads, tags) = visible_refs(&m);
    let def = m.default_branch().map(short_ref).or(heads.first().copied()).or(tags.first().copied()).unwrap_or("");
    let r = q.get("ref").map(String::as_str).unwrap_or(def).to_string();
    let full = m.refs.keys().find(|n| short_ref(n) == r).ok_or_else(|| anyhow!("{r:?} is not a published branch or tag"))?;
    let sha = m.refs[full].sha.clone();
    ensure!(cache.exists() && git::has_object(&cache, &sha), "{r} is not downloaded on this machine yet (gitseed clone / seed it)");
    let path = q.get("path").map(|p| p.trim_matches('/').to_string()).unwrap_or_default();
    ensure!(!path.split('/').any(|c| c == ".." || c == ".") && !path.chars().any(|c| c.is_control()), "bad path");
    Ok((m, cache, r, sha, path))
}

/// Exact bytes of one file, served as text/plain by the caller (the "raw" button on GitHub).
pub(crate) fn raw(a: &Address, q: &BTreeMap<String, String>) -> Result<Vec<u8>> {
    let (_, cache, _, sha, path) = resolve(a, q)?;
    anyhow::ensure!(!path.is_empty(), "no file given");
    let o = std::process::Command::new("git").arg("-C").arg(&cache).args(["cat-file", "blob", &format!("{sha}:{path}")]).output()?;
    anyhow::ensure!(o.status.success(), "no such file");
    Ok(o.stdout)
}

/// Branch menu + path bar, the file box (folders first) and the README under it.
fn tree_view(a: &Address, m: &Manifest, cache: &std::path::Path, r: String, sha: &str, path: &str, root: bool) -> Result<String> {
    let id = a.file_id();
    let link = |k: &str, p: &str| format!("/p/{id}/{k}?ref={}&path={}", qv(&r), qv(p));
    let out = crate::git::git(cache, &["ls-tree", "-l", &format!("{sha}:{path}")])?;
    let mut ents: Vec<(bool, &str, String)> = out
        .lines()
        .filter_map(|l| {
            let (meta, name) = l.split_once('\t')?;
            let f: Vec<&str> = meta.split_whitespace().collect();
            match f.get(1) {
                Some(&"tree") => Some((true, name, String::new())),
                Some(&"blob") => Some((false, name, f.get(3).and_then(|s| s.parse().ok()).map(human).unwrap_or_default())),
                _ => None, // submodules
            }
        })
        .collect();
    ents.sort_by(|x, y| y.0.cmp(&x.0).then(x.1.to_lowercase().cmp(&y.1.to_lowercase())));
    let (heads, tags) = visible_refs(m);
    let mut b = format!("<div class=bar>{}", ref_menu(a, m, &r, "tree", path));
    if root {
        b.push_str(&format!("<a class=muted href='/p/{id}/releases'>{I_BRANCH}<b>{}</b> branch{} {I_TAG}<b>{}</b> tag{}</a><span class=grow></span>{}", heads.len(), if heads.len() == 1 { "" } else { "es" }, tags.len(), if tags.len() == 1 { "" } else { "s" }, code_menu(a)));
    } else {
        b.push_str(&crumbs(a, &r, path));
    }
    b.push_str(&format!("</div><div class=box>{}<div class=scroll><table class=files><tbody>", last_commit(a, cache, &r, sha, path, root)));
    if !path.is_empty() {
        b.push_str(&format!("<tr><td class=fname>{I_DIR}<a href='{}' aria-label='Parent folder'>..</a></td><td></td></tr>", link("tree", path.rsplit_once('/').map(|x| x.0).unwrap_or(""))));
    }
    for (dir, name, size) in &ents {
        let p = if path.is_empty() { name.to_string() } else { format!("{path}/{name}") };
        b.push_str(&format!("<tr><td class=fname>{}<a href='{}'>{}</a></td><td class='muted num'>{size}</td></tr>", if *dir { I_DIR } else { I_FILE }, link(if *dir { "tree" } else { "blob" }, &p), esc(name)));
    }
    b.push_str("</tbody></table></div></div>");
    if let Some((_, n, _)) = ents.iter().find(|(d, n, _)| !d && n.to_lowercase().starts_with("readme")) {
        let p = if path.is_empty() { n.to_string() } else { format!("{path}/{n}") };
        let o = std::process::Command::new("git").arg("-C").arg(cache).args(["cat-file", "blob", &format!("{sha}:{p}")]).output()?;
        if o.status.success() && o.stdout.len() <= 1 << 20 && !o.stdout.contains(&0) {
            let t = String::from_utf8_lossy(&o.stdout);
            let body = if is_md(n) { md_html(&t) } else { format!("<pre>{}</pre>", esc(&t)) };
            b.push_str(&readme_box(n, Some(link("blob", &p)), &body));
        }
    }
    Ok(b)
}

/// One `git show` patch as GitHub-style file boxes with added/removed lines tinted.
fn diff_html(patch: &str) -> String {
    let mut out = String::new();
    let mut open = false;
    for l in patch.lines() {
        if let Some(rest) = l.strip_prefix("diff --git ") {
            if open {
                out.push_str("</pre></div>");
            }
            let name = rest.rsplit_once(" b/").map(|x| x.1).unwrap_or(rest);
            out.push_str(&format!("<div class=box><div class=boxhead>{I_FILE}<b class=mono>{}</b></div><pre class='code diff'>", esc(name)));
            open = true;
            continue;
        }
        if !open || l.starts_with("index ") || l.starts_with("--- ") || l.starts_with("+++ ") {
            continue;
        }
        let cls = match l.as_bytes().first() {
            Some(b'+') => " class=add",
            Some(b'-') => " class=del",
            Some(b'@') => " class=hunk",
            Some(b' ') | None => "",
            _ => " class=dm", // mode changes, "Binary files differ"
        };
        out.push_str(&format!("<span{cls}>{}</span>", esc(l)));
    }
    if open {
        out.push_str("</pre></div>");
    }
    out
}

/// File and commit browser over the verified local copy (only refs the signed snapshot lists).
pub(crate) fn browse(a: &Address, kind: &str, q: &BTreeMap<String, String>, live: bool) -> Result<String> {
    use crate::git;
    use anyhow::ensure;
    let (m, cache, r, sha, path) = resolve(a, q)?;
    let id = a.file_id();
    let link = |k: &str, p: &str| format!("/p/{id}/{k}?ref={}&path={}", qv(&r), qv(p));
    let mut b = top(true, "Browsing the copy this machine verified");
    b.push_str(&repo_head(a, Some(&m), if kind == "log" || kind == "commit" { "log" } else { "code" }, true));
    if !live {
        b.push_str("<p class='band mirror'>This page comes from a public mirror. Check the project with your own client before you use this code.</p>");
    }
    match kind {
        "tree" => b.push_str(&tree_view(a, &m, &cache, r.clone(), &sha, &path, false)?),
        "blob" => {
            let spec = format!("{sha}:{path}");
            let size: u64 = git::git(&cache, &["cat-file", "-s", &spec])?.trim().parse()?;
            let name = path.rsplit('/').next().unwrap_or("");
            let src = q.get("view").is_some_and(|v| v == "source");
            b.push_str(&format!("<div class=bar>{}{}</div><div class=box>{}</div>", ref_menu(a, &m, &r, "blob", &path), crumbs(a, &r, &path), last_commit(a, &cache, &r, &sha, &path, false)));
            let o = if size > 1 << 20 { None } else { Some(std::process::Command::new("git").arg("-C").arg(&cache).args(["cat-file", "blob", &spec]).output()?.stdout) };
            let text = o.as_ref().filter(|o| !o.contains(&0)).map(|o| String::from_utf8_lossy(o).into_owned());
            let toggle = if is_md(name) {
                let l = link("blob", &path);
                format!("<span class=seg><a href='{l}'{}>Preview</a><a href='{l}&view=source'{}>Code</a></span>", if src { "" } else { " aria-current=true" }, if src { " aria-current=true" } else { "" })
            } else {
                String::new()
            };
            let lines = text.as_ref().map(|t| format!("{} lines · ", t.lines().count())).unwrap_or_default();
            b.push_str(&format!("<div class=box><div class=boxhead>{toggle}<span class=muted>{lines}{}</span><span class=grow></span><a class=btn href='{}'>Raw</a></div>", human(size), link("raw", &path)));
            match (o, text) {
                (None, _) => b.push_str(&format!("<p class='pad muted'>This file is {}, too large to show here. Use Raw, or clone the project to read it.</p>", human(size))),
                (Some(_), None) => b.push_str("<p class='pad muted'>Binary file not shown. Use Raw to download it.</p>"),
                (_, Some(t)) if is_md(name) && !src => b.push_str(&format!("<article class=md>{}</article>", md_html(&t))),
                (_, Some(t)) => {
                    b.push_str("<div class=scroll><table class=lines><tbody>");
                    for (i, l) in t.lines().enumerate() {
                        b.push_str(&format!("<tr id=L{0}><td class=ln><a href='#L{0}'>{0}</a></td><td class=lc>{1}</td></tr>", i + 1, esc(l)));
                    }
                    b.push_str("</tbody></table></div>");
                }
            }
            b.push_str("</div>");
        }
        "log" => {
            let out = git::git(&cache, &["log", "-n", "200", "--format=%H%x09%cs%x09%G?%x09%an%x09%s", &sha])?;
            b.push_str(&format!("<div class=bar>{}<span class=muted>History of {}, newest first</span></div>", ref_menu(a, &m, &r, "log", ""), esc(&r)));
            let mut day = "";
            for l in out.lines() {
                let f: Vec<&str> = l.splitn(5, '\t').collect();
                if f.len() < 5 {
                    continue;
                }
                if f[1] != day {
                    if !day.is_empty() {
                        b.push_str("</ol>");
                    }
                    day = f[1];
                    b.push_str(&format!("<h2 class=day>Commits on {}</h2><ol class='box commits'>", esc(day)));
                }
                let c = format!("/p/{id}/commit?ref={}&sha={}", qv(&r), f[0]);
                let sig = if f[2] == "N" { "" } else { " <span class=pill title='This page does not check commit signatures. gitseed verify does.'>Signed, not checked here</span>" };
                b.push_str(&format!("<li><div><a class=msg href='{c}'>{}</a><p><b>{}</b> committed on {}{sig}</p></div><a class='btn mono' href='{c}'>{}</a></li>", esc(f[4]), esc(f[3]), esc(f[1]), &f[0][..7]));
            }
            if !day.is_empty() {
                b.push_str("</ol>");
            }
        }
        "commit" => {
            let c = q.get("sha").cloned().unwrap_or_default();
            ensure!(is_hex(&c, 40) && git::is_ancestor(&cache, &c, &sha), "not a commit of {r}");
            let h = git::git(&cache, &["log", "-1", "--format=%an%x00%cs%x00%G?%x00%P%x00%s%x00%b", &c])?;
            let f: Vec<&str> = h.splitn(6, '\0').collect();
            ensure!(f.len() == 6, "unreadable commit");
            let parents: String = f[3].split_whitespace().map(|p| format!(" <a class=mono href='/p/{id}/commit?ref={}&sha={p}'>{}</a>", qv(&r), &p[..7.min(p.len())])).collect();
            b.push_str(&format!(
                "<div class=box><div class='boxhead commit'><h2>{}</h2>{}</div><div class=pad><p><b>{}</b> committed on {}{}</p><p class=muted><span class=mono>commit {c}</span>{}</p></div></div>",
                esc(f[4]),
                if f[5].trim().is_empty() { String::new() } else { format!("<pre class=body>{}</pre>", esc(f[5].trim_end())) },
                esc(f[0]),
                esc(f[1]),
                if f[2] == "N" { "" } else { " <span class=pill title='This page does not check commit signatures. gitseed verify does.'>Signed, not checked here</span>" },
                if parents.is_empty() { String::new() } else { format!(" · parent{parents}") }
            ));
            let out = git::git(&cache, &["show", "--stat", "--patch", "--format=", "--no-color", &c])?;
            let shown: String = out.chars().take(300_000).collect();
            let (stat, patch) = shown.split_once("\ndiff --git ").map(|(s, p)| (s.to_string(), format!("diff --git {p}"))).unwrap_or((shown.clone(), String::new()));
            b.push_str(&format!("<pre class='code stat'>{}</pre>{}", esc(stat.trim_matches('\n')), diff_html(&patch)));
            if shown.len() < out.len() {
                b.push_str("<p class=muted>Cut off here. Clone the project to see the whole commit.</p>");
            }
        }
        _ => anyhow::bail!("no such page"),
    }
    Ok(page(&a.name, &b, None))
}

/// Static, server-less project pages for a mirror (the search page is index::write_site).
pub fn write_static_site(dir: &std::path::Path, addrs: &[Address]) -> Result<()> {
    std::fs::create_dir_all(dir.join("p"))?;
    std::fs::create_dir_all(dir.join("fonts"))?;
    for (n, b) in FONTS {
        std::fs::write(dir.join("fonts").join(n), b)?;
    }
    let net = Net::offline();
    let rt = tokio::runtime::Handle::try_current();
    let render = |a: &Address| -> String {
        let fut = project_html(&net, a, false, None, "code");
        match &rt {
            Ok(h) => tokio::task::block_in_place(|| h.block_on(fut)),
            Err(_) => tokio::runtime::Runtime::new().unwrap().block_on(fut),
        }
    };
    for a in addrs {
        let html = render(a).replace("href='/p/", "href='../p/").replace("url(/fonts/", "url(../fonts/");
        std::fs::write(dir.join("p").join(format!("{}.{}.html", a.root, a.name)), html)?;
    }
    Ok(())
}

/// The one-glance verdict: computed by this machine (live), or a mirror's claims, labelled as such.
fn verdict_band(a: &Address, r: &trust::Resolved, reports: &[trust::RefReport], live: bool) -> String {
    let mut b = String::new();
    let any_fail = !r.failures.is_empty() || reports.iter().any(|x| matches!(x.verdict, Verdict::Fail(_)));
    let maintainers = r.policy.maintainers.iter().map(|m| format!("{} <span class=mono>{}</span>", esc(&m.label), &fpr(&m.key)[..9])).collect::<Vec<_>>().join(", ");
    if live {
        let (cls, msg) = if any_fail {
            ("fail", "Verification failed. Do not use this code. The reasons are listed below.".to_string())
        } else {
            match &r.identity {
                Identity::Verified(u) => ("ok", format!("Published by the owner of {}. Your client checked the proof and every signature.", u.iter().map(|x| esc(x)).collect::<Vec<_>>().join(", "))),
                Identity::Pinned => ("warn", "Same publisher you trusted before. Nothing public proves who they are.".into()),
                Identity::Unknown => ("warn", "Unknown publisher. Compare this key with one the author published somewhere you trust.".into()),
            }
        };
        b.push_str(&format!(
            "<section class='band {cls}'><p class=verdict>{msg}</p>{}",
            meta(&[("Key", format!("<span class=mono>{}</span>", fpr(&r.policy.root))), ("Maintainers", maintainers), ("Signatures required on", esc(&r.policy.require_signed))])
        ));
        let mut items = String::new();
        for (u, res) in &r.proof_results {
            items.push_str(&format!("<li>{} <a href='{}' rel=noreferrer>{}</a>{}</li>", if res.is_ok() { "Proof checked:" } else { "Proof failed:" }, esc(u), esc(u), res.as_ref().err().map(|e| format!(" ({})", esc(e))).unwrap_or_default()));
        }
        for f in &r.failures {
            items.push_str(&format!("<li><b>{}</b></li>", esc(&f.to_string())));
        }
        for w in &r.warnings {
            items.push_str(&format!("<li>{}</li>", esc(w)));
        }
        if !items.is_empty() {
            b.push_str(&format!("<ul>{items}</ul>"));
        }
        b.push_str("</section>");
    } else {
        let claims = r.policy.proofs.iter().map(|u| esc(&proof_domain(u))).collect::<Vec<_>>().join(", ");
        b.push_str(&format!(
            "<section class='band mirror'><p class=verdict>This page comes from a public mirror, which could have edited it. Nothing here proves who published this project.</p>{}<p style='margin-top:.9rem'>Copy the address from the author's own website, then let your client check it: <code>gitseed verify {}</code></p></section>",
            meta(&[("Claimed key", format!("<span class=mono>{}</span>", fpr(&r.policy.root))), ("Claimed identity", if claims.is_empty() { "none".into() } else { format!("{claims} (unchecked)") })]),
            esc(&a.to_string())
        ));
    }
    b
}

/// Releases, tags and branches in one table, with release files under their tag.
fn refs_section(a: &Address, m: &Manifest, reports: &[trust::RefReport], live: bool) -> String {
    let mut b = String::new();
    b.push_str("<h2 id=releases>Releases, tags and branches</h2><div class=scroll><table><thead><tr><th>Name</th><th>Date</th><th>Commit</th><th>Signed by</th><th>Status</th><th>Size</th></tr></thead><tbody>");
    let mut names: Vec<&String> = m.refs.keys().filter(|n| !n.starts_with("refs/heads/gitseed/")).collect();
    names.sort_by(|x, y| (!x.starts_with("refs/tags/")).cmp(&!y.starts_with("refs/tags/")).then(version_cmp(y, x)));
    for n in names {
        let e = &m.refs[n];
        let is_tag = n.starts_with("refs/tags/");
        let rep = reports.iter().find(|x| &x.name == n);
        let (signer, status) = match rep {
            Some(x) => (
                match &x.sig {
                    SigStatus::Good(w) => esc(w),
                    SigStatus::Unsigned => "<span class=muted>none</span>".into(),
                    SigStatus::Bad(_) => "<span class='st fail'>not a project signer</span>".into(),
                },
                status_html(x, is_tag),
            ),
            None => ("<span class=muted>not checked</span>".into(), if live { "<span class=muted>Not downloaded yet</span>".into() } else { "<span class=muted>Check with your client</span>".into() }),
        };
        let size: u64 = m.segs_for(std::slice::from_ref(n)).iter().map(|s| s.blob.size).sum();
        let latest = rep.is_some_and(|x| x.latest);
        let browse = if live && rep.is_some() { format!("<a href='/p/{0}/tree?ref={1}'>Files</a><a href='/p/{0}/log?ref={1}'>Commits</a>", a.file_id(), qv(short_ref(n))) } else { String::new() };
        // cloning one ref fetches only the data that ref needs
        let browse = format!("<div class=crumbs>{browse}<span><code class=sr>gitseed clone {} --ref {}</code><button type=button class=linkbtn data-copy>Copy clone command</button></span></div>", esc(&a.to_string()), esc(short_ref(n)));
        b.push_str(&format!(
            "<tr><td><span class=ref>{}</span><div class=muted>{}</div>{browse}</td><td>{}</td><td class=mono>{}</td><td>{signer}</td><td>{status}</td><td>{}</td></tr>",
            esc(short_ref(n)),
            if latest { "newest signed release" } else if is_tag { "release" } else { "branch" },
            rep.map(|x| esc(&x.date)).unwrap_or_default(),
            &e.sha[..10],
            human(size)
        ));
        let files: Vec<String> = m.assets.iter().filter(|x| is_tag && x.tag == short_ref(n)).map(|x| {
            let cov = match rep {
                Some(r) if r.tag_files.contains(&x.blob.sha256) => "<span class='st ok'>in the signed tag</span>",
                Some(_) => "<span class='st warn'>not in the tag signature</span>",
                None => "",
            };
            format!("<div>{} ({}) <span class=mono>sha256 {}</span> {cov}</div>", esc(&x.path), human(x.blob.size), x.blob.sha256)
        }).collect();
        if !files.is_empty() {
            b.push_str(&format!("<tr><td></td><td colspan=5 class=files>{}</td></tr>", files.join("")));
        }
    }
    b.push_str(&format!("</tbody></table></div><p class=muted style='margin-top:.75rem;max-width:44rem'>Release file hashes are {}. Check a downloaded file with <code>gitseed verify-file</code>.</p>", if live { "pinned in the signed snapshot" } else { "as claimed by this mirror" }));

    b
}

/// Other keys publishing the same history, each with its glyph to compare.
fn others_section(r: &trust::Resolved, m: &Manifest, live: bool) -> String {
    let mut b = String::new();
    let others = trust::other_publishers(m, &r.roots);
    if !others.is_empty() {
        b.push_str("<h2 id=others>Other publishers of the same history</h2><p class=desc style='margin-bottom:1.25rem'>These keys publish the same history, so they are forks or impostors, never this page's publisher. Compare their glyphs with the one above. The identity proof decides which one is the author.</p><div class=pubs>");
        for (oa, om) in others {
            let look = if trust::lookalike(&oa.root, &r.policy.root) { " <span class=flag>Lookalike key</span>" } else { "" };
            let claim = claims_of(&om.policy);
            b.push_str(&format!(
                "<div class=pub>{}<div><a class=mono href='{}p/{}.{}.html'>{}</a>{look} publishing “{}”{}</div></div>",
                seed_glyph(&oa.root, 44, false),
                if live { "/" } else { "../" },
                oa.root,
                esc(&oa.name),
                fpr(&oa.root),
                esc(&oa.name),
                meta(&[("Claims", if claim.is_empty() { "no identity".into() } else { format!("{claim} (unchecked)") }), ("Updated", fmt_time(om.seq))])
            ));
        }
        b.push_str("</div>");
    }
    b
}

/// The local UI's "Seed this project" button.
fn host_section(a: &Address) -> String {
    let mut b = String::new();
    let following = seed::SeedConfig::load().ok().and_then(|c| c.rule_for(a)).is_some();
    b.push_str(&format!(
        "<section><h2>Host it</h2><p class=desc>Seeding keeps this project alive if its other hosts disappear. Branches and tags follow your seed.toml rules.</p><p style='margin-top:1rem'><button type=button class=primary id=f data-a='{}'>{}</button> <span id=fs class=muted role=status></span></p>
<script>{}</script></section>",
        esc(&a.to_string()),
        if following { "Update seeding" } else { "Seed this project" },
        FOLLOW_JS
    ));
    b
}
