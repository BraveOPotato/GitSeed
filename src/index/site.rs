//! The static search page.
use super::*;
use crate::prelude::*;
use crate::web::{esc, page};

pub(crate) const SITE_FILES: &[(&str, &[u8])] = &[
    ("sqljs/index.js", include_bytes!("../../assets/sqljs/index.js")),
    ("sqljs/sqlite.worker.js", include_bytes!("../../assets/sqljs/sqlite.worker.js")),
    ("sqljs/sql-wasm.wasm", include_bytes!("../../assets/sqljs/sql-wasm.wasm")),
    ("sqljs/LICENSE", include_bytes!("../../assets/sqljs/LICENSE")),
    ("search.js", include_bytes!("../../assets/search.js")),
];

/// index.html + search scripts. Project pages (p/*.html) are written by web::write_static_site.
pub fn write_site(dir: &Path, rows: &[Row], generated: i64, key: Option<&str>) -> Result<()> {
    std::fs::create_dir_all(dir.join("sqljs"))?;
    std::fs::create_dir_all(dir.join("fonts"))?;
    for (n, b) in crate::web::FONTS {
        std::fs::write(dir.join("fonts").join(n), b)?;
    }
    for (p, b) in SITE_FILES {
        let dst = dir.join(p);
        if std::fs::read(&dst).ok().as_deref() != Some(*b) {
            std::fs::write(dst, b)?;
        }
    }
    let data: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| serde_json::json!({"a": r.address, "r": r.root, "n": r.name, "d": r.description, "t": r.topics.join(" "), "u": r.updated, "pid": r.pid, "v": r.roots_verified.map(|v| v as u8), "c": r.claims.join(" ")}))
        .collect();
    std::fs::write(dir.join("search-data.js"), format!("window.GS_DATA={};\n", serde_json::to_string(&data)?.replace("</", "<\\/")))?;
    let cmd = |c: &str| format!("<div class=cmd><code data-here>{}</code><button type=button data-copy>Copy</button></div>", esc(c));
    let mut rail = String::new();
    match key {
        Some(k) => {
            rail.push_str(&format!(
                "<h2>This index</h2>{}<dl class=meta><div><dt>Key</dt><dd class=mono>{}</dd></div></dl><p>Follow it to search offline and keep a copy of every signed document it lists:</p>{}<p>Re-serve it from your own machine:</p>{}",
                crate::web::seed_glyph(k, 72, false),
                fpr(k),
                cmd(&format!("gitseed index follow {k} --from HERE")),
                cmd(&format!("gitseed index mirror {k} --from HERE"))
            ));
            rail.push_str("<ul><li><a href='dump.torrent'>Download the whole site</a> with any BitTorrent client</li><li><a href='dump.json'>Signed list of every file</a></li><li><a href='index.json'>Every entry as JSON</a></li>");
        }
        None => {
            rail.push_str(&format!("<h2>This mirror</h2><p>Learn every project it lists:</p>{}<ul><li><a href='index.json'>Every entry as JSON</a></li>", cmd("gitseed import HERE")));
        }
    }
    if dir.join("bin").is_dir() {
        rail.push_str("<li><a href='bin/'>gitseed binaries</a>, checked by <code>gitseed self-update</code>, never by this page</li>");
    }
    rail.push_str("</ul>");
    let body = format!(
        "<nav class=top><a class=brand href='.'>gitseed index</a><p>{} project{}, updated {}</p></nav>
<form class=hero role=search onsubmit='return false'><label for=q>Search the catalogue</label><input class=big id=q type=search placeholder='Name or topic' autocomplete=off autofocus>
<p class=note>Anyone can run an index. This one can leave projects out, but it can't forge them: every entry is signed by its publisher. Check what you download with your own gitseed client.</p></form>
<div class=layout><div><p id=mode class=mode role=status>Loading the catalogue.</p><div id=r></div><noscript><p>Search needs JavaScript. Every entry is listed in <a href='index.json'>index.json</a>.</p></noscript></div><aside class=rail>{rail}</aside></div>
<script src='sqljs/index.js'></script><script src='search.js'></script>",
        rows.len(),
        if rows.len() == 1 { "" } else { "s" },
        esc(&fmt_time(generated))
    );
    std::fs::write(dir.join("index.html"), page("gitseed index", &body, None).replace("url(/fonts/", "url(fonts/"))?;
    Ok(())
}
