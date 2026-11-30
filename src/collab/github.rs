//! Migration: GitHub issues and pull requests onto the collaboration branch.
use super::*;
use crate::prelude::*;
use crate::net::{Net};

/// GitHub API JSON (issues incl. pull requests, and all comments) -> branch files.
pub fn github_files(issues: &[serde_json::Value], comments: &[serde_json::Value]) -> Vec<(String, Vec<u8>)> {
    let s = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut out = vec![];
    for i in issues {
        let Some(n) = i["number"].as_u64() else { continue };
        let pr = i.get("pull_request").is_some_and(|p| !p.is_null());
        let text = format!(
            "title: {}\nkind: {}\nauthor: github:{}\ncreated: {}\nstate: {}\nsource: {}\n\n{}\n",
            s(i, "title").replace('\n', " "),
            if pr { "pull request" } else { "issue" },
            i["user"]["login"].as_str().unwrap_or("ghost"),
            s(i, "created_at"),
            s(i, "state"),
            s(i, "html_url"),
            s(i, "body")
        );
        out.push((format!("issues/gh{n}/issue.md"), text.into_bytes()));
    }
    for c in comments {
        let Some(n) = c["issue_url"].as_str().and_then(|u| u.rsplit('/').next()).and_then(|n| n.parse::<u64>().ok()) else { continue };
        let name = format!("{}-{}", s(c, "created_at").replace([':', '-'], ""), c["id"].as_u64().unwrap_or(0));
        out.push((format!("issues/gh{n}/{name}.md"), format!("author: github:{}\ndate: {}\n\n{}\n", c["user"]["login"].as_str().unwrap_or("ghost"), s(c, "created_at"), s(c, "body")).into_bytes()));
    }
    out
}

pub fn import_github(net: &Net, repo: &Path, slug: &str) -> Result<usize> {
    ensure!(slug.split('/').count() == 2 && slug.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)), "expected owner/repo");
    let agent = net.agent(30);
    let token = std::env::var("GITHUB_TOKEN").ok();
    let get_all = |what: &str| -> Result<Vec<serde_json::Value>> {
        let mut all = vec![];
        for page in 1..=100 {
            let mut req = agent.get(&format!("https://api.github.com/repos/{slug}/{what}per_page=100&page={page}")).header("accept", "application/vnd.github+json").header("user-agent", "gitseed");
            if let Some(t) = &token {
                req = req.header("authorization", &format!("Bearer {t}"));
            }
            let mut r = req.call().with_context(|| format!("GitHub API {what} (set GITHUB_TOKEN if rate limited)"))?;
            let v: Vec<serde_json::Value> = serde_json::from_slice(&r.body_mut().with_config().limit(32 << 20).read_to_vec()?)?;
            let done = v.len() < 100;
            all.extend(v);
            if done {
                break;
            }
        }
        Ok(all)
    };
    let issues = get_all("issues?state=all&")?;
    let comments = get_all("issues/comments?")?;
    let files = github_files(&issues, &comments);
    ensure!(!files.is_empty(), "{slug} has no issues or pull requests");
    commit_files(repo, &files, &format!("import {} issues/pull requests from github.com/{slug}", issues.len()))?;
    hint(repo);
    Ok(issues.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn github_conversion() {
        let issues: Vec<serde_json::Value> = serde_json::from_str(r#"[{"number":7,"title":"crash","user":{"login":"amy"},"created_at":"2024-01-01T00:00:00Z","state":"closed","html_url":"u","body":"it broke"},
            {"number":8,"title":"fix","user":{"login":"bo"},"created_at":"x","state":"open","html_url":"u","body":null,"pull_request":{"url":"p"}}]"#).unwrap();
        let comments: Vec<serde_json::Value> = serde_json::from_str(r#"[{"id":5,"issue_url":"https://api.github.com/repos/a/b/issues/7","user":{"login":"cy"},"created_at":"2024-01-02T00:00:00Z","body":"same"}]"#).unwrap();
        let f = github_files(&issues, &comments);
        assert_eq!(f.len(), 3);
        let t = String::from_utf8(f[1].1.clone()).unwrap();
        assert!(t.contains("kind: pull request") && t.contains("author: github:bo"));
        assert_eq!(f[2].0, "issues/gh7/20240102T000000Z-5.md");
        assert_eq!(header(&String::from_utf8(f[0].1.clone()).unwrap(), "state").as_deref(), Some("closed"));
    }
}
