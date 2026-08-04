//! The status contract: one machine-readable answer to "is Pudding working?"
//!
//! This is the payload the menubar panel renders, and the same one you get from
//! `pudding status --json`. Two rules shape it.
//!
//! **Closed vocabularies.** Every state field is one of a fixed set of strings so
//! a consumer can exhaustively switch on it. `unreadable` is deliberately
//! distinct from a zero chunk count: an index we could not open must never be
//! displayed as an empty one.
//!
//! **The headline is computed here, not in the UI.** If the panel derived its own
//! summary it could disagree with the CLI about what is true. There is one
//! implementation, and both surfaces read it.
//!
//! Fields we cannot honestly determine yet are `null` rather than a plausible
//! default — `registration` and `autostart` arrive with their own phases, and an
//! empty array would read as "registered nowhere", which is a different claim.

use anyhow::Result;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::index::{freshness_since, Freshness};
use crate::paths::iso8601;
use crate::session::{self, SessionMeta};
use crate::store::{now_secs, Store};

/// Above this many files we decline to walk the tree for a freshness check and
/// report `unknown`, rather than making a status call cost seconds.
const FRESHNESS_SCAN_LIMIT: usize = 50_000;

#[derive(Serialize)]
pub struct Status {
    pub schema: u32,
    pub generated_at: String,
    pub generated_in_ms: u128,
    pub install: Install,
    /// Which MCP hosts we are registered in. `null` until `pudding setup` exists.
    pub registration: Option<Vec<Registration>>,
    pub watcher: Watcher,
    /// Login-item state. `null` until the menubar app exists to own it.
    pub autostart: Option<Autostart>,
    pub sessions: Sessions,
    pub repos: Vec<Repo>,
    pub totals: Totals,
    pub headline: Headline,
    pub problems: Vec<Problem>,
}

#[derive(Serialize)]
pub struct Install {
    pub binary: PathBuf,
    pub version: String,
    pub on_path: bool,
}

#[derive(Serialize)]
pub struct Registration {
    pub host: String,
    pub config: PathBuf,
    pub registered: bool,
    pub matches_installed_binary: bool,
}

/// `state` is one of: `absent` | `stopped` | `running` | `degraded`.
/// It is `absent` here because no watcher exists yet — never `stopped`, which
/// would imply one is installed.
#[derive(Serialize)]
pub struct Watcher {
    pub state: &'static str,
    pub pid: Option<u32>,
    pub backend: Option<String>,
}

/// `state` is one of: `on` | `off` | `requires_approval` | `unsupported`.
#[derive(Serialize)]
pub struct Autostart {
    pub state: &'static str,
    pub mechanism: String,
    pub artifact: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Sessions {
    pub live: usize,
    pub items: Vec<SessionItem>,
}

#[derive(Serialize)]
pub struct SessionItem {
    pub pid: u32,
    pub repo: PathBuf,
    pub started_at: String,
    pub host: Option<String>,
    pub version: String,
}

/// `state` is one of: `fresh` | `stale` | `unknown` | `missing` | `unreadable`.
#[derive(Serialize)]
pub struct Repo {
    pub path: PathBuf,
    pub name: String,
    pub index: PathBuf,
    pub state: &'static str,
    pub files: Option<i64>,
    pub chunks: Option<i64>,
    pub source_bytes: Option<i64>,
    pub db_bytes: Option<u64>,
    pub indexed_at: Option<String>,
    pub age_secs: Option<i64>,
    pub langs: Vec<(String, i64)>,
    pub live_sessions: usize,
    /// Set only when `state` is `unreadable`, carrying the underlying reason.
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct Totals {
    pub repos: usize,
    pub indexed_repos: usize,
    pub files: i64,
    pub chunks: i64,
    pub db_bytes: u64,
}

#[derive(Serialize)]
pub struct Headline {
    pub title: String,
    pub detail: String,
}

/// `level` is `info` | `warn` | `error`; `action` is `setup` | `reindex` |
/// `start_watcher` | `null`.
#[derive(Serialize)]
pub struct Problem {
    pub level: &'static str,
    pub code: &'static str,
    pub repo: Option<PathBuf>,
    pub message: String,
    pub action: Option<&'static str>,
}

/// Collect status for `roots`.
pub fn collect(roots: &[PathBuf]) -> Result<Status> {
    let start = Instant::now();
    let now = now_secs();
    let sessions = session::live().unwrap_or_default();

    let repos: Vec<Repo> = roots
        .iter()
        .map(|r| describe_repo(r, &sessions, now))
        .collect();

    let totals = Totals {
        repos: repos.len(),
        indexed_repos: repos.iter().filter(|r| r.chunks.is_some()).count(),
        files: repos.iter().filter_map(|r| r.files).sum(),
        chunks: repos.iter().filter_map(|r| r.chunks).sum(),
        db_bytes: repos.iter().filter_map(|r| r.db_bytes).sum(),
    };

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("pudding"));
    let install = Install {
        on_path: resolves_on_path(&exe),
        binary: exe,
        version: env!("CARGO_PKG_VERSION").to_string(),
    };

