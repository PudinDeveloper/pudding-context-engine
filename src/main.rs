mod chunk;
mod index;
mod lang;
mod mcp;
mod paths;
mod registry;
mod search;
mod session;
mod status;
mod store;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

use crate::index::{index_repo, IndexOptions};
use crate::search::{pack, search, SearchOptions};
use crate::store::Store;

#[derive(Parser)]
#[command(name = "pudding", version, about = "A repo-agnostic code context engine")]
struct Cli {
    /// Repository root. Defaults to `$PUDDING_REPO`, else the enclosing VCS
    /// repository of the current directory.
    #[arg(short = 'C', long, global = true)]
    repo: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build or update the index.
    Index {
        /// Re-read and re-chunk everything, ignoring the content-hash cache.
        #[arg(long)]
        force: bool,
        /// Skip files larger than this many bytes.
        #[arg(long, default_value_t = 1_048_576)]
        max_file_bytes: u64,
    },
    /// Query the index from the terminal.
    Search {
        query: Vec<String>,
        #[arg(short, long, default_value_t = 10)]
        limit: usize,
        /// Restrict to a subtree, e.g. `src/api`.
        #[arg(short, long)]
        path: Option<String>,
        /// Print the assembled context, not just the ranked list.
        #[arg(long)]
        context: bool,
        #[arg(long, default_value_t = 6_000)]
        token_budget: usize,
    },
    /// Run as an MCP server over stdio.
    Serve,
    /// Show index coverage and freshness.
    Status {
        /// Emit the machine-readable status payload.
        #[arg(long)]
        json: bool,
        /// Report every repository in the registry, not just this one.
        #[arg(long)]
        all: bool,
    },
}

/// Nearest enclosing VCS root, or the starting directory if there is none.
///
/// Matters for `serve`: a globally registered MCP server is launched with
/// whatever working directory the client picked, which may be a subdirectory of
/// the repository. Indexing from there would silently cover only part of the
/// codebase and leave a stray `.pudding/` behind in every subdirectory it was
/// started from.
fn repo_root_from(start: &Path) -> PathBuf {
    for dir in start.ancestors() {
        if dir.join(".git").exists() || dir.join(".hg").exists() || dir.join(".svn").exists() {
            return dir.to_path_buf();
        }
    }
    start.to_path_buf()
}

/// Registry paths, with the current repo included even if it was never recorded.
fn registry_roots(current: &Path) -> Result<Vec<PathBuf>> {
    let mut roots: Vec<PathBuf> = registry::list()?.into_iter().map(|e| e.path).collect();
    let here = current.canonicalize().unwrap_or_else(|_| current.to_path_buf());
    if !roots.contains(&here) {
        roots.insert(0, here);
    }
    Ok(roots)
}

/// Resolve the repository root: `-C`, then `$PUDDING_REPO`, then the walk-up.
///
/// `repo_root_from` handles the common case, but it can only answer with a
/// directory it was given. GUI hosts launch stdio MCP servers from `/` —
/// inherited from the app bundle, not from any project — and there is no VCS
/// marker above `/` to find, so the walk-up hands back `/` and `Store::open`
/// tries to create `/.pudding` on a read-only filesystem. The path error that
/// produces says nothing about the real problem: nothing had told the server
/// which repository to serve.
///
/// So `/` is rejected outright, and `$PUDDING_REPO` exists to give a host that
/// cannot control its child's working directory some way to say. Any other
/// directory without a VCS marker is still honoured — see `repo_root_from`.
fn resolve_root(explicit: Option<PathBuf>) -> Result<PathBuf> {
    let env_repo = std::env::var_os("PUDDING_REPO").map(PathBuf::from);
    resolve_root_from(explicit, env_repo, &std::env::current_dir()?)
}

