mod chunk;
mod index;
mod lang;
mod mcp;
mod search;
mod store;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

use crate::index::{index_repo, IndexOptions};
use crate::search::{pack, search, SearchOptions};
use crate::store::Store;

#[derive(Parser)]
#[command(name = "pudding", version, about = "A repo-agnostic code context engine")]
struct Cli {
    /// Repository root (defaults to the current directory).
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
    Status,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let root = match cli.repo {
        Some(p) => p.canonicalize()?,
        None => std::env::current_dir()?,
    };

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

        Command::Status => {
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
