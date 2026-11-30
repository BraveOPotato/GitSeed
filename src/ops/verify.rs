//! `verify` and `verify-file`.
use super::*;
use crate::prelude::*;
use crate::trust;
use crate::git::{SigStatus};
use crate::net::{Net};
use crate::trust::{Identity, Resolved, Verdict};

/// Verification outcome. Exit codes: 0 ok, 2 failed, 3 authorship unproven (unknown key).
#[derive(PartialEq, Debug, Clone, Copy)]
pub enum Outcome {
    Ok,
    Failed,
    Unproven,
}

impl Outcome {
    pub fn code(&self) -> i32 {
        match self {
            Outcome::Ok => 0,
            Outcome::Failed => 2,
            Outcome::Unproven => 3,
        }
    }
}

pub(crate) fn outcome(r: &Resolved, failed: bool) -> Outcome {
    if failed || !r.failures.is_empty() {
        Outcome::Failed
    } else if r.identity == Identity::Unknown {
        Outcome::Unproven
    } else {
        Outcome::Ok
    }
}

/// Resolve + fetch + full per-ref verdicts.
pub async fn verify(net: &Net, addr: &Address, want: &[String], json: bool) -> Result<Outcome> {
    let r = trust::resolve(net, addr).await?;
    let mut reports = vec![];
    if let Some(m) = &r.manifest {
        let refs = expand_refs(m, want)?;
        let (cache, _) = sync_cache(net, &r, &refs).await?;
        reports = trust::ref_reports(&cache, &r, &BTreeMap::new());
        reports.retain(|x| refs.contains(&x.name));
    }
    let out = outcome(&r, reports.iter().any(|x| matches!(x.verdict, Verdict::Fail(_))));
    if json {
        let sig = |s: &SigStatus| match s {
            SigStatus::Good(w) => serde_json::json!({"status": "good", "signer": w}),
            SigStatus::Unsigned => serde_json::json!({"status": "unsigned"}),
            SigStatus::Bad(e) => serde_json::json!({"status": "bad", "reason": e}),
        };
        let reason = |v: &Verdict| match v {
            Verdict::Fail(w) | Verdict::Unverified(w) => w.clone(),
            _ => String::new(),
        };
        let m = r.manifest.as_ref();
        let v = serde_json::json!({
            "address": addr.to_string(),
            "result": match out { Outcome::Ok => "ok", Outcome::Failed => "failed", Outcome::Unproven => "unproven" },
            "identity": r.identity.word(),
            "proven_by": match &r.identity { Identity::Verified(d) => d.clone(), _ => vec![] },
            "root": r.policy.root, "require_signed": r.policy.require_signed,
            "snapshot": r.manifest_sha, "signed_by": m.map(|m| m.signer.clone()),
            "failures": r.failures.iter().map(ToString::to_string).collect::<Vec<_>>(), "warnings": r.warnings,
            "refs": reports.iter().map(|x| serde_json::json!({"ref": x.name, "sha": x.sha, "date": x.date, "verdict": x.verdict.word(), "reason": reason(&x.verdict), "signature": sig(&x.sig), "note": x.note.to_string()})).collect::<Vec<_>>(),
            "release_files": m.map(|m| m.assets.iter().map(|a| serde_json::json!({"tag": a.tag, "file": a.path, "sha256": a.blob.sha256, "size": a.blob.size})).collect::<Vec<_>>()).unwrap_or_default(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        print_view(&r, &reports);
        println!(
            "\n{}",
            match out {
                Outcome::Ok if !r.warnings.is_empty() => "RESULT: OK — but read the ⚠ lines above",
                Outcome::Ok => "RESULT: OK",
                Outcome::Failed => "RESULT: FAILED — do not use this code",
                Outcome::Unproven => "RESULT: UNPROVEN — signatures check out, but nothing proves who this key belongs to",
            }
        );
    }
    Ok(out)
}

/// How the release's signed tag covers a downloaded file.
#[derive(Debug, PartialEq)]
pub enum TagCover {
    /// The signed tag lists the file's hash; `signer` signed the tag.
    Listed { signer: String },
    /// The tag itself failed verification.
    Failed(String),
    /// Only the snapshot signer vouches for the file.
    NotListed,
}

#[derive(Debug, PartialEq)]
pub struct ReleaseMatch {
    pub tag: String,
    pub path: String,
    pub snapshot_signer: String,
    pub snapshot_date: String,
    pub cover: TagCover,
    /// Maintainers who attested this exact file.
    pub attesters: Vec<String>,
    /// How many attestations the policy requires (0: no attestation policy and none published).
    pub required: usize,
}

#[derive(Debug, PartialEq)]
pub enum FileVerdict {
    Matches(ReleaseMatch),
    ProjectFailed(String),
    NotAReleaseFile,
}

/// What `verify-file` found. `report()` is what the CLI prints.
#[derive(Debug)]
pub struct FileCheck {
    pub address: Address,
    pub file: PathBuf,
    pub sha256: String,
    pub identity: String,
    pub verdict: FileVerdict,
    pub outcome: Outcome,
}

/// Is this local file a release file of the project?
pub async fn verify_file(net: &Net, addr: &Address, file: &Path) -> Result<FileCheck> {
    let r = trust::resolve(net, addr).await?;
    let sha = sha256_file(file)?;
    let m = r.manifest.as_ref().ok_or_else(|| anyhow!("no snapshot"))?;
    let (verdict, outcome) = match m.assets.iter().find(|a| a.blob.sha256 == sha) {
        None => (FileVerdict::NotAReleaseFile, Outcome::Failed),
        Some(_) if !r.failures.is_empty() => (FileVerdict::ProjectFailed(r.failure_text("; ")), Outcome::Failed),
        Some(a) => {
            let tref = format!("refs/tags/{}", a.tag);
            let mut cover = TagCover::NotListed;
            if m.refs.contains_key(&tref) {
                let (cache, _) = sync_cache(net, &r, &[tref.clone()]).await?;
                if let Some(x) = trust::ref_reports(&cache, &r, &BTreeMap::new()).into_iter().find(|x| x.name == tref) {
                    cover = match (&x.verdict, x.tag_files.contains(&sha)) {
                        (Verdict::Fail(why), _) => TagCover::Failed(why.clone()),
                        (Verdict::Verified | Verdict::Signed, true) => TagCover::Listed { signer: match &x.sig { SigStatus::Good(w) => w.clone(), _ => String::new() } },
                        _ => TagCover::NotListed,
                    };
                }
            }
            crate::trust::fetch_attestations(net, m, &a.tag).await;
            let outcome = if matches!(cover, TagCover::Failed(_)) { Outcome::Failed } else { outcome(&r, false) };
            let attesters = crate::trust::attesters(&r, m, &a.tag, &a.path, &sha);
            let required = if r.policy.release_threshold > 1 || !attesters.is_empty() { r.policy.release_threshold.max(1) as usize } else { 0 };
            let rm = ReleaseMatch {
                tag: a.tag.clone(),
                path: a.path.clone(),
                snapshot_signer: r.signer_label(&m.signer),
                snapshot_date: fmt_time(m.seq),
                attesters,
                required,
                cover,
            };
            (FileVerdict::Matches(rm), outcome)
        }
    };
    Ok(FileCheck { address: addr.clone(), file: file.to_path_buf(), sha256: sha, identity: identity_line(&r), verdict, outcome })
}

impl FileCheck {
    pub fn report(&self) -> String {
        use std::fmt::Write;
        let mut o = format!("{}  sha256 {}\nauthor: {}\n", self.file.display(), self.sha256, self.identity);
        match &self.verdict {
            FileVerdict::NotAReleaseFile => {
                let _ = writeln!(o, "✖ NOT a release file of {} — do not trust this download", self.address);
            }
            FileVerdict::ProjectFailed(why) => {
                let _ = writeln!(o, "✖ the project failed verification: {why}");
            }
            FileVerdict::Matches(m) => {
                let _ = writeln!(o, "✔ MATCHES {} of release {} (snapshot signed by {} on {})", m.path, m.tag, m.snapshot_signer, m.snapshot_date);
                match &m.cover {
                    TagCover::Failed(why) => {
                        let _ = writeln!(o, "✖ release {} FAILED verification: {why}", m.tag);
                        return o;
                    }
                    TagCover::Listed { signer } => {
                        let _ = writeln!(o, "✔ the signed tag {} lists this file ({signer})", m.tag);
                    }
                    TagCover::NotListed => {
                        let _ = writeln!(o, "⚠ the release's signed tag does not list this file: only the snapshot signer ({}) vouches for it", m.snapshot_signer);
                    }
                }
                if m.required > 0 {
                    let _ = writeln!(o, "{} reproduced and attested by {} of {} required maintainer(s): {}", if m.attesters.len() >= m.required { "✔" } else { "⚠" }, m.attesters.len(), m.required, m.attesters.join(", "));
                }
            }
        }
        if self.outcome == Outcome::Unproven {
            let _ = writeln!(o, "⚠ the publisher's identity is UNPROVEN — the file is what this key published, but nothing proves who the key belongs to");
        }
        o
    }
}
