//! `vx`: the Vixist command line interface.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::sync::mpsc;

use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use vixist_core::cache::ScanCache;
use vixist_core::clean::{self, CleanOpts};
use vixist_core::history;
use vixist_core::job::{self, JobEvent, JobRunner, OpRecord, Outcome};
use vixist_core::scan::{self, ScanEvent, ScanOpts, ScanSummary};
use vixist_core::settings::Settings;
use vixist_core::{
    safety, stale, Artifact, CleanCommand, OpKind, Operation, PackageManager, PackageRef, Provider,
    Safety,
};

mod elevate;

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
        /// Only show artifacts with this safety level (repeatable).
        #[arg(long = "safety", value_enum)]
        safety: Vec<SafetyArg>,
        /// Measure every artifact again instead of reusing sizes from the last scan.
        #[arg(long)]
        no_cache: bool,
    },
    /// List artifacts from the last scan, or global packages and caches with --global.
    List {
        /// List global packages and package manager caches (live, not cached).
        #[arg(long)]
        global: bool,
        #[arg(long)]
        json: bool,
        #[arg(long = "provider")]
        providers: Vec<String>,
        /// Only show artifacts with this safety level (repeatable).
        #[arg(long = "safety", value_enum)]
        safety: Vec<SafetyArg>,
    },
    /// Clean artifacts (moves to Trash unless --permanent).
    ///
    /// Candidates are the last scan results plus global packages and caches.
    /// Selectors combine: every given selector must match.
    #[command(group = clap::ArgGroup::new("selection").required(true).multiple(true))]
    Clean {
        /// Artifact paths to remove. Must be paths Vixist detected.
        #[arg(group = "selection")]
        paths: Vec<PathBuf>,
        /// Select project artifacts unused for more than this many days.
        #[arg(long, value_name = "DAYS", group = "selection")]
        stale: Option<u64>,
        /// Select artifacts from these provider ids.
        #[arg(long = "provider", group = "selection")]
        providers: Vec<String>,
        /// Select every artifact rated safe.
        #[arg(long, group = "selection")]
        safe: bool,
        /// Show what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Delete permanently instead of moving to Trash.
        #[arg(long)]
        permanent: bool,
        /// Do not ask for confirmation.
        #[arg(long, short)]
        yes: bool,
    },
    /// Install a package through its manager, e.g. `vx install npm:typescript@5.4`.
    Install {
        /// `<manager>:<name>[@version]`.
        #[arg(value_parser = parse_spec)]
        package: PackageRef,
        /// Homebrew cask instead of formula.
        #[arg(long)]
        cask: bool,
        #[arg(long, short)]
        yes: bool,
    },
    /// Uninstall a package, e.g. `vx uninstall brew:wget`.
    Uninstall {
        /// `<manager>:<name>`.
        #[arg(value_parser = parse_spec)]
        package: PackageRef,
        /// Also remove the package's data (`brew uninstall --zap`, `scoop uninstall -p`).
        #[arg(long, alias = "zap")]
        purge: bool,
        #[arg(long)]
        cask: bool,
        #[arg(long, short)]
        yes: bool,
    },
    /// List installed packages with a newer version.
    Outdated {
        /// Only this manager id (e.g. npm, brew).
        #[arg(long)]
        manager: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Upgrade one package, or every outdated package with --all.
    #[command(group = clap::ArgGroup::new("target").required(true))]
    Upgrade {
        /// `<manager>:<name>`.
        #[arg(value_parser = parse_spec, group = "target")]
        package: Option<PackageRef>,
        /// Upgrade every outdated package (of --manager when given).
        #[arg(long, group = "target")]
        all: bool,
        #[arg(long, conflicts_with = "package")]
        manager: Option<String>,
        #[arg(long)]
        cask: bool,
        #[arg(long, short)]
        yes: bool,
    },
    /// Search a manager's packages.
    Search {
        manager: String,
        query: String,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> anyhow::Result<()> {
    // `vx op elevate|run ...`: the UAC wrapper and the elevated process (see elevate.rs).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = elevate::main(&args) {
        std::process::exit(code);
    }
    let cli = Cli::parse();
    match cli.command {
        Command::Scan {
            paths,
            json,
            providers,
            min_size,
            stale_days,
            safety,
            no_cache,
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
                protected_paths: settings.protected_paths.clone(),
                known_sizes: if no_cache {
                    Default::default()
                } else {
                    cached_sizes()
                },
            };
            let (mut found, summary) = run_scan(&roots, &providers, &opts);
            stale::mark_stale(&mut found, stale_days.unwrap_or(settings.stale_days));
            // Stale changes the rating.
            safety::rate(&mut found, &settings.protected_paths);
            save_cache(&roots, &found);
            found.retain(|a| a.size >= min_size.unwrap_or(0) && keep_level(&safety, a));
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
        Command::List {
            global,
            json,
            providers,
            safety,
        } => {
            let picked = pick_providers(&providers)?;
            let protected = load_settings()?.protected_paths;
            let mut arts = if global {
                list_global(&picked, &protected)
            } else {
                load_cache(&protected)?
            };
            arts.retain(|a| picked.iter().any(|p| p.id() == a.provider) && keep_level(&safety, a));
            print_artifacts(&mut arts, json)?;
            let total: u64 = arts.iter().map(|a| a.size).sum();
            eprintln!("{} artifacts, {}", arts.len(), human_size(total));
        }
        Command::Clean {
            paths,
            stale,
            providers,
            safe,
            dry_run,
            permanent,
            yes,
        } => {
            let picked = pick_providers(&providers)?;
            let protected = load_settings()?.protected_paths;
            let mut known = load_cache(&protected)?;
            // `--safe` alone means the last scan; caches join only with --provider or paths.
            if !safe || !providers.is_empty() || !paths.is_empty() {
                known.extend(list_global(&picked, &protected));
            }
            let paths = paths
                .iter()
                .map(std::path::absolute)
                .collect::<io::Result<Vec<_>>>()?;
            let mut selected = select(known, &paths, &providers, stale)?;
            if stale.is_some() {
                safety::rate(&mut selected, &protected);
            }
            if safe {
                selected.retain(|a| a.safety == Safety::Safe);
            }
            if selected.is_empty() {
                eprintln!("nothing to clean");
                return Ok(());
            }
            let plan = clean::plan(&selected, &CleanOpts { dry_run, permanent });
            print_artifacts(&mut plan.items.clone(), false)?;
            for r in &plan.refused {
                eprintln!("skipped: {}: {}", r.path.display(), r.error);
            }
            if plan.review_count > 0 {
                eprintln!(
                    "review: {} items ({}) are slow to restore or may be in use",
                    plan.review_count,
                    human_size(plan.review_bytes)
                );
            }
            if plan.items.is_empty() {
                bail!("all {} selected items were refused", plan.refused.len());
            }
            let action = if permanent {
                "Permanently delete"
            } else {
                "Move to Trash"
            };
            let summary = format!(
                "{} {} items ({})",
                action,
                plan.items.len(),
                human_size(plan.total_bytes)
            );
            if dry_run {
                eprintln!("dry run: would {}", summary.to_lowercase());
                return Ok(());
            }
            if !yes && !confirm(&format!("{summary}?"))? {
                eprintln!("aborted");
                return Ok(());
            }
            let report = clean::execute(&plan, &picked);
            for f in &report.failed {
                eprintln!("failed: {}: {}", f.path.display(), f.error);
            }
            eprintln!(
                "cleaned {} items ({} files), freed {}",
                report.cleaned.len(),
                report.files,
                human_size(report.freed_bytes)
            );
            forget_cleaned(&report, permanent);
            if !report.failed.is_empty() {
                bail!("{} items could not be cleaned", report.failed.len());
            }
        }
        Command::Install {
            mut package,
            cask,
            yes,
        } => {
            package.cask = cask;
            return run_ops(vec![(OpKind::Install, package)], yes);
        }
        Command::Uninstall {
            mut package,
            purge,
            cask,
            yes,
        } => {
            if package.version.is_some() {
                bail!("uninstall takes no version");
            }
            package.cask = cask;
            let op = if purge {
                OpKind::Purge
            } else {
                OpKind::Uninstall
            };
            return run_ops(vec![(op, package)], yes);
        }
        Command::Outdated { manager, json } => {
            let all = vixist_providers::managers();
            let rows = outdated(&pick_managers(&all, manager.as_deref())?)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else {
                let s =
                    |r: &serde_json::Value, k: &str| r[k].as_str().unwrap_or_default().to_owned();
                for r in &rows {
                    println!(
                        "{}:{}  {} -> {}",
                        s(r, "manager"),
                        s(r, "name"),
                        s(r, "current"),
                        s(r, "latest")
                    );
                }
                eprintln!("{} outdated packages", rows.len());
            }
        }
        Command::Upgrade {
            package,
            all,
            manager,
            cask,
            yes,
        } => {
            let ops = match package {
                Some(mut p) => {
                    p.cask = cask;
                    vec![(OpKind::Upgrade, p)]
                }
                None => {
                    debug_assert!(all);
                    let ms = vixist_providers::managers();
                    let rows = outdated(&pick_managers(&ms, manager.as_deref())?)?;
                    rows.iter()
                        .map(|r| {
                            let p = PackageRef {
                                manager: r["manager"].as_str().unwrap_or_default().into(),
                                name: r["name"].as_str().unwrap_or_default().into(),
                                version: None,
                                cask: false,
                            };
                            (OpKind::Upgrade, p)
                        })
                        .collect()
                }
            };
            if ops.is_empty() {
                eprintln!("everything is up to date");
                return Ok(());
            }
            return run_ops(ops, yes);
        }
        Command::Search {
            manager,
            query,
            json,
        } => {
            let all = vixist_providers::managers();
            let m = find_manager(&all, &manager)?;
            // Managers that pass the query to their CLI check it as a name in `search`.
            vixist_core::validate::validate_query(&query)?;
            let hits = m.search(query.trim())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else {
                for h in &hits {
                    let v = h.version.as_deref().unwrap_or("");
                    let d = h.description.as_deref().unwrap_or("");
                    println!("{}  {v}  {d}", h.name);
                }
                eprintln!("{} results", hits.len());
            }
        }
    }
    Ok(())
}

/// Parse `<manager>:<name>[@version]`. A leading `@` belongs to npm scoped names. Homebrew
/// has no version pinning, and its `@` is part of versioned formulae (`openssl@3`).
fn parse_spec(s: &str) -> Result<PackageRef, String> {
    let (manager, rest) = s
        .split_once(':')
        .ok_or_else(|| format!("expected <manager>:<name>[@version], got {s:?}"))?;
    let (name, version) = match rest.rfind('@') {
        Some(i) if i > 0 && !matches!(manager, "brew" | "homebrew") => {
            (&rest[..i], Some(rest[i + 1..].to_string()))
        }
        _ => (rest, None),
    };
    let pkg = PackageRef {
        manager: manager.into(),
        name: name.into(),
        version,
        cask: false,
    };
    vixist_core::validate::validate(&pkg).map_err(|e| e.to_string())?;
    Ok(pkg)
}

fn find_manager<'a>(
    all: &'a [Box<dyn PackageManager>],
    id: &str,
) -> anyhow::Result<&'a dyn PackageManager> {
    let Some(m) = all.iter().find(|m| m.id() == id) else {
        let known: Vec<_> = all.iter().map(|m| m.id()).collect();
        bail!(
            "unknown package manager {id:?}; known: {}",
            known.join(", ")
        );
    };
    if !m.available() {
        bail!("{} is not installed", m.display_name());
    }
    Ok(m.as_ref())
}