    let problems = diagnose(&repos);
    let headline = summarise(&totals, sessions.len(), &problems);

    Ok(Status {
        schema: 1,
        generated_at: iso8601(now),
        generated_in_ms: start.elapsed().as_millis(),
        install,
        registration: None,
        watcher: Watcher { state: "absent", pid: None, backend: None },
        autostart: None,
        sessions: Sessions {
            live: sessions.len(),
            items: sessions.iter().map(session_item).collect(),
        },
        repos,
        totals,
        headline,
        problems,
    })
}

fn session_item(s: &SessionMeta) -> SessionItem {
    SessionItem {
        pid: s.pid,
        repo: s.repo.clone(),
        started_at: iso8601(s.started_at),
        host: s.host.clone(),
        version: s.version.clone(),
    }
}

fn describe_repo(root: &Path, sessions: &[SessionMeta], now: i64) -> Repo {
    let index = root.join(".pudding").join("index.db");
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("?")
        .to_string();
    let live_sessions = sessions.iter().filter(|s| s.repo == root).count();
    let db_bytes = std::fs::metadata(&index).ok().map(|m| m.len());

    let mut repo = Repo {
        path: root.to_path_buf(),
        name,
        index: index.clone(),
        state: "missing",
        files: None,
        chunks: None,
        source_bytes: None,
        db_bytes,
        indexed_at: None,
        age_secs: None,
        langs: Vec::new(),
        live_sessions,
        error: None,
    };

    if !index.exists() {
        return repo;
    }

    let stats = match Store::open_reader(root).and_then(|s| s.stats()) {
        Ok(s) => s,
        Err(e) => {
            repo.state = "unreadable";
            repo.error = Some(e.to_string());
            return repo;
        }
    };

    repo.files = Some(stats.files);
    repo.chunks = Some(stats.chunks);
    repo.source_bytes = Some(stats.bytes);
    repo.langs = stats.langs;
    repo.indexed_at = stats.indexed_at.map(iso8601);
    repo.age_secs = stats.indexed_at.map(|t| now.saturating_sub(t));

    repo.state = match stats.indexed_at {
        None => "missing",
        Some(t) => match freshness_since(root, t, FRESHNESS_SCAN_LIMIT) {
            Freshness::Fresh => "fresh",
            Freshness::Stale(_) => "stale",
            Freshness::Unknown => "unknown",
        },
    };
    repo
}

fn diagnose(repos: &[Repo]) -> Vec<Problem> {
    let mut out = Vec::new();

    for r in repos {
        match r.state {
            "unreadable" => out.push(Problem {
                level: "error",
                code: "index_unreadable",
                repo: Some(r.path.clone()),
                message: format!(
                    "Cannot read the index for {}: {}",
                    r.name,
                    r.error.as_deref().unwrap_or("unknown error")
                ),
                action: Some("reindex"),
            }),
            "missing" => out.push(Problem {
                level: "warn",
                code: "index_missing",
                repo: Some(r.path.clone()),
                message: format!("{} has no index yet", r.name),
                action: Some("reindex"),
            }),
            "stale" => out.push(Problem {
                level: "info",
                code: "index_stale",
                repo: Some(r.path.clone()),
                message: format!("{} has changed since it was indexed", r.name),
                action: Some("reindex"),
            }),
            _ => {}
        }
    }

    // Honest about the absent watcher, and about what covers for it.
    out.push(Problem {
        level: "info",
        code: "no_watcher",
        repo: None,
        message: "Indexes refresh when an assistant session starts".into(),
        action: None,
    });
    out
}

fn summarise(totals: &Totals, live: usize, problems: &[Problem]) -> Headline {
    let title = if problems.iter().any(|p| p.level == "error") {
        "Pudding needs attention"
    } else if totals.indexed_repos == 0 {
        "Pudding is installed"
    } else {
        // Never "running": until a watcher exists, nothing of ours runs
        // continuously, and claiming otherwise would be a lie the panel repeats.
        "Pudding is ready"
    };

    let detail = if totals.indexed_repos == 0 {
        "No repositories indexed yet".to_string()
    } else {
        format!(
            "{} {} indexed · {} {} · {} active {}",
            totals.indexed_repos,
            plural(totals.indexed_repos, "repo", "repos"),
            totals.chunks,
            plural(totals.chunks as usize, "chunk", "chunks"),
            live,
            plural(live, "session", "sessions"),
        )
    };
    Headline { title: title.to_string(), detail }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_string() } else { many.to_string() }
}

