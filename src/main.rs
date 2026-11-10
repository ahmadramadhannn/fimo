mod args;
mod project;
mod ui;
mod utils;

use anyhow::Result;
use clap::Parser;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{
    collections::HashSet,
    io,
    process::Command,
    sync::mpsc,
    thread,
    time::SystemTime,
};
use walkdir::WalkDir;

use crate::args::Args;
use crate::project::{detect_bare_project, detect_project, Project};
use crate::ui::{run_app, App};
use crate::utils::{
    get_folder_creation_date, get_initial_commit_date, get_last_commit_date,
    get_last_commit_message, parse_date, should_skip_dir,
};

// ── Configuration ─────────────────────────────────────────────────────────────

/// Parsed date-range filters derived from CLI arguments.
struct DateFilters {
    created_since: Option<SystemTime>,
    created_until: Option<SystemTime>,
    last_commit_since: Option<SystemTime>,
    last_commit_until: Option<SystemTime>,
    initial_commit_since: Option<SystemTime>,
    initial_commit_until: Option<SystemTime>,
}

impl DateFilters {
    fn from_args(args: &Args) -> Result<Self> {
        Ok(Self {
            created_since: parse_opt_date(&args.created_since)?,
            created_until: parse_opt_date(&args.created_until)?,
            last_commit_since: parse_opt_date(&args.last_commit_since)?,
            last_commit_until: parse_opt_date(&args.last_commit_until)?,
            initial_commit_since: parse_opt_date(&args.initial_commit_since)?,
            initial_commit_until: parse_opt_date(&args.initial_commit_until)?,
        })
    }
}

/// Configuration for the background discovery thread.
struct DiscoveryConfig {
    search_path: String,
    no_excluded: bool,
    language_filter: Option<String>,
    bare_mode: bool,
    filters: DateFilters,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn parse_opt_date(opt: &Option<String>) -> Result<Option<SystemTime>> {
    match opt {
        None => Ok(None),
        Some(s) => parse_date(s)
            .map(Some)
            .ok_or_else(|| anyhow::anyhow!("Failed to parse date: {}", s)),
    }
}

/// Returns `true` when a project's dates all satisfy every active filter bound.
fn passes_date_filters(project: &Project, f: &DateFilters) -> bool {
    if f.created_since.is_some_and(|s| project.creation_date < s) {
        return false;
    }
    if f.created_until.is_some_and(|u| project.creation_date > u) {
        return false;
    }
    if f.last_commit_since
        .is_some_and(|s| project.last_commit_date.map_or(true, |d| d < s))
    {
        return false;
    }
    if f.last_commit_until
        .is_some_and(|u| project.last_commit_date.map_or(true, |d| d > u))
    {
        return false;
    }
    if f.initial_commit_since
        .is_some_and(|s| project.initial_commit_date.map_or(true, |d| d < s))
    {
        return false;
    }
    if f.initial_commit_until
        .is_some_and(|u| project.initial_commit_date.map_or(true, |d| d > u))
    {
        return false;
    }
    true
}

// ── Terminal lifecycle ────────────────────────────────────────────────────────

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> Result<()> {
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    Ok(())
}

// ── Background discovery ──────────────────────────────────────────────────────

fn spawn_discovery(cfg: DiscoveryConfig, tx: mpsc::Sender<Option<Project>>) {
    thread::spawn(move || {
        let mut seen_paths = HashSet::new();
        let mut bare_candidates: Vec<Project> = Vec::new();

        let walker = WalkDir::new(&cfg.search_path)
            .into_iter()
            .filter_entry(|e| {
                if cfg.no_excluded {
                    return true;
                }
                if e.file_type().is_dir() {
                    if let Some(name) = e.file_name().to_str() {
                        return !should_skip_dir(name);
                    }
                }
                true
            });

        for entry in walker.filter_map(|e| e.ok()) {
            if entry.file_type().is_file() {
                let Some(filename) = entry.file_name().to_str() else {
                    continue;
                };

                if let Some(project) = detect_project(entry.path(), filename) {
                    if passes_date_filters(&project, &cfg.filters) {
                        if let Some(ref lang) = cfg.language_filter {
                            if project.language != lang.to_lowercase() {
                                continue;
                            }
                        }
                        if seen_paths.insert(project.path.clone()) && tx.send(Some(project)).is_err() {
                            return;
                        }
                    }
                }

                if cfg.bare_mode {
                    if let Some(project) = detect_bare_project(entry.path(), filename) {
                        if passes_date_filters(&project, &cfg.filters) {
                            bare_candidates.push(project);
                        }
                    }
                }
            } else if cfg.bare_mode
                && entry.file_type().is_dir()
                && entry.file_name() == ".git"
            {
                if let Some(project_path) = entry.path().parent() {
                    let project_path_str = project_path.to_string_lossy().to_string();
                    if !seen_paths.contains(&project_path_str) {
                        let project = Project {
                            name: project_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("unknown")
                                .to_string(),
                            path: project_path_str,
                            language: "unknown".to_string(),
                            creation_date: get_folder_creation_date(project_path),
                            last_commit_date: get_last_commit_date(project_path),
                            initial_commit_date: get_initial_commit_date(project_path),
                            last_commit_message: get_last_commit_message(project_path),
                        };
                        if passes_date_filters(&project, &cfg.filters) {
                            bare_candidates.push(project);
                        }
                    }
                }
            }
        }

        // Send bare candidates not already covered by a language-marker project.
        for project in bare_candidates {
            if seen_paths.insert(project.path.clone()) {
                if let Some(ref lang) = cfg.language_filter {
                    if project.language != lang.to_lowercase() && lang.to_lowercase() != "unknown" {
                        continue;
                    }
                }
                if tx.send(Some(project)).is_err() {
                    return;
                }
            }
        }

        let _ = tx.send(None); // sentinel: discovery complete
    });
}

// ── Application entry ─────────────────────────────────────────────────────────

fn run(args: Args) -> Result<()> {
    let filters = DateFilters::from_args(&args)?;

    let mut terminal = setup_terminal()?;
    let mut app = App::new(args.path.clone());

    let (tx, rx) = mpsc::channel();
    spawn_discovery(
        DiscoveryConfig {
            search_path: args.path,
            no_excluded: args.no_excluded,
            language_filter: args.language,
            bare_mode: args.bare,
            filters,
        },
        tx,
    );

    let res = run_app(&mut terminal, &mut app, rx);
    restore_terminal(&mut terminal)?;

    if let Ok(Some(project)) = res {
        print!("\x1B[2J\x1B[1;1H");
        println!("{}", project.path);

        let cd_cmd = format!("cd {}", project.path);
        let _ = Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(stdin) = child.stdin.as_mut() {
                    stdin.write_all(cd_cmd.as_bytes())?;
                }
                child.wait()
            });
    }

    Ok(())
}

fn main() -> Result<()> {
    let args = Args::parse();
    run(args)
}