/// The given manager, or every available one.
fn pick_managers<'a>(
    all: &'a [Box<dyn PackageManager>],
    id: Option<&str>,
) -> anyhow::Result<Vec<&'a dyn PackageManager>> {
    Ok(match id {
        Some(id) => vec![find_manager(all, id)?],
        None => all
            .iter()
            .filter(|m| m.available())
            .map(|m| m.as_ref())
            .collect(),
    })
}

/// Outdated packages of `picked`, queried in parallel. With several managers a failing one
/// only warns; a single picked manager's failure is the result, so scripts see it.
fn outdated(picked: &[&dyn PackageManager]) -> anyhow::Result<Vec<serde_json::Value>> {
    let results: Vec<_> = std::thread::scope(|s| {
        let hs: Vec<_> = picked
            .iter()
            .map(|m| (m.id(), s.spawn(|| m.outdated())))
            .collect();
        hs.into_iter().map(|(id, h)| (id, h.join())).collect()
    });
    let mut rows = Vec::new();
    for (id, r) in results {
        match r {
            Ok(Ok(list)) => rows.extend(list.into_iter().map(|o| {
                serde_json::json!({"manager": id, "name": o.name, "current": o.current, "latest": o.latest})
            })),
            Ok(Err(e)) if picked.len() == 1 => bail!("{id}: {e}"),
            Ok(Err(e)) => eprintln!("warning: {id}: {e}"),
            Err(_) => eprintln!("warning: {id}: outdated check panicked"),
        }
    }
    Ok(rows)
}

