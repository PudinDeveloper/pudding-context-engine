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

fn registry_path_in(dir: &Path) -> PathBuf {
    dir.join("registry.json")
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
    record_in(&state_dir()?, repo)
}

/// `record`, against an explicit state directory.
///
/// The directory is a parameter so tests get one of their own instead of writing
/// to the registry the user's own repositories live in.
pub fn record_in(dir: &Path, repo: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("creating {}", dir.display()))?;
    let path = registry_path_in(dir);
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
    list_in(&state_dir()?)
}

/// `list`, against an explicit state directory. See `record_in`.
pub fn list_in(dir: &Path) -> Result<Vec<RepoEntry>> {
    let mut repos = load(&registry_path_in(dir)).repos;
    repos.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
    Ok(repos)
}

/// Drop a repository from the registry.
///
/// No caller yet — the logic lives in `forget_in`, which the tests drive, and
/// this wrapper is here for the CLI surface `record`/`list` already have.
#[allow(dead_code)]
pub fn forget(repo: &Path) -> Result<bool> {
    forget_in(&state_dir()?, repo)
}

/// `forget`, against an explicit state directory. See `record_in`.
pub fn forget_in(dir: &Path, repo: &Path) -> Result<bool> {
    let path = registry_path_in(dir);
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
        // A state directory of this test's own. The real one is the user's
        // registry of repositories, and `pudding index` writes to it whenever it
        // runs — not something a test should be counting entries in, let alone
        // editing.
        let state = std::env::temp_dir().join(format!("pudding-reg-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state)?;

        let repo = std::env::temp_dir().join(format!("pudding-reg-{}", std::process::id()));
        std::fs::create_dir_all(&repo)?;

        record_in(&state, &repo)?;
        let after_first = list_in(&state)?;
        assert_eq!(after_first.len(), 1, "expected exactly the repo just recorded");

        record_in(&state, &repo)?;
        let after_second = list_in(&state)?;
        assert_eq!(
            after_first.len(),
            after_second.len(),
            "recording twice duplicated the entry"
        );

        let canonical = repo.canonicalize()?;
        assert!(after_second.iter().any(|e| e.path == canonical));

        assert!(forget_in(&state, &repo)?);
        assert!(!list_in(&state)?.iter().any(|e| e.path == canonical));
        assert!(!forget_in(&state, &repo)?, "forgetting twice should report no change");

        std::fs::remove_dir_all(&repo).ok();
        std::fs::remove_dir_all(&state).ok();
        Ok(())
    }
}
