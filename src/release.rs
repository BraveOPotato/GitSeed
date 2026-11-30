//! The gitseed binary's own supply chain (PLAN §6): builders attest reproduced release files;
//! `self-update` installs a release only with `release_threshold` attestations, after asking.
use crate::prelude::*;
use crate::{trust, ops};
use crate::net::{Net};

/// Name of the release binary for this platform, e.g. gitseed-x86_64-linux.
pub fn platform_file() -> String {
    format!("gitseed-{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// Sign attestations for `files` of release `tag`; written next to each file as <file>.<fpr>.attest.
pub fn attest(addr: &Address, tag: &str, files: &[PathBuf], key_name: &str) -> Result<Vec<PathBuf>> {
    let key = load_key(key_name)?;
    let build = std::env::var("GITSEED_BUILD_INFO").unwrap_or_else(|_| {
        let rustc = std::process::Command::new("rustc").arg("-V").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        let commit = crate::git::git(Path::new("."), &["rev-parse", "HEAD"]).map(|s| s.trim().to_string()).unwrap_or_default();
        format!("{rustc}; source {commit}; scripts/build-release.sh")
    });
    let mut out = vec![];
    for f in files {
        let name = f.file_name().and_then(|n| n.to_str()).ok_or_else(|| anyhow!("bad file name {}", f.display()))?.to_string();
        let mut a = Attestation { v: 1, project: addr.to_string(), tag: tag.into(), file: name.clone(), sha256: sha256_file(f)?, builder: pk_hex(&key), seq: now_us(), build: build.clone(), sig: String::new() };
        a.sign(&key);
        let p = f.with_file_name(format!("{name}.{}.attest", &a.builder[..8]));
        std::fs::write(&p, a.to_blob())?;
        out.push(p);
    }
    Ok(out)
}

pub async fn self_update(net: &Net, from: Option<String>, yes: bool) -> Result<()> {
    let addr = Address::parse(&from.or_else(|| net.cfg.self_update.clone()).ok_or_else(|| anyhow!("which project publishes gitseed? pass --from gitseed://<key>/gitseed (remembered as `self_update` in config.toml)"))?)?;
    let r = trust::resolve(net, &addr).await?;
    ensure!(r.failures.is_empty(), "the gitseed project failed verification:\n  {}", r.failure_text("\n  "));
    if r.identity == trust::Identity::Unknown {
        bail!("{} is an UNKNOWN key ({}). Review it first with `gitseed verify {addr}` and trust it with `gitseed clone {addr}`.", addr, fpr(&r.policy.root));
    }
    let m = r.manifest.clone().ok_or_else(|| anyhow!("no snapshot"))?;
    let want = platform_file();
    let mut tags: Vec<&String> = m.assets.iter().filter(|a| a.path == want).map(|a| &a.tag).collect();
    tags.sort_by(|a, b| version_cmp(b, a));
    let tag = tags.first().ok_or_else(|| anyhow!("no release ships {want}"))?.to_string();
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    if version_cmp(&tag, &current) != std::cmp::Ordering::Greater {
        println!("up to date: running {current}, newest release is {tag}");
        return Ok(());
    }
    let asset = m.assets.iter().find(|a| a.tag == tag && a.path == want).unwrap().clone();
    trust::fetch_attestations(net, &m, &tag).await;
    let who = trust::attesters(&r, &m, &tag, &want, &asset.blob.sha256);
    let need = r.policy.release_threshold.max(1) as usize;
    println!("gitseed {tag} for this platform: {want}  sha256 {}", asset.blob.sha256);
    println!("project: {}", ops::identity_line(&r));
    println!("attested by {} of the {need} required maintainer(s): {}", who.len(), if who.is_empty() { "nobody".into() } else { who.join(", ") });
    let tref = format!("refs/tags/{tag}");
    let mut tag_ok = false;
    if m.refs.contains_key(&tref) {
        let (cache, _) = ops::sync_cache(net, &r, &[tref.clone()]).await?;
        if let Some(x) = trust::ref_reports(&cache, &r, &Default::default()).into_iter().find(|x| x.name == tref) {
            tag_ok = matches!(x.verdict, trust::Verdict::Verified | trust::Verdict::Signed) && x.tag_files.contains(&asset.blob.sha256);
            println!("release tag {tag}: {}", if tag_ok { "signed, and it lists this file" } else { "does not vouch for this file (unsigned, or the file is not listed)" });
        }
    }
    ensure!(who.len() >= need, "refusing: only {} of {need} required attestations — wait for more builders to reproduce {tag}", who.len());
    if !yes && !ops::confirm(&format!("Replace {} with {tag}? [y/N]", std::env::current_exe()?.display())) {
        bail!("not updated (pass --yes to confirm non-interactively)");
    }
    net.fetch(&asset.blob, &m.webseeds).await?;
    let exe = std::env::current_exe()?;
    let tmp = exe.with_file_name(".gitseed-update.tmp");
    std::fs::copy(blob_path(&asset.blob.sha256), &tmp)?;
    ensure!(sha256_file(&tmp)? == asset.blob.sha256, "downloaded binary does not match");
    #[cfg(unix)]
    std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    std::fs::rename(&tmp, &exe)?;
    println!("updated {} to {tag}{}", exe.display(), if tag_ok { "" } else { " (attested, but the tag itself does not vouch for the file)" });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn attestation_signature() {
        let k = new_key();
        let mut a = Attestation { v: 1, project: "gitseed://x/gitseed".into(), tag: "v1".into(), file: "f".into(), sha256: "a".repeat(64), builder: pk_hex(&k), seq: 1, build: String::new(), sig: String::new() };
        a.sign(&k);
        a.verify_sig().unwrap();
        a.sha256 = "b".repeat(64);
        assert!(a.verify_sig().is_err());
    }
}