/// Validated command for `op` on `pkg`; refuses unsupported ops and protected packages.
fn build(
    all: &[Box<dyn PackageManager>],
    op: OpKind,
    pkg: &PackageRef,
) -> anyhow::Result<CleanCommand> {
    let m = find_manager(all, &pkg.manager)?;
    if !m.supports(op) {
        bail!("{} cannot {} packages", m.display_name(), op_name(op));
    }
    m.validate(pkg)?;
    if matches!(op, OpKind::Uninstall | OpKind::Purge) {
        if let Some(reason) = m.protected(pkg) {
            bail!("refusing to remove {}: {reason}", pkg.name);
        }
    }
    Ok(m.command(op, pkg)?)
}

fn op_name(op: OpKind) -> &'static str {
    match op {
        OpKind::Install => "install",
        OpKind::Uninstall => "uninstall",
        OpKind::Upgrade => "upgrade",
        OpKind::Purge => "purge",
    }
}

/// Build every command first, print them, confirm once, then run them one by one.
/// The process exits with the first failing job's exit code.
fn run_ops(ops: Vec<(OpKind, PackageRef)>, yes: bool) -> anyhow::Result<()> {
    let all = vixist_providers::managers();
    let mut planned = Vec::new();
    for (op, pkg) in ops {
        let cmd = build(&all, op, &pkg)?;
        let elevate = find_manager(&all, &pkg.manager)?.needs_elevation(op);
        planned.push((op, pkg, cmd, elevate));
    }
    for (_, _, cmd, elevate) in &planned {
        let note = if *elevate { "  (needs admin)" } else { "" };
        eprintln!("  {}{note}", job::command_line(cmd));
    }
    let question = match planned.len() {
        1 => "Run this command?".to_string(),
        n => format!("Run these {n} commands?"),
    };
    if !yes && !confirm(&question)? {
        eprintln!("aborted");
        return Ok(());
    }
    let runner = std::sync::Arc::new(JobRunner::default());
    let interrupted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        // The job runs in its own process group, so Ctrl-C reaches only vx: cancel the job
        // (kills its tree) and let run_one record the Cancelled outcome.
        let (runner, interrupted) = (runner.clone(), interrupted.clone());
        ctrlc::set_handler(move || {
            interrupted.store(true, std::sync::atomic::Ordering::SeqCst);
            runner.active().iter().for_each(|id| {
                runner.cancel(id);
            });
        })
        .context("installing the Ctrl-C handler")?;
    }
    let mut code = 0;
    for (i, (op, package, cmd, elevate)) in planned.into_iter().enumerate() {
        if interrupted.load(std::sync::atomic::Ordering::SeqCst) {
            code = 130;
            break;
        }
        // The preview shows the manager command; the runner starts it through UAC.
        let cmd = if elevate {
            elevate::elevated_command(&std::env::current_exe()?, op, &package)
        } else {
            cmd
        };
        let op = Operation {
            id: format!("cli-{}-{i}", std::process::id()),
            op,
            package,
        };
        let rec = run_one(&runner, op, cmd);
        store_record(&rec);
        let c = exit_code(&rec);
        if c != 0 {
            let why = rec.error.as_deref().unwrap_or("");
            eprintln!("failed: {} ({:?}) {why}", rec.command_line, rec.outcome);
            if code == 0 {
                code = c;
            }
        }
    }
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// Run one job, streaming its output, and return the final record.
fn run_one(runner: &JobRunner, op: Operation, cmd: CleanCommand) -> OpRecord {
    let (tx, rx) = mpsc::channel();
    let fallback = OpRecord {
        id: op.id.clone(),
        op: op.op,
        package: op.package.clone(),
        command_line: job::command_line(&cmd),
        outcome: Outcome::Failed,
        exit_code: None,
        duration_ms: 0,
        started_at: 0,
        error: Some("job ended without a result".into()),
    };
    runner.submit(op, cmd, tx);
    for ev in rx {
        match ev {
            JobEvent::Started { .. } => {}
            JobEvent::Line { stream, line, .. } => match stream {
                job::Stream::Stdout => println!("{line}"),
                job::Stream::Stderr => eprintln!("{line}"),
            },
            JobEvent::Done(rec) => return rec,
        }
    }
    fallback
}

