//! The repository being published: `.gitseed` and its location.
use crate::prelude::*;
use crate::git;
use std::io::IsTerminal;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct RepoConfig {
    pub name: String,
    pub key: String,
    /// Set this when you are a maintainer but not the root key holder.
    pub address: Option<String>,
    pub include: Vec<String>,
    pub description: String,
    pub license: String,
    pub topics: Vec<String>,
    pub webseeds: Vec<String>,
    // ---- policy (applied on publish when you hold the root key) ----
    pub require_signed: String,
    pub git_signers: Vec<String>,
    /// Refs exempt from require_signed (legacy unsigned tags).
    pub unsigned_ok: Vec<String>,
    pub proofs: Vec<String>,
    pub maintainers: Vec<Maintainer>,
    /// Release files count as attested only with this many maintainer attestations (`gitseed attest`).
    pub release_threshold: u32,
}

impl Default for RepoConfig {
    fn default() -> Self {
        RepoConfig {
            name: String::new(),
            key: "default".into(),
            address: None,
            include: vec!["refs/heads/*".into(), "refs/tags/*".into()],
            description: String::new(),
            license: String::new(),
            topics: vec![],
            webseeds: vec![],
            require_signed: "none".into(),
            git_signers: vec![],
            unsigned_ok: vec![],
            proofs: vec![],
            maintainers: vec![],
            release_threshold: 0,
        }
    }
}

pub fn repo_root(dir: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(git::git(dir, &["rev-parse", "--show-toplevel"])?.trim()))
}

pub fn load_repo_config(repo: &Path) -> Result<RepoConfig> {
    let p = repo.join(".gitseed");
    if !p.exists() {
        // a clone of a gitseed project: publishing goes to that project (as a co-maintainer)
        if let Ok(a) = git::git(repo, &["config", "gitseed.address"]).map_err(anyhow::Error::from).and_then(|s| Address::parse(s.trim())) {
            return Ok(RepoConfig { name: a.name.clone(), address: Some(a.to_string()), ..Default::default() });
        }
    }
    let s = std::fs::read_to_string(&p).with_context(|| format!("{} not found — run `gitseed init` first (or `gitseed init --address <addr>` to join a project)", p.display()))?;
    let c: RepoConfig = toml::from_str(&s).with_context(|| format!("parsing {}", p.display()))?;
    valid_name(&c.name)?;
    Ok(c)
}

pub fn confirm(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{question} ");
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).is_ok() && matches!(s.trim(), "y" | "Y" | "yes")
}

pub fn addr_or_cwd(a: Option<&str>) -> Result<Address> {
    match a {
        Some(a) => Address::parse(a),
        None => {
            let here = std::env::current_dir()?;
            if let Ok(s) = git::git(&here, &["config", "gitseed.address"]) {
                return Address::parse(s.trim());
            }
            let root = repo_root(&here)?;
            let cfg = load_repo_config(&root)?;
            match cfg.address {
                Some(a) => Address::parse(&a),
                None => Ok(Address { root: pk_hex(&load_key(&cfg.key)?), name: cfg.name }),
            }
        }
    }
}
