//! `index.sqlite`: the FTS5 database the search page reads in place.
use crate::prelude::*;

pub struct Row {
    pub address: String,
    pub root: String,
    pub name: String,
    pub description: String,
    pub topics: Vec<String>,
    pub license: String,
    pub readme: String,
    pub updated: i64,
    pub pid: String,
    pub claims: Vec<String>,
    pub roots_verified: Option<bool>,
    pub refs: Vec<String>,
    pub size: u64,
}

pub fn rows(idx: &MirrorIndex) -> Vec<Row> {
    idx.projects
        .iter()
        .filter_map(|e| {
            let a = Address::parse(&e.address).ok()?;
            let m: Manifest = get_doc(&e.manifest).ok()?;
            let claims = get_doc::<Policy>(&e.policy).map(|p| p.proofs.iter().map(|u| proof_domain(u)).collect()).unwrap_or_default();
            let def: Vec<String> = m.default_branch().into_iter().map(String::from).collect();
            let size = m.segs_for(&def).iter().map(|s| s.blob.size).sum();
            Some(Row {
                address: e.address.clone(),
                root: a.root,
                name: a.name,
                description: m.description.clone(),
                topics: m.topics.clone(),
                license: m.license.clone(),
                readme: m.readme.clone(),
                updated: m.seq,
                pid: m.project_id(),
                claims,
                roots_verified: e.roots_verified,
                refs: m.refs.keys().filter(|r| !r.starts_with("refs/heads/gitseed/")).map(|r| short_ref(r).to_string()).collect(),
                size,
            })
        })
        .collect()
}

pub fn write_sqlite(path: &Path, rows: &[Row], generated: i64) -> Result<()> {
    let tmp = path.with_extension("sqlite.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut c = rusqlite::Connection::open(&tmp)?;
        // small pages: a browser reading with HTTP range requests fetches only what a query touches
        c.execute_batch(
            "PRAGMA page_size=1024; PRAGMA journal_mode=DELETE;
CREATE TABLE meta(k TEXT PRIMARY KEY, v TEXT);
CREATE TABLE projects(id INTEGER PRIMARY KEY, address TEXT NOT NULL UNIQUE, root TEXT NOT NULL, name TEXT NOT NULL, fpr TEXT,
  description TEXT, topics TEXT, license TEXT, updated INTEGER, pid TEXT, claims TEXT, roots_verified INTEGER, refs TEXT, size INTEGER);
CREATE INDEX projects_pid ON projects(pid);
CREATE INDEX projects_name ON projects(name);
CREATE VIRTUAL TABLE search USING fts5(name, description, topics, readme);",
        )?;
        let t = c.transaction()?;
        {
            let mut ins = t.prepare("INSERT INTO projects VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)")?;
            let mut fts = t.prepare("INSERT INTO search(rowid,name,description,topics,readme) VALUES(?1,?2,?3,?4,?5)")?;
            for (i, r) in rows.iter().enumerate() {
                let id = i as i64 + 1;
                let topics = r.topics.join(" ");
                ins.execute(rusqlite::params![id, r.address, r.root, r.name, fpr(&r.root), r.description, topics, r.license, r.updated, r.pid, r.claims.join(" "), r.roots_verified, r.refs.join(" "), r.size as i64])?;
                fts.execute(rusqlite::params![id, r.name, r.description, topics, r.readme])?;
            }
            t.execute("INSERT INTO meta VALUES('generated', ?1), ('projects', ?2)", rusqlite::params![generated.to_string(), rows.len().to_string()])?;
        }
        t.commit()?;
        c.execute_batch("INSERT INTO search(search) VALUES('optimize'); VACUUM;")?;
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// Full-text query against an index.sqlite (`gitseed index search`, and the indexer's own tests).
pub fn query(db: &Path, q: &str) -> Result<Vec<(String, String)>> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let terms: Vec<String> = q.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '_').filter(|t| !t.is_empty()).map(|t| format!("\"{t}\"*")).collect();
    let mut out = vec![];
    if terms.is_empty() {
        let mut s = c.prepare("SELECT address, description FROM projects ORDER BY name LIMIT 100")?;
        for r in s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
            out.push(r?);
        }
    } else {
        let mut s = c.prepare("SELECT p.address, p.description FROM search JOIN projects p ON p.id=search.rowid WHERE search MATCH ?1 ORDER BY rank LIMIT 100")?;
        for r in s.query_map([terms.join(" ")], |r| Ok((r.get(0)?, r.get(1)?)))? {
            out.push(r?);
        }
    }
    Ok(out)
}
