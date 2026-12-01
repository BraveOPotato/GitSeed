//! `seed.toml`: follows, rules, quarantine and limits.
use crate::prelude::*;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Rule {
    /// Branch/tag patterns to keep, e.g. ["main", "release/*"]. "*" = all branches.
    pub refs: Vec<String>,
    /// "all" | "none" | "latest:N" | a glob like "v2.*"
    pub tags: String,
    /// Also keep release files (assets).
    pub assets: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Rule { refs: vec!["*".into()], tags: "all".into(), assets: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Follow {
    pub address: String,
    /// Chosen automatically (`seed adopt`), not by you: subject to quarantine, not pinned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    #[serde(flatten)]
    pub rule: Option<Rule>,
}

/// `[[rule]]` in seed.toml: follow by publisher or by project instead of by address.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MatchRule {
    /// "publisher:<key prefix>" or "project:<project id prefix>" (at least 8 hex characters), or
    /// "host:<url>": every project another gitseed host lists (its `/index.json`).
    #[serde(rename = "match")]
    pub pattern: String,
    #[serde(default)]
    pub refs: Option<Vec<String>>,
    #[serde(default)]
    pub tags: Option<String>,
    #[serde(default)]
    pub assets: Option<bool>,
    /// For project rules: false (only the publisher you trust), true (every fork), or "top:N".
    #[serde(default)]
    pub forks: Option<toml::Value>,
    #[serde(default)]
    pub max_repo: Option<String>,
    /// Keep the survival floor even when evicting to fit the quota.
    #[serde(default)]
    pub pin: bool,
}

/// One project this host seeds, with how it came to be followed.
#[derive(Clone, Debug)]
pub struct Followed {
    pub addr: Address,
    pub rule: Rule,
    /// From a rule or `adopt`, not named by you: quarantined until approved, not pinned unless the rule says so.
    pub auto: bool,
    pub pin: bool,
    pub max_repo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct SeedConfig {
    /// Stop fetching when the store would exceed this, e.g. "400GiB".
    pub disk_quota: String,
    /// Refuse any single project larger than this.
    pub max_repo: String,
    /// How often to check for updates and republish DHT records.
    pub interval_minutes: u64,
    /// HTTP mirror + local web UI. Use "0.0.0.0:7878" to also be a public webseed.
    pub listen: String,
    /// Always leave this much of the disk free, whatever the quota says.
    pub disk_reserve: String,
    /// "quarantine" (default): projects followed by a rule or `adopt` from a publisher you have not
    /// approved keep only their signed documents until `gitseed seed approve <key>`. Or "accept".
    pub new_publishers: String,
    /// Publisher keys approved for automatic following.
    pub approved: Vec<String>,
    /// Upload speed by time of day (UTC), e.g. "01:00-07:00 full; else 25%" (percent of up_kbps), or "off".
    pub schedule: String,
    /// Stop uploading for the rest of the calendar month after this much, e.g. "2TiB".
    pub monthly_up: String,
    pub defaults: Rule,
    pub follow: Vec<Follow>,
    #[serde(rename = "rule")]
    pub rules: Vec<MatchRule>,
}

impl StoreFile for SeedConfig {
    const NAME: &'static str = "seed.toml";
}

impl SeedConfig {
    pub fn rule_for(&self, a: &Address) -> Option<Rule> {
        self.follow.iter().find(|f| f.address == a.to_string()).map(|f| f.rule.clone().unwrap_or_else(|| self.defaults.clone()))
    }

    /// Everything seeded: explicit follows, then what each `[[rule]]` matches among known projects.
    pub fn followed(&self) -> Vec<Followed> {
        let mut out: Vec<Followed> = self
            .follow
            .iter()
            .filter_map(|f| Address::parse(&f.address).ok().map(|a| Followed { addr: a, rule: f.rule.clone().unwrap_or_else(|| self.defaults.clone()), auto: f.auto, pin: !f.auto, max_repo: None }))
            .collect();
        if self.rules.is_empty() {
            return out;
        }
        let known = known_projects();
        for r in &self.rules {
            let rule = Rule { refs: r.refs.clone().unwrap_or_else(|| self.defaults.refs.clone()), tags: r.tags.clone().unwrap_or_else(|| self.defaults.tags.clone()), assets: r.assets.unwrap_or(self.defaults.assets) };
            let mut hits: Vec<Address> = vec![];
            if let Some(k) = r.pattern.strip_prefix("publisher:").filter(|k| k.len() >= 8) {
                hits = known.iter().filter(|(a, _)| a.root.starts_with(&k.to_lowercase())).map(|(a, _)| a.clone()).collect();
            } else if let Some(pid) = r.pattern.strip_prefix("project:").filter(|k| k.len() >= 8) {
                // the publisher you trust is "the project"; everyone else is a fork, ranked by key continuity
                let mut group: Vec<(bool, i64, Address)> = known.iter().filter(|(_, m)| m.project_id().starts_with(pid)).map(|(a, _)| (standing(a).0, standing(a).1, a.clone())).collect();
                group.sort_by_key(|(t, seen, _)| (!t, *seen));
                let canonical = group.iter().take_while(|g| g.0).count().max(1.min(group.len()));
                let forks = match &r.forks {
                    Some(toml::Value::Boolean(true)) => usize::MAX,
                    Some(toml::Value::String(s)) => s.strip_prefix("top:").and_then(|n| n.parse().ok()).unwrap_or(0),
                    _ => 0,
                };
                hits = group.into_iter().take(canonical.saturating_add(forks)).map(|g| g.2).collect();
            } else if let Some(url) = r.pattern.strip_prefix("host:") {
                let listed = HostListings::current().hosts.remove(url.trim_end_matches('/')).unwrap_or_default();
                hits = known.iter().filter(|(a, _)| listed.contains(&a.to_string())).map(|(a, _)| a.clone()).collect();
            }
            for a in hits {
                if !out.iter().any(|f| f.addr == a) {
                    out.push(Followed { addr: a, rule: rule.clone(), auto: true, pin: r.pin, max_repo: r.max_repo.clone() });
                }
            }
        }
        out
    }

    /// Other hosts this one follows (`host:` rules), without a trailing slash.
    pub fn hosts(&self) -> Vec<String> {
        self.rules.iter().filter_map(|r| r.pattern.strip_prefix("host:")).map(|u| u.trim_end_matches('/').to_string()).collect()
    }

    /// Does quarantine hold this project back (only its signed documents are kept)?
    pub fn quarantined(&self, f: &Followed) -> bool {
        f.auto && self.new_publishers != "accept" && !self.approved.iter().any(|k| f.addr.root.starts_with(k.as_str())) && !load_pin(&f.addr).ok().flatten().is_some_and(|p| p.trusted)
    }
}

/// What each followed host listed at its last successful sync (kept while it is unreachable).
#[derive(Serialize, Deserialize, Default)]
pub struct HostListings {
    /// host url -> addresses
    pub hosts: BTreeMap<String, Vec<String>>,
}

impl StoreFile for HostListings {
    const NAME: &'static str = "hosts.json";
}

impl Default for SeedConfig {
    fn default() -> Self {
        SeedConfig {
            disk_quota: "50GiB".into(),
            max_repo: "5GiB".into(),
            interval_minutes: 30,
            listen: "127.0.0.1:7878".into(),
            disk_reserve: "1GiB".into(),
            new_publishers: "quarantine".into(),
            approved: vec![],
            schedule: String::new(),
            monthly_up: String::new(),
            defaults: Rule::default(),
            follow: vec![],
            rules: vec![],
        }
    }
}