fn resolve_root_from(
    explicit: Option<PathBuf>,
    env_repo: Option<PathBuf>,
    cwd: &Path,
) -> Result<PathBuf> {
    if let Some(p) = explicit {
        return p.canonicalize().with_context(|| format!("resolving --repo {}", p.display()));
    }
    if let Some(p) = env_repo {
        return p.canonicalize().with_context(|| format!("resolving $PUDDING_REPO {}", p.display()));
    }
    let root = repo_root_from(cwd);
    // Only the filesystem root has no parent. Everything else, VCS marker or
    // not, is a directory someone deliberately stood in.
    anyhow::ensure!(
        root.parent().is_some(),
        "no repository root: `/` is never a repository, and there is no .git, .hg \
         or .svn above {}.\n\
         Pass -C <path> or set PUDDING_REPO. GUI hosts start MCP servers from `/`, \
         which names no repository to index.",
        cwd.display()
    );
    Ok(root)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = resolve_root(cli.repo)?;

    match cli.command {
        Command::Index { force, max_file_bytes } => {
            let mut store = Store::open(&root)?;
            let opts = IndexOptions { force, max_file_bytes, ..Default::default() };
            let r = index_repo(&root, &mut store, &opts)?;
            println!(
                "indexed {} file(s) → {} chunks  ({} unchanged, {} removed, {} skipped)  in {}ms",
                r.indexed, r.chunks, r.unchanged, r.removed, r.skipped, r.elapsed_ms
            );
            println!("index: {}", store.db_path.display());
            registry::record(&root)?;
        }

        Command::Search { query, limit, path, context, token_budget } => {
            let store = Store::open_existing(&root)?;
            let q = query.join(" ");
            let opts = SearchOptions { limit, token_budget, path_prefix: path };
            let hits = search(&store, &q, &opts)?;

            if hits.is_empty() {
                println!("no matches for {q:?}");
                return Ok(());
            }
            for (i, s) in hits.iter().enumerate() {
                println!(
                    "{:>2}. {}:{}-{}  [{}] rrf={:.4} bm25={:.2}\n    {} ({})",
                    i + 1,
                    s.hit.path,
                    s.hit.start_line,
                    s.hit.end_line,
                    s.sources.join("+"),
                    s.score,
                    s.hit.score,
                    s.hit.header,
                    s.hit.kind
                );
            }
            if context {
                let repo = search::repo_root(&store, &root);
                println!("\n{}", pack(&store, &repo, &hits, token_budget)?);
            }
        }

        Command::Serve => mcp::serve(root)?,

        Command::Status { json, all } => {
            if json {
                let roots = if all { registry_roots(&root)? } else { vec![root.clone()] };
                let payload = status::collect(&roots)?;
                println!("{}", serde_json::to_string_pretty(&payload)?);
                return Ok(());
            }
            let store = Store::open_existing(&root)?;
            let s = store.stats()?;
            println!("root:    {}", root.display());
            println!("index:   {}", store.db_path.display());
            println!("files:   {}", s.files);
            println!("chunks:  {}", s.chunks);
            println!("source:  {:.1} MB", s.bytes as f64 / 1_048_576.0);
            match s.indexed_at {
                Some(t) => println!("updated: {}s ago", store::now_secs().saturating_sub(t)),
                None => println!("updated: never"),
            }
            if !s.langs.is_empty() {
                println!("\nby language:");
                for (l, n) in s.langs {
                    println!("  {l:<12} {n}");
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pudding-root-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    #[test]
    fn resolves_the_repo_root_from_a_subdirectory() {
        let base = std::env::temp_dir().join(format!("pudding-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let deep = base.join("repo/packages/api/src");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(base.join("repo/.git")).unwrap();

        assert_eq!(repo_root_from(&deep), base.join("repo"));
        assert_eq!(repo_root_from(&base.join("repo")), base.join("repo"));

        // No VCS anywhere above: stay put rather than wander to /.
        let orphan = base.join("loose/dir");
        std::fs::create_dir_all(&orphan).unwrap();
        assert_eq!(repo_root_from(&orphan), orphan);

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn explicit_repo_outranks_env_and_cwd() -> Result<()> {
        let want = scratch("explicit");
        let other = scratch("explicit-env");
        let got = resolve_root_from(Some(want.clone()), Some(other), Path::new("/"))?;
        assert_eq!(got, want);
        Ok(())
    }

    #[test]
    fn env_repo_outranks_cwd() -> Result<()> {
        let want = scratch("env");
        let got = resolve_root_from(None, Some(want.clone()), Path::new("/"))?;
        assert_eq!(got, want);
        Ok(())
    }

    #[test]
    fn resolve_root_delegates_to_the_walk_up() -> Result<()> {
        // `repo_root_from` has its own test; this pins the wiring, so a future
        // edit cannot quietly go back to using the cwd verbatim.
        let root = scratch("walkup");
        std::fs::create_dir_all(root.join(".git"))?;
        std::fs::create_dir_all(root.join("src/deep"))?;

        let got = resolve_root_from(None, None, &root.join("src/deep"))?;
        assert_eq!(got, root, "a subdirectory must resolve to the repo root, not itself");

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn linked_worktree_git_file_counts_as_a_root() -> Result<()> {
        // A linked worktree has a `.git` file, not a directory, so the walk-up
        // has to test for presence rather than for a directory.
        let root = scratch("worktree");
        std::fs::write(root.join(".git"), "gitdir: /elsewhere/.git/worktrees/wt\n")?;
        std::fs::create_dir_all(root.join("src"))?;

        let got = resolve_root_from(None, None, &root.join("src"))?;
        assert_eq!(got, root, "a `.git` file is a root just as much as a `.git` directory");

        std::fs::remove_dir_all(&root).ok();
        Ok(())
    }

    #[test]
    fn rootless_cwd_is_an_error_not_a_write_to_slash() {
        // The bug this pins: a GUI host spawns `pudding serve` with a cwd of `/`,
        // the walk-up finds no VCS marker and hands back `/`, and Store::open
        // tries to create `/.pudding` on a read-only filesystem.
        let err = resolve_root_from(None, None, Path::new("/")).unwrap_err().to_string();
        assert!(err.contains("no repository root"), "unhelpful error: {err}");
        assert!(err.contains("PUDDING_REPO"), "error must name the way out: {err}");
    }
}
