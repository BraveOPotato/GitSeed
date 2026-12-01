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
            "<article class=rec>{}<div><h3 class=taxon><a href='{base}p/{}.{}.html'>{}</a></h3><p class=desc>{}</p>{}",
            seed_glyph(&a.root, 56, false),
            a.root,
            esc(&a.name),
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

/// Project page. `live` = rendered by the local client, which verified everything itself.
pub async fn project_html(net: &Net, a: &Address, live: bool, token: Option<&str>) -> String {
    let home = if live { "/" } else { "../index.html" };
    let r = match trust::resolve(net, a).await {
        Ok(r) => r,
        Err(e) => {
            return page(&a.name, &format!("<nav class=top><a class=brand href='{home}'>gitseed</a></nav><div class=err><h1 class=taxon style='font-size:3rem'>{}</h1><p>This project could not be loaded: {}</p><p class=muted>{}</p></div>", esc(&a.name), esc(&format!("{e:#}")), esc(&a.to_string())), token);
        }
    };
    let m = r.manifest.as_ref();
    let mut b = format!("<nav class=top><a class=brand href='{home}'>gitseed</a><p>{}</p></nav>", if live { "Checked by this machine" } else { "Public mirror page" });
    b.push_str(&format!(
        "<header class=proj>{}<div><h1 class=taxon>{}</h1>{}{}</div></header>",
        seed_glyph(&r.policy.root, 132, true),
        esc(&a.name),
        m.filter(|m| !m.description.is_empty()).map(|m| format!("<p class=desc>{}</p>", esc(&m.description))).unwrap_or_default(),
        copy_cmd(&format!("gitseed clone {a}"), "Copy")
    ));

    let cache = cache_dir(a);
    let reports = if live && cache.exists() { trust::ref_reports(&cache, &r, &BTreeMap::new()) } else { vec![] };
    b.push_str(&verdict_band(a, &r, &reports, live));
    if let Some(m) = m {
        b.push_str(&refs_section(a, m, &reports, live));
        b.push_str(&others_section(&r, m, live));
        b.push_str(&commands_section(a, &r, m));
        if live {
            b.push_str(&host_section(a));
        }
        if !m.readme.is_empty() {
            b.push_str(&format!("<h2>README</h2><article class='readme md'>{}</article>", md_html(&m.readme)));
        }
    }
    page(&a.name, &b, token)
}

