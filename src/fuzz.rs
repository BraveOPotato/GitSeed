//! Mutation fuzzing of every parser that reads hostile bytes (PLAN Phase 4): manifests, policies,
//! records, mirror indexes, dumps, attestations, bencode/KRPC, git bundle headers, DNS answers,
//! addresses and paths. It runs in `cargo test` on stable Rust: each target starts from valid seeds
//! and gets bit flips, byte overwrites, truncations, deletions, insertions and splices. A panic is a
//! failure. Deterministic (xorshift); scale with GITSEED_FUZZ_ITERS and vary with GITSEED_FUZZ_SEED.
#![cfg(test)]
use crate::prelude::*;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

fn mutate(r: &mut Rng, seeds: &[Vec<u8>]) -> Vec<u8> {
    let mut b = seeds[r.below(seeds.len())].clone();
    for _ in 0..1 + r.below(4) {
        let n = b.len();
        match r.below(7) {
            0 if n > 0 => {
                let i = r.below(n);
                b[i] ^= 1 << r.below(8);
            }
            1 if n > 0 => {
                let i = r.below(n);
                b[i] = [b'"', b'{', b'}', b':', b'0', b'9', b'-', b'e', b'd', b'l', b'i', 0, 0xff, b'\n'][r.below(14)];
            }
            2 => b.truncate(r.below(n + 1)),
            3 if n > 0 => {
                let i = r.below(n);
                let j = (i + r.below(32)).min(n);
                b.drain(i..j);
            }
            4 => {
                let i = r.below(n + 1);
                for _ in 0..r.below(16) {
                    b.insert(i, r.next() as u8);
                }
            }
            5 if n > 1 => {
                // splice a chunk of another seed in
                let o = &seeds[r.below(seeds.len())];
                let (i, j) = (r.below(n), r.below(o.len().max(1)));
                let k = (j + r.below(64)).min(o.len());
                b.splice(i..i, o[j..k].iter().copied());
            }
            _ if n > 1 => {
                let i = r.below(n);
                let j = (i + r.below(16)).min(n);
                let chunk = b[i..j].to_vec();
                b.splice(i..i, chunk);
            }
            _ => {}
        }
    }
    b
}

fn fuzz(name: &str, seeds: Vec<Vec<u8>>, f: impl Fn(&[u8])) {
    let iters: usize = std::env::var("GITSEED_FUZZ_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = std::env::var("GITSEED_FUZZ_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15);
    let mut r = Rng(seed ^ name.len() as u64 ^ 0x5bd1_e995);
    for s in &seeds {
        f(s);
    }
    for i in 0..iters {
        let input = mutate(&mut r, &seeds);
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&input))).is_err() {
            panic!("fuzz target {name} panicked at iteration {i} on input {:?}", String::from_utf8_lossy(&input));
        }
    }
}

fn signed_docs() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (k, n) = (new_key(), new_key());
    let p = crate::model::policy::tests::policy(&k, &n, &k, 5);
    let mut m = Manifest { v: 1, root: pk_hex(&k), name: "demo".into(), policy: "c".repeat(64), signer: pk_hex(&k), seq: 9, description: "d".into(), topics: vec!["t".into()], ..Default::default() };
    m.refs.insert("refs/heads/main".into(), RefEntry { sha: "a".repeat(40), segs: vec!["b".repeat(64)] });
    m.segs.push(Seg { blob: Blob { sha256: "b".repeat(64), size: 10, ih: "e".repeat(40) }, prereqs: vec![], tips: vec!["a".repeat(40)] });
    m.assets.push(Asset { path: "x.tar".into(), tag: "v1".into(), blob: Blob { sha256: "f".repeat(64), size: 3, ih: "1".repeat(40) } });
    m.root_commits = vec!["a".repeat(40)];
    m.sign(&k);
    let rec = Record::new(&k, b"gitseed:demo", &Pointer { d: "a".repeat(64), ih: "b".repeat(40) });
    (p.to_blob(), m.to_blob(), serde_json::to_vec(&rec).unwrap())
}

#[test]
fn fuzz_signed_documents() {
    let (p, m, r) = signed_docs();
    fuzz("manifest", vec![m.clone(), p.clone()], |b| {
        if let Ok(m) = serde_json::from_slice::<Manifest>(b) {
            let _ = m.check();
            let _ = m.project_id();
            let _ = m.segs_for(&m.refs.keys().cloned().collect::<Vec<_>>());
            let _ = crate::index::release_files(&m);
        }
    });
    fuzz("policy", vec![p.clone(), m.clone()], |b| {
        if let Ok(p) = serde_json::from_slice::<Policy>(b) {
            let _ = p.check();
            let _ = p.allows_successor(&p);
            let _ = p.maintainer(&p.root, 1);
            let _ = p.requires_sig("refs/tags/v1");
        }
    });
    fuzz("record", vec![r.clone()], |b| {
        if let Ok(r) = serde_json::from_slice::<Record>(b) {
            let _ = r.verify();
            let _ = r.target();
            let _ = r.item();
        }
    });
    let idx = serde_json::to_vec(&MirrorIndex { v: 1, projects: vec![MirrorEntry { address: format!("gitseed://{}/demo", "a".repeat(64)), policy: "b".repeat(64), manifest: "c".repeat(64), history: vec![], roots_verified: Some(true) }], records: vec![serde_json::from_slice(&r).unwrap()], bootstrap: vec!["1.2.3.4:6881".into()], blocked: vec![], generated: 1 }).unwrap();
    fuzz("mirror-index", vec![idx], |b| {
        if let Ok(i) = serde_json::from_slice::<MirrorIndex>(b) {
            for e in &i.projects {
                let _ = Address::parse(&e.address);
            }
            for r in &i.records {
                let _ = r.verify();
            }
        }
    });
}

