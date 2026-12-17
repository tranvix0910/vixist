//! `vx`: the Vixist command line interface.

use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::sync::mpsc;

use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use vixist_core::scan::{self, ScanEvent, ScanOpts, ScanSummary};
use vixist_core::settings::Settings;
use vixist_core::{stale, Artifact, Provider};

#[derive(Parser)]
#[command(
    name = "vx",
    version,
    about = "See what packages and build artifacts use your disk"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan folders for project artifacts (node_modules, target, .venv, ...).
    Scan {
        /// Folders to scan. Default: current directory.
        paths: Vec<PathBuf>,
        /// Print JSON instead of a table.
        #[arg(long)]
        json: bool,
        /// Only show artifacts from these provider ids (e.g. npm, cargo).
        #[arg(long = "provider")]
        providers: Vec<String>,
        /// Hide artifacts smaller than this (e.g. 500M, 1G, 2048).
        #[arg(long, value_parser = parse_size)]
        min_size: Option<u64>,
        /// Mark projects unused for this many days as stale. Default: settings (90).
        #[arg(long)]
        stale_days: Option<u64>,
    },
    /// List global packages and package manager caches.
    List {
        #[arg(long)]
        json: bool,
        #[arg(long = "provider")]
        providers: Vec<String>,
    },
    /// Clean artifacts (moves to Trash unless --permanent).
    Clean {
        /// Artifact paths to remove. Must be paths Vixist detected.
        paths: Vec<PathBuf>,
        /// Show what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Delete permanently instead of moving to Trash.
        #[arg(long)]
        permanent: bool,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Scan {
            paths,
            json,
            providers,
            min_size,
            stale_days,
        } => {
            let settings = load_settings()?;
            let providers = pick_providers(&providers)?;
            let roots = if paths.is_empty() {
                vec![std::env::current_dir()?]
            } else {
                paths
                    .iter()
                    .map(std::path::absolute)
                    .collect::<io::Result<_>>()?
            };
            let opts = ScanOpts {
                ignore: settings.ignore.clone(),
            };
            let (mut found, summary) = run_scan(&roots, &providers, &opts);
            stale::mark_stale(&mut found, stale_days.unwrap_or(settings.stale_days));
            found.retain(|a| a.size >= min_size.unwrap_or(0));
            print_artifacts(&mut found, json)?;
            eprintln!(
                "{} artifacts, {} in {} dirs ({} ms, {} errors)",
                summary.artifacts,
                human_size(summary.bytes),
                summary.dirs_seen,
                summary.elapsed_ms,
                summary.errors
            );
        }
        Command::List { .. } => eprintln!("vx list: not implemented yet"),
        Command::Clean { .. } => eprintln!("vx clean: not implemented yet"),
    }
    Ok(())
}

fn load_settings() -> anyhow::Result<Settings> {
    match Settings::default_path() {
        Some(p) => Settings::load(&p).with_context(|| format!("reading {}", p.display())),
        None => Ok(Settings::default()),
    }
}

/// All providers, or only those with the given ids (unknown ids are an error).
fn pick_providers(ids: &[String]) -> anyhow::Result<Vec<Box<dyn Provider>>> {
    let all = vixist_providers::all();
    if let Some(bad) = ids.iter().find(|id| !all.iter().any(|p| p.id() == *id)) {
        let known: Vec<_> = all.iter().map(|p| p.id()).collect();
        bail!("unknown provider {bad:?}; known: {}", known.join(", "));
    }
    Ok(all
        .into_iter()
        .filter(|p| ids.is_empty() || ids.iter().any(|id| id == p.id()))
        .collect())
}

/// Run the scan on a worker thread, showing a live counter on stderr when it is a terminal.
fn run_scan(
    roots: &[PathBuf],
    providers: &[Box<dyn Provider>],
    opts: &ScanOpts,
) -> (Vec<Artifact>, ScanSummary) {
    let tty = io::stderr().is_terminal();
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|s| {
        let worker = s.spawn(move || scan::scan(roots, providers, opts, &tx));
        let mut found = Vec::new();
        // Ends when the worker drops `tx`.
        for ev in rx {
            match ev {
                ScanEvent::Found(a) => found.push(a),
                ScanEvent::Progress { dirs_seen, bytes } if tty => {
                    let msg = format!("scanning: {dirs_seen} dirs, {} found", human_size(bytes));
                    // Pad instead of ANSI clear-line so old Windows consoles render it too.
                    eprint!("\r{msg:<60}")
                }
                _ => {}
            }
        }
        if tty {
            eprint!("\r{:<60}\r", "");
        }
        (found, worker.join().expect("scan thread panicked"))
    })
}