pub(crate) fn home_html(q: &str, token: Option<&str>) -> String {
    let n = known_projects().len();
    let body = format!(
        "<nav class=top><a class=brand href='/'>gitseed</a><p>{n} project{} known to this machine</p></nav>
<form class=hero role=search><label for=q>Search the projects this machine knows</label><input class=big id=q type=search name=q value='{}' placeholder='Name or topic' autofocus>
<p class=note>Everything here was checked by your own client. Trusted publishers come first, then the keys this machine saw first.</p></form>
<div class=layout><div>{}</div><aside class=rail><h2>Find more</h2><p>Follow an index to search everything it lists, offline:</p>{}<p>Or learn one mirror's projects:</p>{}<p>Share what you know as a static site:</p>{}</aside></div>",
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
fn resolve<'a>(a: &Address, q: &'a BTreeMap<String, String>) -> Result<(Manifest, PathBuf, &'a str, String, String)> {
    use crate::git;
    use anyhow::{anyhow, ensure};
    let pin = load_pin(a)?.ok_or_else(|| anyhow!("this machine has not downloaded {a}"))?;
    let m: Manifest = get_doc(pin.manifest.as_deref().ok_or_else(|| anyhow!("no snapshot"))?)?;
    let cache = cache_dir(a);
    let def = m.default_branch().map(short_ref).unwrap_or("");
    let r: &str = q.get("ref").map(String::as_str).unwrap_or(def);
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

/// File and commit browser over the verified local copy (only refs the signed snapshot lists).
pub(crate) fn browse(a: &Address, kind: &str, q: &BTreeMap<String, String>, live: bool) -> Result<String> {
    use crate::git;
    use anyhow::ensure;
    let (m, cache, r, sha, path) = resolve(a, q)?;
    let id = a.file_id();
    let link = |k: &str, p: &str| format!("/p/{id}/{k}?ref={}&path={}", esc(r), esc(p));
    let mut b = String::new();
    if !live {
        b.push_str("<p class='band mirror'>This page comes from a public mirror. Check the project with your own client before you use this code.</p>");
    }
    let refs: Vec<String> = m.refs.keys().filter(|n| !n.starts_with("refs/heads/gitseed/")).map(|n| short_ref(n)).map(|n| if n == r { format!("<b aria-current=true>{}</b>", esc(n)) } else { format!("<a href='/p/{id}/{kind}?ref={0}'>{0}</a>", esc(n)) }).collect();
    b.insert_str(0, "<nav class=top><a class=brand href='/'>gitseed</a><p>Browsing the copy this machine verified</p></nav>");
    b.push_str(&format!(
        "<header class=proj style='padding:2rem 0 .5rem'>{}<div><h1 class=taxon style='font-size:clamp(2rem,1.4rem + 2.5vw,3rem)'><a href='/p/{id}.html' style='text-decoration:none'>{}</a></h1><div class=crumbs><span>{} at <span class=mono>{}</span></span><a href='{}'>Files</a><a href='/p/{id}/log?ref={}'>History</a></div>{}</div></header>",
        seed_glyph(&a.root, 64, false),
        esc(&a.name),
        esc(r),
        &sha[..10],
        link("tree", ""),
        esc(r),
        if refs.len() > 1 { format!("<div class=crumbs><span class=muted>Switch to</span>{}</div>", refs.join("")) } else { String::new() }
    ));
    match kind {
        "tree" => {
            let out = git::git(&cache, &["ls-tree", "-l", &format!("{sha}:{path}")])?;
            b.push_str(&format!("<h2 class=mono>/{}</h2><div class=scroll><table><thead><tr><th>Name</th><th>Size</th></tr></thead><tbody>", esc(&path)));
            if !path.is_empty() {
                b.push_str(&format!("<tr><td><a href='{}'>..</a></td><td></td></tr>", link("tree", path.rsplit_once('/').map(|x| x.0).unwrap_or(""))));
            }
            for l in out.lines() {
                let Some((meta, name)) = l.split_once('\t') else { continue };
                let f = meta.split_whitespace().collect::<Vec<_>>();
                let p = if path.is_empty() { name.to_string() } else { format!("{path}/{name}") };
                let (k, size) = match f.get(1) {
                    Some(&"tree") => ("tree", String::new()),
                    Some(&"blob") => ("blob", f.get(3).and_then(|s| s.parse().ok()).map(human).unwrap_or_default()),
                    _ => continue, // submodules
                };
                b.push_str(&format!("<tr><td class=mono><a href='{}'>{}{}</a></td><td class=muted>{size}</td></tr>", link(k, &p), esc(name), if k == "tree" { "/" } else { "" }));
            }
            b.push_str("</tbody></table></div>");
            let readme = out.lines().filter_map(|l| l.split_once('\t')).filter(|(m, _)| m.contains(" blob ")).map(|x| x.1).find(|n| n.to_lowercase().starts_with("readme"));
            if let Some(n) = readme {
                let p = if path.is_empty() { n.to_string() } else { format!("{path}/{n}") };
                let o = std::process::Command::new("git").arg("-C").arg(&cache).args(["cat-file", "blob", &format!("{sha}:{p}")]).output()?;
                if o.status.success() && o.stdout.len() <= 1 << 20 && !o.stdout.contains(&0) {
                    let t = String::from_utf8_lossy(&o.stdout);
                    let body = if is_md(n) { md_html(&t) } else { format!("<pre>{}</pre>", esc(&t)) };
                    b.push_str(&format!("<h2 class=mono><a href='{}'>{}</a></h2><article class='readme md'>{body}</article>", link("blob", &p), esc(n)));
                }
            }
        }
        "blob" => {
            let spec = format!("{sha}:{path}");
            let size: u64 = git::git(&cache, &["cat-file", "-s", &spec])?.trim().parse()?;
            let name = path.rsplit('/').next().unwrap_or("");
            let src = q.get("view").is_some_and(|v| v == "source");
            let view = if is_md(name) { format!(" <a href='{}{}'>{}</a>", link("blob", &path), if src { "" } else { "&view=source" }, if src { "Rendered" } else { "Source" }) } else { String::new() };
            b.push_str(&format!("<h2 class=mono>/{}</h2><p class=crumbs><a href='{}'>Raw</a>{view}<span class=muted>{}</span></p><div>", esc(&path), link("raw", &path), human(size)));
            if size > 1 << 20 {
                b.push_str(&format!("<p class=muted>This file is {}, too large to show here. Clone the project to read it.</p>", human(size)));
            } else {
                let o = std::process::Command::new("git").arg("-C").arg(&cache).args(["cat-file", "blob", &spec]).output()?;
                if o.stdout.contains(&0) {
                    b.push_str(&format!("<p class=muted>Binary file, {}.</p>", human(size)));
                } else if is_md(name) && !src {
                    b.push_str(&format!("<article class='readme md'>{}</article>", md_html(&String::from_utf8_lossy(&o.stdout))));
                } else {
                    b.push_str(&format!("<pre class=code>{}</pre>", esc(&String::from_utf8_lossy(&o.stdout))));
                }
            }
            b.push_str("</div>");
        }
        "log" => {
            let out = git::git(&cache, &["log", "-n", "200", "--format=%H%x09%cs%x09%G?%x09%an%x09%s", &sha])?;
            b.push_str("<h2>History</h2><div class=scroll><table><thead><tr><th>Commit</th><th>Date</th><th>Signature</th><th>Author</th><th>Message</th></tr></thead><tbody>");
            for l in out.lines() {
                let f: Vec<&str> = l.splitn(5, '\t').collect();
                if f.len() < 5 {
                    continue;
                }
                let sig = if f[2] == "N" { "<span class=muted>none</span>" } else { "<span class=muted>signed (check it with gitseed verify)</span>" };
                b.push_str(&format!("<tr><td class=mono><a href='/p/{id}/commit?ref={}&sha={}'>{}</a></td><td>{}</td><td>{sig}</td><td>{}</td><td>{}</td></tr>", esc(r), f[0], &f[0][..10], esc(f[1]), esc(f[3]), esc(f[4])));
            }
            b.push_str("</tbody></table></div>");
        }
        "commit" => {
            let c = q.get("sha").cloned().unwrap_or_default();
            ensure!(is_hex(&c, 40) && git::is_ancestor(&cache, &c, &sha), "not a commit of {r}");
            let out = git::git(&cache, &["show", "--stat", "--patch", "--format=fuller", "--no-color", &c])?;
            let shown: String = out.chars().take(300_000).collect();
            b.push_str(&format!("<h2>Commit <span class=mono>{}</span></h2><pre class=code>{}</pre>{}", &c[..10], esc(&shown), if shown.len() < out.len() { "<p class=muted>Cut off here. Clone the project to see the whole commit.</p>" } else { "" }));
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
        let fut = project_html(&net, a, false, None);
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
    b.push_str("<h2>Releases, tags and branches</h2><div class=scroll><table><thead><tr><th>Name</th><th>Date</th><th>Commit</th><th>Signed by</th><th>Status</th><th>Size</th></tr></thead><tbody>");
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
        let browse = if live && rep.is_some() { format!("<a href='/p/{0}/tree?ref={1}'>Files</a><a href='/p/{0}/log?ref={1}'>History</a>", a.file_id(), esc(short_ref(n))) } else { String::new() };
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
    b.push_str(&format!("</tbody></table></div><p class=muted style='margin-top:.75rem;max-width:44rem'>Release file hashes are {}. Check a downloaded file with the verify-file command below.</p>", if live { "pinned in the signed snapshot" } else { "as claimed by this mirror" }));

    b
}

/// Other keys publishing the same history, each with its glyph to compare.
fn others_section(r: &trust::Resolved, m: &Manifest, live: bool) -> String {
    let mut b = String::new();
    let others = trust::other_publishers(m, &r.roots);
    if !others.is_empty() {
        b.push_str("<h2>Other publishers of the same history</h2><p class=desc style='margin-bottom:1.25rem'>These keys publish the same history, so they are forks or impostors, never this page's publisher. Compare their glyphs with the one above. The identity proof decides which one is the author.</p><div class=pubs>");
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

/// Commands to fetch and check this project with your own client.
fn commands_section(a: &Address, r: &trust::Resolved, m: &Manifest) -> String {
    let mut b = String::new();
    b.push_str(&format!(
        "<h2>Get and verify</h2><div class=cmds>{}{}</div>{}",
        copy_cmd(&format!("gitseed verify {a} --ref <tag>"), "Copy"),
        copy_cmd(&format!("gitseed verify-file {a} <downloaded file>"), "Copy"),
        meta(&[("Snapshot", format!("<span class=mono>{}</span>", &r.manifest_sha.as_deref().unwrap_or("")[..16])), ("Signed by", esc(&r.signer_label(&m.signer))), ("On", fmt_time(m.seq)), ("Segments", m.segs.len().to_string())])
    ));
    b
}

/// The local UI's "Seed this project" button.
fn host_section(a: &Address) -> String {
    let mut b = String::new();
    let following = seed::SeedConfig::load().ok().and_then(|c| c.rule_for(a)).is_some();
    b.push_str(&format!(
        "<h2>Host it</h2><p class=desc>Seeding keeps this project alive if its other hosts disappear. Branches and tags follow your seed.toml rules.</p><p style='margin-top:1rem'><button type=button id=f data-a='{}'>{}</button> <span id=fs class=muted role=status></span></p>
<script>{}</script>",
        esc(&a.to_string()),
        if following { "Update seeding" } else { "Seed this project" },
        FOLLOW_JS
    ));
    b
}