/// Process exit code for a finished job: 0 on success, the job's own code on failure,
/// 130 when cancelled and 124 on timeout (shell conventions).
fn exit_code(rec: &OpRecord) -> i32 {
    match rec.outcome {
        Outcome::Succeeded => 0,
        Outcome::Failed => rec.exit_code.filter(|&c| c != 0).unwrap_or(1),
        Outcome::Cancelled => 130,
        Outcome::TimedOut => 124,
    }
}

/// Add the job to the operation history. A failure only warns.
fn store_record(rec: &OpRecord) {
    let res = ScanCache::default_path()
        .ok_or_else(|| anyhow::anyhow!("no data directory"))
        .and_then(|p| Ok(job::record(&ScanCache::open(&p)?, rec)?));
    if let Err(e) = res {
        eprintln!("warning: could not save operation history: {e:#}");
    }
}

fn list_global(providers: &[Box<dyn Provider>], protected: &[String]) -> Vec<Artifact> {
    let (arts, errors) = scan::list_global(providers, protected);
    for e in errors {
        eprintln!("warning: {e}");
    }
    arts
}

/// The last scan, re-rated: rows cached before ratings existed or before a settings change.
fn load_cache(protected: &[String]) -> anyhow::Result<Vec<Artifact>> {
    let Some(p) = ScanCache::default_path() else {
        return Ok(Vec::new());
    };
    if !p.exists() {
        return Ok(Vec::new());
    }
    let cache = ScanCache::open(&p).with_context(|| format!("opening {}", p.display()))?;
    let mut arts = cache.load()?;
    safety::rate(&mut arts, protected);
    Ok(arts)
}