/// Print artifacts sorted by size (largest first) as a table or JSON.
fn print_artifacts(arts: &mut [Artifact], json: bool) -> anyhow::Result<()> {
    arts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    if json {
        println!("{}", serde_json::to_string_pretty(arts)?);
    } else {
        print!("{}", table(arts));
    }
    Ok(())
}

fn table(arts: &[Artifact]) -> String {
    let rows: Vec<[String; 5]> = arts
        .iter()
        .map(|a| {
            [
                human_size(a.size),
                a.provider.clone(),
                a.name.clone(),
                if a.stale { "stale" } else { "" }.into(),
                a.path.display().to_string(),
            ]
        })
        .collect();
    let header = ["SIZE", "PROVIDER", "NAME", "STALE", "PATH"].map(String::from);
    let mut w = [0; 5];
    for r in std::iter::once(&header).chain(&rows) {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let mut out = String::new();
    for r in std::iter::once(&header).chain(&rows) {
        let line = format!(
            "{:>w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {}",
            r[0],
            r[1],
            r[2],
            r[3],
            r[4],
            w0 = w[0],
            w1 = w[1],
            w2 = w[2],
            w3 = w[3]
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// `1536` -> `1.5 KB` (binary units).
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// Parse `2048`, `500K`, `1.5G`, `10MB` (binary units, case-insensitive).
fn parse_size(s: &str) -> Result<u64, String> {
    let up = s.trim().to_ascii_uppercase();
    let t = up.strip_suffix('B').unwrap_or(&up);
    let (num, shift) = match t.chars().last() {
        Some('K') => (&t[..t.len() - 1], 10),
        Some('M') => (&t[..t.len() - 1], 20),
        Some('G') => (&t[..t.len() - 1], 30),
        Some('T') => (&t[..t.len() - 1], 40),
        _ => (t, 0),
    };
    match num.trim().parse::<f64>() {
        Ok(n) if n.is_finite() && n >= 0.0 => Ok((n * (1u64 << shift) as f64) as u64),
        _ => Err(format!("invalid size {s:?} (examples: 2048, 500M, 1.5G)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vixist_core::{ArtifactKind, Scope};

    fn art(path: &str, provider: &str, size: u64) -> Artifact {
        Artifact {
            provider: provider.into(),
            name: "node_modules".into(),
            version: None,
            path: PathBuf::from(path),
            scope: Scope::Project(PathBuf::from("/p")),
            kind: ArtifactKind::Dependencies,
            size,
            last_used: None,
            stale: false,
        }
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        super::Cli::command().debug_assert();
    }

    #[test]
    fn sizes_parse_and_format() {
        assert_eq!(parse_size("2048"), Ok(2048));
        assert_eq!(parse_size("500k"), Ok(500 << 10));
        assert_eq!(parse_size("1.5G"), Ok(3 << 29));
        assert_eq!(parse_size("10MB"), Ok(10 << 20));
        assert!(parse_size("abc").is_err());
        assert!(parse_size("-1").is_err());
        assert!(parse_size("inf").is_err());
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(3 << 29), "1.5 GB");
    }

    #[test]
    fn table_is_sorted_by_size_and_aligned() {
        let mut arts = vec![art("/a", "npm", 10), art("/b", "cargo", 4096)];
        arts[0].stale = true;
        print_artifacts(&mut arts, false).unwrap();
        assert_eq!(arts[0].path, PathBuf::from("/b"));
        let t = table(&arts);
        let lines: Vec<_> = t.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("  SIZE  PROVIDER"));
        assert!(lines[1].starts_with("4.0 KB  cargo"));
        assert!(lines[2].contains("stale") && lines[2].ends_with("/a"));
    }

    #[test]
    fn unknown_provider_is_rejected() {
        assert!(pick_providers(&["nope".into()]).is_err());
        let picked = pick_providers(&["npm".into()]).unwrap();
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].id(), "npm");
        assert_eq!(
            pick_providers(&[]).unwrap().len(),
            vixist_providers::all().len()
        );
    }
}
