//! What verification found, as values. Decisions match on these variants; only `Display` produces
//! the wording people read, so rewording a message can never change what gets accepted.
use std::fmt;

/// Something that must stop a checkout or an update.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// A published tag now points somewhere else. Tags are immutable.
    TagMoved { tag: String, was: String, now: String },
    /// A release file (`tag/name`) changed after it was first seen.
    ReleaseFileChanged { file: String, was: String, now: String },
    /// The newest snapshot is older than one already accepted (rollback or freeze attack).
    Rollback,
    /// The current root key signed a policy update that breaks the rules.
    InvalidPolicyUpdate(String),
}

impl Failure {
    /// The ref this failure is about, if it is about one.
    pub fn ref_name(&self) -> Option<&str> {
        match self {
            Failure::TagMoved { tag, .. } => Some(tag),
            _ => None,
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::TagMoved { tag, was, now } => write!(f, "TAG MOVED: {tag} was {} and is now {} — tags are immutable", &was[..10.min(was.len())], &now[..10.min(now.len())]),
            Failure::ReleaseFileChanged { file, was, now } => write!(f, "RELEASE FILE CHANGED: {file} was {} and is now {}", &was[..12.min(was.len())], &now[..12.min(now.len())]),
            Failure::Rollback => write!(f, "newest available snapshot is OLDER than one already seen (rollback / freeze attack)"),
            Failure::InvalidPolicyUpdate(why) => write!(f, "INVALID policy update from the current root key: {why}"),
        }
    }
}

/// Failures as one line each, joined by `sep`.
pub fn failure_text(fs: &[Failure], sep: &str) -> String {
    fs.iter().map(ToString::to_string).collect::<Vec<_>>().join(sep)
}

/// Extra context about one ref, next to its verdict.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Note {
    #[default]
    None,
    /// The branch no longer contains its previous tip. The old tip is kept locally.
    Rewritten { prev: String },
    /// An old unsigned tag the policy exempts from signing.
    LegacyTag,
    /// The branch is exactly at this tag.
    AtTag(String),
    /// The branch has `commits` (unsigned) commits after this tag.
    PastTag { commits: u64, tag: String },
}

impl Note {
    pub fn is_none(&self) -> bool {
        *self == Note::None
    }
    pub fn is_rewrite(&self) -> bool {
        matches!(self, Note::Rewritten { .. })
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::None => Ok(()),
            Note::Rewritten { prev } => write!(f, "history rewritten (previous tip {} kept)", &prev[..10.min(prev.len())]),
            Note::LegacyTag => write!(f, "legacy tag, exempt from signing"),
            Note::AtTag(t) => write!(f, "= {t}"),
            Note::PastTag { commits, tag } => write!(f, "{commits} commit{} past {tag}", if *commits == 1 { "" } else { "s" }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wording_and_matching() {
        let t = Failure::TagMoved { tag: "refs/tags/v1".into(), was: "a".repeat(40), now: "b".repeat(40) };
        assert_eq!(t.ref_name(), Some("refs/tags/v1"));
        assert!(t.to_string().starts_with("TAG MOVED: refs/tags/v1 was aaaaaaaaaa"));
        assert_eq!(Failure::Rollback.ref_name(), None);
        assert!(Note::Rewritten { prev: "c".repeat(40) }.is_rewrite());
        assert_eq!(Note::PastTag { commits: 1, tag: "v2".into() }.to_string(), "1 commit past v2");
        assert!(Note::None.is_none() && Note::None.to_string().is_empty());
    }
}