/// Replace the cached results under `roots`. A failure only warns: the scan output is already printed.
fn save_cache(roots: &[PathBuf], arts: &[Artifact]) {
    let res = ScanCache::default_path()
        .ok_or_else(|| anyhow::anyhow!("no data directory"))
        .and_then(|p| {
            let mut c = ScanCache::open(&p)?;
            c.store(roots, arts)?;
            Ok(c.record_snapshot(history::now())?)
        });
    if let Err(e) = res {
        eprintln!("warning: could not save scan cache: {e:#}");
    }
}

/// Drop cleaned paths from the scan cache and add the clean to the usage history.
fn forget_cleaned(report: &clean::CleanReport, permanent: bool) {
    let res = ScanCache::default_path()
        .ok_or_else(|| anyhow::anyhow!("no data directory"))
        .and_then(|p| {
            let mut c = ScanCache::open(&p)?;
            report.cleaned.iter().try_for_each(|p| c.invalidate(p))?;
            c.record_clean(&history::CleanEvent::from_report(
                report,
                permanent,
                history::now(),
            ))?;
            Ok(c.record_snapshot(history::now())?)
        });
    if let Err(e) = res {
        eprintln!("warning: could not update scan cache: {e:#}");
    }
}

/// Narrow `known` artifacts by every given selector. Unknown `paths` are an error so a
/// typo never silently cleans something else.
fn select(
    mut known: Vec<Artifact>,
    paths: &[PathBuf],
    providers: &[String],
    stale_days: Option<u64>,
) -> anyhow::Result<Vec<Artifact>> {
    let mut seen = std::collections::HashSet::new();
    known.retain(|a| seen.insert(a.path.clone()));
    if let Some(p) = paths.iter().find(|p| !known.iter().any(|a| &a.path == *p)) {
        bail!(
            "{} is not a known artifact; run `vx scan` on its project first",
            p.display()
        );
    }
    if !paths.is_empty() {
        known.retain(|a| paths.contains(&a.path));
    }
    if !providers.is_empty() {
        known.retain(|a| providers.contains(&a.provider));
    }
    if let Some(days) = stale_days {
        known.iter_mut().for_each(|a| a.stale = false);
        stale::mark_stale(&mut known, days);
        known.retain(|a| a.stale);
    }
    Ok(known)
}

