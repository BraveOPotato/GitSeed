//! Scanning what is about to be published forever for keys and tokens.
use crate::prelude::*;
use crate::git;

pub(crate) const SECRET_PATTERNS: &[(&str, &str)] = &[
    ("AWS access key", r"AKIA[0-9A-Z]{16}"),
    ("private key", r"-----BEGIN ([A-Z]+ )?PRIVATE KEY-----"),
    ("GitHub token", r"gh[pousr]_[A-Za-z0-9]{36}"),
    ("Slack token", r"xox[baprs]-[A-Za-z0-9-]{10,}"),
    ("Stripe live key", r"sk_live_[A-Za-z0-9]{20,}"),
    ("Google API key", r"AIza[0-9A-Za-z_\-]{35}"),
    ("hard-coded secret", r#"(?i)(api[_-]?key|secret|passw(or)?d|token)\s*[:=]\s*['"][^'"\s]{12,}['"]"#),
];

/// Scan lines added in `new` but not reachable from `old`. Uses gitleaks if installed.
pub fn secret_scan(repo: &Path, new: &[String], old: &[String]) -> Result<Vec<String>> {
    let old: Vec<&String> = old.iter().filter(|s| git::has_object(repo, s)).collect();
    let mut range: Vec<String> = new.to_vec();
    if !old.is_empty() {
        range.push("--not".into());
        range.extend(old.iter().map(|s| s.to_string()));
    }
    if std::process::Command::new("gitleaks").arg("version").output().is_ok() {
        let o = std::process::Command::new("gitleaks")
            .args(["git", "--no-banner", "--redact", "-v", "--log-opts", &range.join(" ")])
            .arg(repo)
            .output()?;
        return Ok(if o.status.success() { vec![] } else { vec![String::from_utf8_lossy(&o.stdout).chars().take(4000).collect()] });
    }
    let mut args = vec!["log", "-p", "--no-color", "--format=commit %h"];
    args.extend(range.iter().map(|s| s.as_str()));
    let log = git::git(repo, &args)?;
    let res: Vec<(&str, regex::Regex)> = SECRET_PATTERNS.iter().map(|(n, p)| (*n, regex::Regex::new(p).unwrap())).collect();
    let (mut commit, mut file, mut hits) = (String::new(), String::new(), vec![]);
    for line in log.lines() {
        if let Some(c) = line.strip_prefix("commit ") {
            commit = c.to_string();
        } else if let Some(f) = line.strip_prefix("+++ b/") {
            file = f.to_string();
        } else if line.starts_with('+') && !line.starts_with("+++") {
            for (n, re) in &res {
                if re.is_match(line) {
                    hits.push(format!("{n} in {file} (commit {commit})"));
                }
            }
        }
    }
    hits.dedup();
    Ok(hits)
}
