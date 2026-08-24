//! Session liveness, by advisory file lock.
//!
//! A `serve` process holds an exclusive lock on `<state>/sessions/<pid>.lock`
//! for its whole life. The kernel releases that lock when the process dies —
//! including under `SIGKILL`, which is how MCP hosts terminate their children.
//! So liveness is observable without any heartbeat, pidfile staleness window, or
//! cooperation from the dying process.
//!
//! Why not scan the process table: a name match cannot tell you which repository
//! a session belongs to, matches any unrelated binary called `pudding`, and on
//! Linux truncates at 15 characters. The lock knows exactly one session and
//! exactly one repo.
//!
//! Two files per session on purpose. The lock carries no data, because an
//! exclusive lock on Windows denies readers; the metadata sits in an unlocked
//! sibling that anyone can read.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

use crate::paths::sessions_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub pid: u32,
    pub repo: PathBuf,
    pub started_at: i64,
    /// Best-effort: which tool spawned us, from environment markers it exports.
    pub host: Option<String>,
    pub version: String,
}

/// Holds the lock. Dropping it removes both files; being killed leaves them for
/// the next reader to reap.
pub struct SessionGuard {
    _lock: File,
    lock_path: PathBuf,
    meta_path: PathBuf,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.meta_path);
        let _ = std::fs::remove_file(&self.lock_path);
    }
}

/// Announce this process as a live session for `repo`.
///
/// Never fatal: a `serve` process that cannot write its lock must still serve.
pub fn acquire(repo: &Path) -> Result<SessionGuard> {
    acquire_in(&sessions_dir()?, repo)
}

/// `acquire`, against an explicit directory.
///
/// The directory is a parameter so tests can have one of their own. The shared
/// one holds every live `serve` on the machine, which come and go on their
/// host's schedule; a test that counts entries there is counting other people's
/// processes.
pub fn acquire_in(dir: &Path, repo: &Path) -> Result<SessionGuard> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("creating {}", dir.display()))?;
    let pid = std::process::id();
    let lock_path = dir.join(format!("{pid}.lock"));
    let meta_path = dir.join(format!("{pid}.json"));

    let lock = File::create(&lock_path)
        .with_context(|| format!("creating {}", lock_path.display()))?;
    lock.lock()
        .with_context(|| format!("locking {}", lock_path.display()))?;

    let meta = SessionMeta {
        pid,
        repo: repo.to_path_buf(),
        started_at: crate::store::now_secs(),
        host: detect_host(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    std::fs::write(&meta_path, serde_json::to_vec_pretty(&meta)?)?;

    Ok(SessionGuard { _lock: lock, lock_path, meta_path })
}

/// Every live session, pruning the leftovers of processes that died.
///
/// A lock we can acquire is a lock nobody holds, which means its owner is gone.
pub fn live() -> Result<Vec<SessionMeta>> {
    live_in(&sessions_dir()?)
}

/// `live`, against an explicit directory. See `acquire_in`.
pub fn live_in(dir: &Path) -> Result<Vec<SessionMeta>> {
    let mut out = Vec::new();

    for entry in std::fs::read_dir(dir)? {
        let path = match entry {
            Ok(e) => e.path(),
            Err(_) => continue,
        };
        if path.extension().and_then(|e| e.to_str()) != Some("lock") {
            continue;
        }
        let meta_path = path.with_extension("json");

        let probe = match File::open(&path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        match probe.try_lock() {
            // Nobody holds it — the owner died. Reap both files.
            Ok(()) => {
                let _ = probe.unlock();
                drop(probe);
                let _ = std::fs::remove_file(&meta_path);
                let _ = std::fs::remove_file(&path);
            }
            // Still held: a live session.
            Err(TryLockError::WouldBlock) => {
                if let Ok(bytes) = std::fs::read(&meta_path) {
                    if let Ok(meta) = serde_json::from_slice::<SessionMeta>(&bytes) {
                        out.push(meta);
                    }
                }
            }
            Err(TryLockError::Error(_)) => continue,
        }
    }
    out.sort_by_key(|s| s.started_at);
    Ok(out)
}

/// Which host spawned us, from environment variables it exports to children.
///
/// Best-effort by design: an unrecognised host reports `None` rather than a
/// guess. Cheap enough to run at every `serve` startup.
fn detect_host() -> Option<String> {
    const MARKERS: &[(&str, &str)] = &[
        ("CLAUDECODE", "claude-code"),
        ("CLAUDE_CODE_ENTRYPOINT", "claude-code"),
        ("CURSOR_TRACE_ID", "cursor"),
        ("VSCODE_PID", "vscode"),
        ("VSCODE_CWD", "vscode"),
        ("WINDSURF_SESSION_ID", "windsurf"),
        ("ZED_TERM", "zed"),
    ];
    for (var, host) in MARKERS {
        if std::env::var_os(var).is_some() {
            return Some((*host).to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this test's own. Never the shared one: it holds every live
    /// `serve` on the machine, so any count taken there is a count of whatever
    /// the developer's editor happened to be running.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir()
            .join(format!("pudding-sessions-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_held_lock_reads_as_live_and_a_dropped_one_is_reaped() -> Result<()> {
        let dir = scratch("held");
        let repo = scratch("held-repo");

        assert!(live_in(&dir)?.is_empty(), "a fresh directory has no sessions");
        let guard = acquire_in(&dir, &repo)?;

        let now = live_in(&dir)?;
        assert_eq!(now.len(), 1, "expected exactly this session");
        assert_eq!(now[0].pid, std::process::id());
        assert_eq!(now[0].repo, repo);

        drop(guard);
        assert!(live_in(&dir)?.is_empty(), "session survived its guard");

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&repo).ok();
        Ok(())
    }

    /// The property the old version of the test above could not hold: a count is
    /// only meaningful if it is scoped to one directory. Sessions elsewhere —
    /// another test, another repo, the editor that spawned this shell — must not
    /// reach it.
    #[test]
    fn sessions_are_counted_per_directory() -> Result<()> {
        let mine = scratch("iso-mine");
        let theirs = scratch("iso-theirs");
        let repo = scratch("iso-repo");

        let guard = acquire_in(&mine, &repo)?;
        assert_eq!(live_in(&mine)?.len(), 1);
        assert!(live_in(&theirs)?.is_empty(), "a session leaked across directories");

        drop(guard);
        for d in [&mine, &theirs, &repo] {
            std::fs::remove_dir_all(d).ok();
        }
        Ok(())
    }

    /// The case pidfiles get wrong: a killed process leaves files behind, and
    /// the next reader must not count them as alive.
    #[test]
    fn orphaned_lock_files_are_pruned() -> Result<()> {
        let dir = scratch("orphan");
        let fake_pid = 999_999_u32;
        let lock_path = dir.join(format!("{fake_pid}.lock"));
        let meta_path = dir.join(format!("{fake_pid}.json"));

        // A lock file with nobody holding it — exactly what SIGKILL leaves.
        File::create(&lock_path)?;
        std::fs::write(
            &meta_path,
            serde_json::to_vec(&SessionMeta {
                pid: fake_pid,
                repo: PathBuf::from("/tmp/gone"),
                started_at: 0,
                host: None,
                version: "0.0.0".into(),
            })?,
        )?;

        let seen = live_in(&dir)?;
        assert!(!seen.iter().any(|s| s.pid == fake_pid), "counted a dead session");
        assert!(!lock_path.exists(), "orphan lock not reaped");
        assert!(!meta_path.exists(), "orphan meta not reaped");

        std::fs::remove_dir_all(&dir).ok();
        Ok(())
    }
}