/// `--safety` values.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum SafetyArg {
    Safe,
    Review,
    Keep,
}

impl From<SafetyArg> for Safety {
    fn from(s: SafetyArg) -> Self {
        match s {
            SafetyArg::Safe => Safety::Safe,
            SafetyArg::Review => Safety::Review,
            SafetyArg::Keep => Safety::Keep,
        }
    }
}

/// True when no `--safety` was given or `a` has one of the given levels.
fn keep_level(levels: &[SafetyArg], a: &Artifact) -> bool {
    levels.is_empty() || levels.iter().any(|&l| Safety::from(l) == a.safety)
}

fn safety_label(s: Safety) -> &'static str {
    match s {
        Safety::Safe => "safe",
        Safety::Review => "review",
        Safety::Keep => "keep",
    }
}

/// Ask a yes/no question on stderr. Refuses when stdin is not a terminal (use --yes).
fn confirm(question: &str) -> anyhow::Result<bool> {
    if !io::stdin().is_terminal() {
        bail!("refusing to continue without confirmation; pass --yes");
    }
    eprint!("{question} [y/N] ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes"))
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

/// Sizes from the last scan; empty when there is no cache or it cannot be read.
fn cached_sizes() -> std::collections::HashMap<PathBuf, (u64, std::time::SystemTime)> {
    ScanCache::default_path()
        .filter(|p| p.exists())
        .and_then(|p| ScanCache::open(&p).and_then(|c| c.known_sizes()).ok())
        .unwrap_or_default()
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
    let rows: Vec<[String; 6]> = arts
        .iter()
        .map(|a| {
            [
                human_size(a.size),
                a.provider.clone(),
                a.name.clone(),
                safety_label(a.safety).into(),
                if a.stale { "stale" } else { "" }.into(),
                a.path.display().to_string(),
            ]
        })
        .collect();
    let header = ["SIZE", "PROVIDER", "NAME", "SAFETY", "STALE", "PATH"].map(String::from);
    let mut w = [0; 6];
    for r in std::iter::once(&header).chain(&rows) {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let mut out = String::new();
    for r in std::iter::once(&header).chain(&rows) {
        let line = format!(
            "{:>w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {}",
            r[0],
            r[1],
            r[2],
            r[3],
            r[4],
            r[5],
            w0 = w[0],
            w1 = w[1],
            w2 = w[2],
            w3 = w[3],
            w4 = w[4]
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
            safety: Default::default(),
            safety_reason: String::new(),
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
    fn select_narrows_by_every_selector() {
        let known = vec![
            art("/p/node_modules", "npm", 1),
            art("/p/target", "cargo", 2),
            art("/p/target", "cargo", 2),
        ];
        let paths = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        let pick = |p: &[&str], prov: &[&str]| {
            let prov: Vec<String> = prov.iter().map(|s| s.to_string()).collect();
            select(known.clone(), &paths(p), &prov, None).map(|v| v.len())
        };
        assert_eq!(pick(&[], &[]).unwrap(), 2, "duplicates collapse");
        assert_eq!(pick(&["/p/target"], &[]).unwrap(), 1);
        assert_eq!(pick(&[], &["npm"]).unwrap(), 1);
        assert_eq!(pick(&["/p/target"], &["npm"]).unwrap(), 0);
        assert!(pick(&["/elsewhere"], &[]).is_err());
    }

    #[test]
    fn clean_requires_a_selection() {
        use clap::Parser;
        assert!(Cli::try_parse_from(["vx", "clean"]).is_err());
        assert!(Cli::try_parse_from(["vx", "clean", "--dry-run"]).is_err());
        assert!(Cli::try_parse_from(["vx", "clean", "--stale", "30"]).is_ok());
        assert!(Cli::try_parse_from(["vx", "clean", "/x", "--yes"]).is_ok());
    }

    struct Fake;
    impl PackageManager for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }
        fn display_name(&self) -> &'static str {
            "Fake"
        }
        fn available(&self) -> bool {
            true
        }
        fn supports(&self, op: OpKind) -> bool {
            op != OpKind::Purge
        }
        fn command(&self, op: OpKind, pkg: &PackageRef) -> vixist_core::Result<CleanCommand> {
            self.validate(pkg)?;
            let mut args = vec![op_name(op).to_string(), pkg.name.clone()];
            args.extend(pkg.version.clone());
            Ok(CleanCommand {
                program: "fake".into(),
                args,
            })
        }
        fn list_installed(&self) -> vixist_core::Result<Vec<vixist_core::InstalledPackage>> {
            Ok(Vec::new())
        }
        fn outdated(&self) -> vixist_core::Result<Vec<vixist_core::Outdated>> {
            Ok(vec![vixist_core::Outdated {
                name: "a".into(),
                current: "1".into(),
                latest: "2".into(),
            }])
        }
        fn protected(&self, pkg: &PackageRef) -> Option<String> {
            (pkg.name == "fake").then(|| "needed by fake".into())
        }
    }

    #[test]
    fn specs_parse_and_validate() {
        let p = parse_spec("npm:@types/node@20.1").unwrap();
        assert_eq!(
            (p.manager.as_str(), p.name.as_str()),
            ("npm", "@types/node")
        );
        assert_eq!(p.version.as_deref(), Some("20.1"));
        let p = parse_spec("npm:@types/node").unwrap();
        assert_eq!((p.name.as_str(), p.version), ("@types/node", None));
        assert_eq!(parse_spec("brew:hello").unwrap().name, "hello");
        let p = parse_spec("brew:openssl@3").unwrap();
        assert_eq!((p.name.as_str(), p.version), ("openssl@3", None));
        for bad in [
            "hello",
            "npm:",
            "npm:--prefix=/",
            "npm:a;b",
            "npm:x@",
            "npm:x@-f",
        ] {
            assert!(parse_spec(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn package_commands_parse() {
        use clap::Parser;
        let ok = |a: &[&str]| Cli::try_parse_from(a).is_ok();
        assert!(ok(&["vx", "install", "npm:is-number", "--yes"]));
        assert!(ok(&["vx", "uninstall", "brew:wget", "--zap"]));
        assert!(ok(&["vx", "upgrade", "--all", "--manager", "npm"]));
        assert!(ok(&["vx", "upgrade", "npm:x"]));
        assert!(!ok(&["vx", "upgrade"]));
        assert!(!ok(&["vx", "upgrade", "npm:x", "--all"]));
        assert!(!ok(&["vx", "upgrade", "npm:x", "--manager", "npm"]));
        assert!(ok(&["vx", "outdated", "--json"]));
        assert!(ok(&["vx", "search", "npm", "is-number"]));
    }

    #[test]
    fn build_validates_and_refuses() {
        let all: Vec<Box<dyn PackageManager>> = vec![Box::new(Fake)];
        let pkg = parse_spec("fake:is-number@1.0").unwrap();
        let cmd = build(&all, OpKind::Install, &pkg).unwrap();
        assert_eq!(job::command_line(&cmd), "fake install is-number 1.0");
        let fake = parse_spec("fake:fake").unwrap();
        assert!(build(&all, OpKind::Uninstall, &fake).is_err());
        assert!(build(&all, OpKind::Upgrade, &fake).is_ok());
        assert!(build(&all, OpKind::Purge, &pkg).is_err());
        assert!(build(&all, OpKind::Install, &parse_spec("nope:x").unwrap()).is_err());
        let rows = outdated(&pick_managers(&all, None).unwrap()).unwrap();
        assert_eq!(
            rows,
            [serde_json::json!({"manager": "fake", "name": "a", "current": "1", "latest": "2"})]
        );
    }

    #[test]
    fn exit_codes_follow_the_job() {
        let rec = |outcome, exit_code| OpRecord {
            id: "1".into(),
            op: OpKind::Install,
            package: parse_spec("fake:x").unwrap(),
            command_line: String::new(),
            outcome,
            exit_code,
            duration_ms: 0,
            started_at: 0,
            error: None,
        };
        assert_eq!(exit_code(&rec(Outcome::Succeeded, Some(0))), 0);
        assert_eq!(exit_code(&rec(Outcome::Failed, Some(3))), 3);
        assert_eq!(exit_code(&rec(Outcome::Failed, None)), 1);
        assert_eq!(exit_code(&rec(Outcome::Cancelled, None)), 130);
        assert_eq!(exit_code(&rec(Outcome::TimedOut, None)), 124);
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