#[test]
fn fuzz_dumps_and_attestations() {
    let k = new_key();
    let mut d = Dump { v: 1, key: pk_hex(&k), seq: 1, torrent: "a".repeat(40), files: Default::default(), sig: String::new() };
    d.files.insert("blobs/x".into(), DumpFile { sha256: "b".repeat(64), size: 1 });
    d.files.insert("p/a.html".into(), DumpFile { sha256: "c".repeat(64), size: 2 });
    d.sign(&k);
    let mut a = Attestation { v: 1, project: "gitseed://x/y".into(), tag: "v1".into(), file: "f".into(), sha256: "a".repeat(64), builder: pk_hex(&k), seq: 1, build: "b".into(), sig: String::new() };
    a.sign(&k);
    fuzz("dump", vec![d.to_blob()], |b| {
        if let Ok(d) = serde_json::from_slice::<Dump>(b) {
            let _ = d.check();
            for p in d.files.keys() {
                let _ = safe_path(p);
            }
        }
    });
    fuzz("attestation", vec![a.to_blob()], |b| {
        if let Ok(a) = serde_json::from_slice::<Attestation>(b) {
            let _ = a.verify_sig();
        }
    });
}

#[test]
fn fuzz_bencode_and_krpc() {
    let q = crate::index::crawl::sample_query(b"ab", &[1; 20], &[2; 20]);
    let r = b"d1:rd2:id20:aaaaaaaaaaaaaaaaaaaa5:nodes26:bbbbbbbbbbbbbbbbbbbbcccccc7:samples20:dddddddddddddddddddd3:numi1ee1:t2:ab1:y1:re".to_vec();
    let t = b"d4:infod6:lengthi5e4:name3:abc12:piece lengthi16384e6:pieces20:eeeeeeeeeeeeeeeeeeeeee".to_vec();
    fuzz("bencode", vec![q, r, t, b"li1ei-2e3:abcle0:e".to_vec()], |b| {
        if let Ok(v) = crate::net::bencode::decode(b) {
            assert_eq!(crate::net::bencode::decode(&crate::net::bencode::encode(&v)).as_ref().ok(), Some(&v), "re-encoding changed the value");
        }
        let _ = crate::index::crawl::parse_reply(b);
    });
}

#[test]
fn fuzz_bundle_header_and_dns() {
    let dir = std::env::temp_dir().join(format!("gs-fuzz-{}", std::process::id()));
    let f = dir.with_extension("bundle");
    let bundle = format!("# v2 git bundle\n-{} prereq\n{} refs/heads/main\n@object-format=sha1\n\nPACK....", "a".repeat(40), "b".repeat(40)).into_bytes();
    let v3 = format!("# v3 git bundle\n@filter=blob:none\n{} refs/tags/v1\n\n", "c".repeat(40)).into_bytes();
    fuzz("bundle-header", vec![bundle, v3], |b| {
        std::fs::write(&f, b).unwrap();
        let _ = crate::git::bundle_header(&f);
    });
    let _ = std::fs::remove_file(&f);
    let mut dns = vec![0, 7, 0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0];
    dns.extend_from_slice(b"\x08_gitseed\x01x\x03org\x00\x00\x10\x00\x01\xc0\x0c\x00\x10\x00\x01\x00\x00\x00\x3c\x00\x06\x05hello");
    fuzz("dns", vec![dns], |b| {
        let _ = crate::trust::parse_txt_answer(b, 7);
    });
}

#[test]
fn fuzz_names_and_paths() {
    let seeds = vec![format!("gitseed://{}/demo", "a".repeat(64)).into_bytes(), b"refs/heads/feat/x".to_vec(), b"blobs/abc".to_vec(), b"https://example.org/.well-known/gitseed".to_vec(), b"dns:example.org".to_vec()];
    fuzz("names", seeds, |b| {
        let s = String::from_utf8_lossy(b);
        let _ = Address::parse(&s);
        let _ = ref_ok(&s);
        let _ = safe_path(&s);
        let _ = proof_url_ok(&s);
        let _ = crate::git::glob(&s, "refs/heads/main");
        let _ = fpr(&s);
    });
}
