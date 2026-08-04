//! The registry of repositories Pudding knows about.
//!
//! Appended only by explicit acts: `pudding index`, a `serve` startup, or a
//! future Add button. It deliberately never walks the filesystem hunting for
//! `.pudding/` directories — that is slow, and for a tool whose pitch is "no
//! network calls, nothing leaves your machine", quietly scanning `$HOME` reads
//! badly regardless of intent.
//!
//! Concurrency: several `serve` processes can start at once. Every mutation
//! happens under an exclusive lock on a sibling `registry.lock`, then writes to
//! a temp file and renames, so a reader sees either the old file or the new one
//! and never a half-written one.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::{Path, PathBuf};

use crate::paths::state_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoEntry {
    pub path: PathBuf,
    pub added_at: i64,
    pub last_seen: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    #[serde(default = "one")]
    schema: u32,
    #[serde(default)]
    repos: Vec<RepoEntry>,
}

fn one() -> u32 {
    1
}

fn registry_path() -> Result<PathBuf> {
    Ok(state_dir()?.join("registry.json"))
}

fn load(path: &Path) -> Registry {
    // A corrupt or absent registry is not worth failing over; it is a cache of
    // paths the user can always re-populate by indexing again.
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| Registry { schema: 1, repos: Vec::new() })
}

/// Record `repo` as known, or bump its `last_seen`. Idempotent.
pub fn record(repo: &Path) -> Result<()> {
    let dir = state_dir()?;
    let path = dir.join("registry.json");
    let lock_path = dir.join("registry.lock");

    let lock = File::create(&lock_path)?;
    lock.lock()
        .with_context(|| format!("locking {}", lock_path.display()))?;

    let mut reg = load(&path);
    let now = crate::store::now_secs();
    let canonical = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());

    match reg.repos.iter_mut().find(|e| e.path == canonical) {
        Some(e) => e.last_seen = now,
        None => reg.repos.push(RepoEntry {
            path: canonical,
            added_at: now,
            last_seen: now,
        }),
    }
    reg.repos.sort_by(|a, b| a.path.cmp(&b.path));

    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&reg)?)?;
    std::fs::rename(&tmp, &path)?;

    let _ = lock.unlock();
    Ok(())
}

/// Known repositories, most recently seen first. Paths that no longer exist are
/// still returned — the caller reports them as `missing` rather than hiding them,
/// so a moved repo is visible instead of silently vanishing.
pub fn list() -> Result<Vec<RepoEntry>> {
    let mut repos = load(&registry_path()?).repos;
    repos.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
    Ok(repos)
}

/// Drop a repository from the registry.
pub fn forget(repo: &Path) -> Result<bool> {
    let dir = state_dir()?;
    let path = dir.join("registry.json");
    let lock = File::create(dir.join("registry.lock"))?;
    lock.lock()?;

    let mut reg = load(&path);
    let canonical = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let before = reg.repos.len();
    reg.repos.retain(|e| e.path != canonical);
    let removed = reg.repos.len() != before;

    if removed {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&reg)?)?;
        std::fs::rename(&tmp, &path)?;
    }
    let _ = lock.unlock();
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_is_idempotent_and_forget_removes() -> Result<()> {
        let repo = std::env::temp_dir().join(format!("pudding-reg-{}", std::process::id()));
        std::fs::create_dir_all(&repo)?;

        record(&repo)?;
        let after_first = list()?;
        record(&repo)?;
        let after_second = list()?;
        assert_eq!(
            after_first.len(),
            after_second.len(),
            "recording twice duplicated the entry"
        );

        let canonical = repo.canonicalize()?;
        assert!(after_second.iter().any(|e| e.path == canonical));

        assert!(forget(&repo)?);
        assert!(!list()?.iter().any(|e| e.path == canonical));
        assert!(!forget(&repo)?, "forgetting twice should report no change");

        std::fs::remove_dir_all(&repo).ok();
        Ok(())
    }
}
