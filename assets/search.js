// gitseed index search. Over http(s) it queries index.sqlite in place with HTTP range requests
// (sql.js-httpvfs), so only the pages a query touches are downloaded. Without range support or on
// file:// it falls back to search-data.js (the whole list, loaded once).
(async () => {
  const $ = (id) => document.getElementById(id);
  const e = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => "&#" + c.charCodeAt(0) + ";");
  const out = $("r"), mode = $("mode");
  const fmt = (us) => new Date(us / 1000).toISOString().slice(0, 16).replace("T", " ") + " UTC";
  const fpr = (k) => [0, 4, 8, 12, 16].map((i) => k.slice(i, i + 4)).join("-");
  // the seed-head glyph: same algorithm as seed_glyph() in src/web.rs (a visual aid for comparing keys)
  const glyph = (key, px) => {
    const b = [];
    for (let i = 0; i < 64; i += 2) b.push(parseInt(key.slice(i, i + 2), 16));
    const f = (v) => v.toFixed(1);
    let d = "";
    if (b.length === 32 && !b.some(isNaN))
      for (let i = 0; i < 32; i++) {
        const x = b[i], y = b[(i + 11) % 32];
        if (((x ^ y) & 7) === 0) continue;
        const a = (i / 32 * 360 + ((x & 15) - 7.5) * 1.6) * (Math.PI / 180);
        const len = 26 + (x >> 4) * 1.3 + (y & 3) * 1.5;
        const tx = Math.cos(a) * len, ty = Math.sin(a) * len;
        d += `M${f(Math.cos(a) * 6)} ${f(Math.sin(a) * 6)}L${f(tx)} ${f(ty)}`;
        for (const k of [-0.5, 0, 0.5]) d += `M${f(tx)} ${f(ty)}L${f(tx + Math.cos(a + k) * 7)} ${f(ty + Math.sin(a + k) * 7)}`;
      }
    return `<svg class=glyph viewBox='-50 -50 100 100' width=${px} height=${px} role=img aria-label='Seed-head glyph of key ${e(fpr(key))}'><path d='${d}' fill=none stroke=currentColor stroke-width=${px < 48 ? 2.4 : 1.4} stroke-linecap=round /><circle r=5 fill=currentColor /></svg>`;
  };
  // commands in the side rail name this page's own address
  const here = location.protocol.startsWith("http") ? location.href.replace(/[?#].*$/, "").replace(/index\.html$/, "") : "<this URL>";
  document.querySelectorAll("code[data-here]").forEach((c) => (c.textContent = c.textContent.replace("HERE", here)));
  let search = null;

  async function rangeOk() {
    try {
      const r = await fetch("index.sqlite", { headers: { Range: "bytes=0-99" } });
      return r.status === 206;
    } catch (_) {
      return false;
    }
  }

  if (location.protocol.startsWith("http") && window.createDbWorker && (await rangeOk())) {
    try {
      // absolute URLs: the worker would resolve relative ones against sqljs/
      const abs = (p) => new URL(p, location.href).href;
      const w = await createDbWorker(
        [{ from: "inline", config: { serverMode: "full", url: abs("index.sqlite"), requestChunkSize: 1024 } }],
        abs("sqljs/sqlite.worker.js"),
        abs("sqljs/sql-wasm.wasm")
      );
      const cols = "p.address a,p.root r,p.name n,p.description d,p.topics t,p.updated u,p.pid pid,p.roots_verified v,p.claims c,(SELECT count(*) FROM projects x WHERE x.pid=p.pid) k";
      search = async (q) => {
        const terms = q.toLowerCase().match(/[\p{L}\p{N}_]+/gu) || [];
        if (!terms.length) return w.db.query(`SELECT ${cols} FROM projects p ORDER BY p.name LIMIT 50`);
        const m = terms.map((t) => '"' + t + '"*').join(" ");
        return w.db.query(`SELECT ${cols} FROM search JOIN projects p ON p.id=search.rowid WHERE search MATCH ? ORDER BY rank LIMIT 50`, [m]); // exec(sql, params): params is an array
      };
      mode.textContent = "Searching the database in place: only the parts a search needs are downloaded.";
    } catch (err) {
      console.warn("sqlite search unavailable:", err);
      mode.title = String(err);
    }
  }
  if (!search) {
    await new Promise((ok, no) => {
      const s = document.createElement("script");
      s.src = "search-data.js";
      s.onload = ok;
      s.onerror = no;
      document.head.appendChild(s);
    });
    const D = window.GS_DATA || [];
    const n = {};
    D.forEach((x) => (n[x.pid] = (n[x.pid] || 0) + 1));
    D.forEach((x) => (x.k = n[x.pid]));
    search = async (q) => {
      const w = q.toLowerCase().split(/\s+/).filter(Boolean);
      return D.filter((x) => w.every((t) => (x.n + " " + x.d + " " + x.t).toLowerCase().includes(t))).slice(0, 50);
    };
    mode.textContent = "This copy can't serve parts of files, so the whole list was downloaded once.";
  }

  async function draw() {
    const q = $("q").value;
    let rows;
    try {
      rows = await search(q);
    } catch (err) {
      out.innerHTML = `<div class=empty><p>The search failed: ${e(err && err.message ? err.message : err)}</p><p>Reload the page. If it keeps failing, every entry is listed in <a href='index.json'>index.json</a>.</p></div>`;
      return;
    }
    const meta = (items) => "<dl class=meta>" + items.filter((x) => x[1]).map(([k, v]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join("") + "</dl>";
    out.innerHTML =
      rows
        .map(
          (x) =>
            `<article class=rec>${glyph(x.r, 56)}<div><h3><a href='p/${e(x.r)}.${e(x.n)}.html'><span class=owner>${e(fpr(x.r).slice(0, 9))}</span> <span class=muted>/</span> <span class=taxon>${e(x.n)}</span></a></h3>` +
            `<p class=desc>${x.d ? e(x.d) : "<span class=muted>No description.</span>"}</p>` +
            meta([["Key", `<span class=mono>${e(fpr(x.r))}</span>`], ["Claims", x.c ? e(x.c) + " (unchecked)" : ""], ["Updated", e(fmt(x.u))]]) +
            (x.k > 1 ? `<p class=alert>${x.k} different keys publish this history. Check which one is the author before you clone.</p>` : "") +
            (x.v === 0 ? `<p class=also>This index found that the history this entry claims is not in its data.</p>` : "") +
            `<div class=cmd><code>gitseed clone ${e(x.a)}</code><button type=button data-copy>Copy</button></div></div></article>`
        )
        .join("") ||
      (q.trim()
        ? `<div class=empty><p>No project matches “${e(q)}”.</p><p>An index lists only what it was told about or found. Try other words, or follow more indexes.</p></div>`
        : "<div class=empty><p>This index doesn't list any projects yet.</p></div>");
  }
  const pre = new URLSearchParams(location.search).get("q");
  if (pre) $("q").value = pre;
  let t;
  $("q").oninput = () => {
    clearTimeout(t);
    t = setTimeout(draw, 150);
  };
  draw();
})();
