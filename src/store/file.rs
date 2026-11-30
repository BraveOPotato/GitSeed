//! Settings and state files of this machine: read whole, written atomically, and changed only
//! under an exclusive lock, so the daemon, CLI commands, the web UI and an indexer running at the
//! same time never lose each other's changes.
use crate::prelude::*;
use serde::de::DeserializeOwned;
use std::sync::atomic::{AtomicU64, Ordering};

/// Run `f` while holding an exclusive lock on `<path>.lock` (blocks until other processes let go).
pub fn with_lock<T>(path: &Path, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_file_name(name))?;
    lock.lock()?;
    let r = f();
    let _ = lock.unlock();
    r
}

/// Write `bytes` to `p` atomically: a unique temporary file in the same folder, then a rename.
pub fn write_atomic(p: &Path, bytes: &[u8]) -> Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    let tmp = p.with_extension(format!("{}.{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, p).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

/// A file in the data directory. Its format (TOML or JSON) follows from its extension.
pub trait StoreFile: Serialize + DeserializeOwned + Default {
    /// File name inside the data directory.
    const NAME: &'static str;

    fn path() -> PathBuf {
        home().join(Self::NAME)
    }

    /// The file's contents, or the default when it does not exist yet. A file that does not parse is
    /// an error naming the file (never silently replaced by defaults).
    fn load() -> Result<Self> {
        let p = Self::path();
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", p.display())),
        };
        if Self::NAME.ends_with(".toml") {
            toml::from_str(std::str::from_utf8(&bytes)?).with_context(|| format!("parsing {}", p.display()))
        } else {
            serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", p.display()))
        }
    }

    /// For read-only views that must keep working with a damaged file: its contents, or the default.
    fn current() -> Self {
        Self::load().unwrap_or_default()
    }

    fn save(&self) -> Result<()> {
        let bytes = if Self::NAME.ends_with(".toml") { toml::to_string_pretty(self)?.into_bytes() } else { serde_json::to_vec_pretty(self)? };
        write_atomic(&Self::path(), &bytes)
    }

    /// Load, change and save as one step under the file's lock.
    fn update<R>(f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        with_lock(&Self::path(), || {
            let mut v = Self::load()?;
            let r = f(&mut v)?;
            v.save()?;
            Ok(r)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_updates_are_not_lost() {
        let dir = std::env::temp_dir().join(format!("gs-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("count.json");
        let bump = |p: &Path| {
            with_lock(p, || {
                let n: u64 = read_json(p)?.unwrap_or(0);
                std::thread::yield_now();
                write_atomic(p, n.saturating_add(1).to_string().as_bytes())
            })
        };
        let threads: Vec<_> = (0..8).map(|_| { let p = p.clone(); std::thread::spawn(move || for _ in 0..25 { bump(&p).unwrap() }) }).collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(read_json::<u64>(&p).unwrap(), Some(200));
        let _ = std::fs::remove_dir_all(dir);
    }
}
