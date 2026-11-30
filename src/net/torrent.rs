//! Deterministic torrents: anyone holding a file recreates the same infohash.
use crate::prelude::*;

/// Piece length for a blob: deterministic function of size (anyone holding the blob can recreate the same infohash).
pub fn piece_len(size: u64) -> u64 {
    let mut pl = 16 * 1024;
    while size.div_ceil(pl) > 1500 && pl < 16 * 1024 * 1024 {
        pl *= 2;
    }
    pl
}

/// Single-file BitTorrent v1 metainfo named after the sha256. Returns (infohash hex, .torrent bytes).
pub fn torrent_for(path: &Path, sha: &str) -> Result<(String, Vec<u8>)> {
    use std::io::Read;
    let size = std::fs::metadata(path)?.len();
    let pl = piece_len(size);
    let mut f = std::fs::File::open(path)?;
    let mut pieces = Vec::new();
    let mut buf = vec![0u8; pl as usize];
    loop {
        let mut n = 0;
        while n < buf.len() {
            let r = f.read(&mut buf[n..])?;
            if r == 0 {
                break;
            }
            n += r;
        }
        if n == 0 {
            break;
        }
        pieces.extend_from_slice(&sha1_smol::Sha1::from(&buf[..n]).digest().bytes());
        if n < buf.len() {
            break;
        }
    }
    let mut info = format!("d6:lengthi{size}e4:name{}:{sha}12:piece lengthi{pl}e6:pieces{}:", sha.len(), pieces.len()).into_bytes();
    info.extend_from_slice(&pieces);
    info.push(b'e');
    let ih = hex::encode(sha1_smol::Sha1::from(&info).digest().bytes());
    let mut t = b"d4:info".to_vec();
    t.extend_from_slice(&info);
    t.push(b'e');
    Ok((ih, t))
}

/// Deterministic multi-file v1 torrent of `files` (relative to `dir`, in this order). Used for index
/// dumps, so a plain BitTorrent client can download and seed a whole mirror folder.
pub fn torrent_for_files(dir: &Path, files: &[String], name: &str) -> Result<(String, Vec<u8>)> {
    use crate::net::bencode::Value;
    use std::io::Read;
    let mut total = 0;
    let mut list = vec![];
    for f in files {
        let len = std::fs::metadata(dir.join(f))?.len();
        total += len;
        let path = f.split('/').map(Value::str).collect();
        list.push(Value::dict(&[("length", Value::Int(len as i64)), ("path", Value::List(path))]));
    }
    let pl = piece_len(total) as usize;
    let (mut pieces, mut buf) = (vec![], Vec::with_capacity(pl));
    let mut chunk = vec![0u8; 1 << 16];
    for f in files {
        let mut fh = std::fs::File::open(dir.join(f))?;
        loop {
            let n = fh.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            let mut rest = &chunk[..n];
            while !rest.is_empty() {
                let take = (pl - buf.len()).min(rest.len());
                buf.extend_from_slice(&rest[..take]);
                rest = &rest[take..];
                if buf.len() == pl {
                    pieces.extend_from_slice(&sha1_smol::Sha1::from(&buf).digest().bytes());
                    buf.clear();
                }
            }
        }
    }
    if !buf.is_empty() {
        pieces.extend_from_slice(&sha1_smol::Sha1::from(&buf).digest().bytes());
    }
    let info = crate::net::bencode::encode(&Value::dict(&[("files", Value::List(list)), ("name", Value::str(name)), ("piece length", Value::Int(pl as i64)), ("pieces", Value::Bytes(pieces))]));
    let ih = hex::encode(sha1_smol::Sha1::from(&info).digest().bytes());
    let mut t = b"d4:info".to_vec();
    t.extend_from_slice(&info);
    t.push(b'e');
    Ok((ih, t))
}

pub fn blob_meta(path: &Path) -> Result<Blob> {
    let sha = sha256_file(path)?;
    let (ih, _) = torrent_for(path, &sha)?;
    Ok(Blob { sha256: sha, size: std::fs::metadata(path)?.len(), ih })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_roundtrip_and_tamper() {
        let k = new_key();
        let r = Record::new(&k, b"gitseed:demo", &Pointer { d: "a".repeat(64), ih: "b".repeat(40) });
        assert_eq!(r.verify().unwrap().d, "a".repeat(64));
        let mut t = r.clone();
        t.v = t.v.replace('a', "c");
        assert!(t.verify().is_err());
        let it = r.item().unwrap();
        assert_eq!(Record::from_item(&it), r);
    }
    #[test]
    fn torrent_is_deterministic() {
        let d = std::env::temp_dir().join(format!("gs-t-{}", std::process::id()));
        std::fs::write(&d, vec![7u8; 100_000]).unwrap();
        let sha = sha256_file(&d).unwrap();
        let (a, _) = torrent_for(&d, &sha).unwrap();
        let (b, _) = torrent_for(&d, &sha).unwrap();
        assert_eq!(a, b);
        std::fs::remove_file(d).unwrap();
    }
}
