//! Signing a folder as a dump, pointing the index record at it, seeding it.
use super::*;
use crate::prelude::*;
use crate::net;
use crate::net::{Net};
use ed25519_dalek::SigningKey;

pub(crate) fn list_files(dir: &Path) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for e in std::fs::read_dir(dir.join(&rel))?.flatten() {
            let r = rel.join(e.file_name());
            let s = r.to_string_lossy().replace('\\', "/");
            if e.file_type()?.is_dir() {
                stack.push(r);
            } else if safe_path(&s) && !["dump.json", "dump.torrent"].contains(&s.as_str()) && !s.ends_with(".tmp") {
                out.push(s);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Sign the folder: writes dump.torrent and dump.json, stores dump.json as a blob, returns the pointer.
pub fn sign_dump(dir: &Path, key: &SigningKey) -> Result<(Dump, Pointer)> {
    let files = list_files(dir)?;
    let mut map = BTreeMap::new();
    for f in &files {
        let p = dir.join(f);
        let size = std::fs::metadata(&p)?.len();
        // ponytail: blobs/<sha256> are hard links of verified store files, so their name is their hash; re-hash them if dumps are ever assembled from untrusted input
        let sha = match f.strip_prefix("blobs/") {
            Some(s) if is_hex(s, 64) => s.to_string(),
            _ => sha256_file(&p)?,
        };
        map.insert(f.clone(), DumpFile { sha256: sha, size });
    }
    let (ih, t) = net::torrent_for_files(dir, &files, "gitseed-index")?;
    std::fs::write(dir.join("dump.torrent"), &t)?;
    let mut d = Dump { v: 1, key: pk_hex(key), seq: now_us(), torrent: ih, files: map, sig: String::new() };
    d.sign(key);
    let bytes = d.to_blob();
    std::fs::write(dir.join("dump.json"), &bytes)?;
    let sha = put_blob(&bytes)?;
    let (dih, _) = net::torrent_for(&blob_path(&sha), &sha)?;
    Ok((d, Pointer { d: sha, ih: dih }))
}

pub(crate) async fn publish_pointer(net: &Net, key: &SigningKey, p: &Pointer) -> String {
    let r = Record::new(key, INDEX_SALT, p);
    let _ = store_record(&r);
    if !net.cfg.dht_on() {
        return "record stored locally (DHT off)".into();
    }
    match net.dht_put(&r).await {
        Ok(()) => "record published on the DHT".into(),
        Err(e) => format!("DHT put failed ({e:#}); kept locally"),
    }
}

/// Seed a dump folder: its multi-file torrent, plus dump.json as its own single-file torrent.
pub(crate) async fn seed_dump(net: &Net, dir: &Path, seeded: &mut Option<String>) -> Result<()> {
    let d: Dump = read_json(&dir.join("dump.json"))?.ok_or_else(|| anyhow!("no dump.json"))?;
    if seeded.as_deref() == Some(d.torrent.as_str()) {
        return Ok(());
    }
    if let Some(old) = seeded.take() {
        net.unseed(&old).await;
    }
    net.seed_torrent(std::fs::read(dir.join("dump.torrent"))?, dir).await?;
    let sha = put_blob(&std::fs::read(dir.join("dump.json"))?)?;
    net.seed(&sha).await?;
    *seeded = Some(d.torrent);
    Ok(())
}
