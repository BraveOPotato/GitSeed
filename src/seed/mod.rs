//! Hosting: which projects and refs to seed, quotas, gc, health and adoption.
pub mod config;
pub mod gc;
pub mod limits;
pub mod select;
pub mod sync;
pub use config::*;
pub use gc::*;
pub use limits::*;
pub use select::*;
pub use sync::*;
use crate::prelude::*;

pub fn ensure_followed(a: &Address) -> Result<()> {
    SeedConfig::update(|c| {
        if c.rule_for(a).is_none() {
            c.follow.push(Follow { address: a.to_string(), auto: false, rule: None });
        }
        Ok(())
    })
}

pub fn block(a: &Address, on: bool) -> Result<()> {
    let list = home().join("blocked.txt");
    with_lock(&list, || {
        let mut b = blocked();
        if on {
            b.insert(a.to_string());
        } else {
            b.remove(&a.to_string());
        }
        write_atomic(&list, (b.into_iter().collect::<Vec<_>>().join("\n") + "\n").as_bytes())
    })?;
    if on {
        SeedConfig::update(|c| {
            c.follow.retain(|f| f.address != a.to_string());
            Ok(())
        })?;
        // forget it entirely: pin, cache repo and catalog entry (gc then deletes its data)
        let _ = std::fs::remove_file(pin_path(a));
        let _ = std::fs::remove_dir_all(cache_dir(a));
        Catalog::update(|c| {
            c.entries.remove(&a.to_string());
            Ok(())
        })?;
    }
    Ok(())
}

pub fn add_follow(a: &Address, rule: Option<Rule>) -> Result<()> {
    anyhow::ensure!(!blocked().contains(&a.to_string()), "{a} is blocked on this machine — run `gitseed unblock {a}` first if you really want to host it");
    SeedConfig::update(|c| {
        match c.follow.iter_mut().find(|f| f.address == a.to_string()) {
            Some(f) => f.rule = rule,
            None => c.follow.push(Follow { address: a.to_string(), auto: false, rule }),
        }
        Ok(())
    })
}

pub fn remove_follow(a: &Address) -> Result<()> {
    SeedConfig::update(|c| {
        let before = c.follow.len();
        c.follow.retain(|f| f.address != a.to_string());
        ensure!(c.follow.len() < before, "not following {a}");
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_rules() {
        let mut m = Manifest::default();
        for r in ["refs/heads/main", "refs/heads/dev", "refs/tags/v1.9", "refs/tags/v1.10", "refs/tags/v2.0", "refs/tags/v2.1"] {
            m.refs.insert(r.into(), RefEntry { sha: "a".repeat(40), segs: vec![] });
        }
        let s = |refs: &[&str], tags: &str| select(&m, &Rule { refs: refs.iter().map(|s| s.to_string()).collect(), tags: tags.into(), assets: false });
        assert_eq!(s(&["main"], "none"), vec!["refs/heads/main"]);
        assert_eq!(s(&[], "latest:2"), vec!["refs/tags/v2.1", "refs/tags/v2.0"]);
        assert_eq!(s(&[], "v1.*"), vec!["refs/tags/v1.9", "refs/tags/v1.10"]);
        assert_eq!(s(&["*"], "none").len(), 2);
        assert_eq!(parse_size("1.5GiB").unwrap(), 1610612736);
    }

    #[test]
    fn upload_schedule() {
        let s = "01:00-07:00 full; else 25%";
        assert_eq!(upload_limit(s, Some(1000), 120, false), Some(1000));
        assert_eq!(upload_limit(s, Some(1000), 600, false), Some(250));
        assert_eq!(upload_limit(s, None, 120, false), None);
        assert_eq!(upload_limit("22:00-02:00 off", Some(800), 30, false), Some(1), "window across midnight");
        assert_eq!(upload_limit("22:00-02:00 off", Some(800), 600, false), Some(800));
        assert_eq!(upload_limit("", None, 0, true), Some(1), "monthly cap");
    }
}