/// Would typing `pudding` find this exact binary?
fn resolves_on_path(exe: &Path) -> bool {
    let name = match exe.file_name() {
        Some(n) => n,
        None => return false,
    };
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(name);
        match (candidate.canonicalize(), exe.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{index_repo, IndexOptions};

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pudding-status-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_unindexed_repo_is_missing_not_empty() -> Result<()> {
        let root = scratch("missing");
        std::fs::write(root.join("a.rs"), "fn a() {}\n")?;

        let s = collect(&[root.clone()])?;
        assert_eq!(s.repos[0].state, "missing");
        // The distinction that matters: absent, not "indexed and found nothing".
        assert!(s.repos[0].chunks.is_none());
        assert_eq!(s.totals.indexed_repos, 0);
        assert_eq!(s.headline.title, "Pudding is installed");
        assert!(s.problems.iter().any(|p| p.code == "index_missing"));

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn a_fresh_index_reports_fresh_and_goes_stale_on_edit() -> Result<()> {
        let root = scratch("fresh");
        std::fs::write(root.join("a.rs"), "fn alpha() { let x = 1; }\n")?;
        let mut store = Store::open(&root)?;
        index_repo(&root, &mut store, &IndexOptions { quiet: true, ..Default::default() })?;
        drop(store);

        let s = collect(&[root.clone()])?;
        assert_eq!(s.repos[0].state, "fresh", "{:?}", s.repos[0].error);
        assert!(s.repos[0].chunks.unwrap() > 0);
        assert_eq!(s.headline.title, "Pudding is ready");

        // A file newer than the index must flip the state. mtime is second
        // resolution, so move it decisively into the future rather than sleeping.
        let f = root.join("b.rs");
        std::fs::write(&f, "fn beta() {}\n")?;
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(120);
        filetime::set_file_mtime(&f, filetime::FileTime::from_system_time(future)).ok();

        let s = collect(&[root.clone()])?;
        assert_eq!(s.repos[0].state, "stale");
        assert!(s.problems.iter().any(|p| p.code == "index_stale"));

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn payload_is_serialisable_and_states_come_from_the_closed_vocabulary() -> Result<()> {
        let root = scratch("serde");
        std::fs::write(root.join("a.rs"), "fn a() {}\n")?;
        let s = collect(&[root.clone()])?;

        let json = serde_json::to_string(&s)?;
        let v: serde_json::Value = serde_json::from_str(&json)?;

        assert_eq!(v["schema"], 1);
        // Not-yet-implemented sections are null, not misleading defaults.
        assert!(v["registration"].is_null());
        assert!(v["autostart"].is_null());
        assert_eq!(v["watcher"]["state"], "absent");

        const REPO_STATES: [&str; 5] = ["fresh", "stale", "unknown", "missing", "unreadable"];
        for r in v["repos"].as_array().unwrap() {
            let st = r["state"].as_str().unwrap();
            assert!(REPO_STATES.contains(&st), "{st} not in the vocabulary");
        }
        for p in v["problems"].as_array().unwrap() {
            assert!(["info", "warn", "error"].contains(&p["level"].as_str().unwrap()));
        }
        assert!(v["headline"]["title"].as_str().unwrap().starts_with("Pudding"));

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn this_process_shows_up_as_a_live_session() -> Result<()> {
        let root = scratch("sessions");
        let guard = session::acquire(&root)?;

        let s = collect(&[root.clone()])?;
        assert!(s.sessions.live >= 1);
        assert!(s.sessions.items.iter().any(|i| i.pid == std::process::id()));
        assert_eq!(s.repos[0].live_sessions, 1, "session not attributed to its repo");

        drop(guard);
        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }
}
