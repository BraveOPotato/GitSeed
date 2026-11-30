//! Where everything lives.
use crate::prelude::*;

/// The data directory: $GITSEED_HOME, else $XDG_DATA_HOME/gitseed, else ~/.local/share/gitseed.
/// Worked out (and its folders created) once per process.
pub fn home() -> PathBuf {
    static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        let h = std::env::var_os("GITSEED_HOME").map(PathBuf::from).unwrap_or_else(|| {
            let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
            base.join("gitseed")
        });
        for d in ["keys", "blobs", "projects", "records", "tmp"] {
            let _ = std::fs::create_dir_all(h.join(d));
        }
        h
    })
    .clone()
}

/// The bare git repository holding a project's verified objects.
pub fn cache_dir(a: &Address) -> PathBuf {
    home().join("repos").join(format!("{}.git", a.file_id()))
}
