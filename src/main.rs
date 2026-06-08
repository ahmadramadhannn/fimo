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

fn main() -> Result<()> {
    let args = Args::parse();

    let parse_opt_date = |opt: &Option<String>| -> Result<Option<SystemTime>> {
        if let Some(s) = opt {
            if let Some(d) = parse_date(s) {
                Ok(Some(d))
            } else {
                anyhow::bail!("Failed to parse date: {}", s);
            }
        } else {
            Ok(None)
        }
    };

    let last_commit_since = parse_opt_date(&args.last_commit_since)?;
    let last_commit_until = parse_opt_date(&args.last_commit_until)?;
    let initial_commit_since = parse_opt_date(&args.initial_commit_since)?;
    let initial_commit_until = parse_opt_date(&args.initial_commit_until)?;
    let created_since = parse_opt_date(&args.created_since)?;
    let created_until = parse_opt_date(&args.created_until)?;

    // Set up terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Create app state
    let mut app = App::new(args.path.clone());

    // Channel for background project discovery
    let (tx, rx) = mpsc::channel();
    let search_path = args.path.clone();
    let no_excluded = args.no_excluded;
    let language_filter = args.language.clone();
    let bare_mode = args.bare;

    thread::spawn(move || {
        let mut seen_paths = HashSet::new();
        let mut bare_candidates: Vec<Project> = Vec::new();

        let walker = WalkDir::new(&search_path).into_iter().filter_entry(|e| {
            if no_excluded {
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
                if let Some(filename) = entry.file_name().to_str() {
                    if let Some(project) = detect_project(entry.path(), filename) {
                        if let Some(since) = created_since {
                            if project.creation_date < since { continue; }
                        }
                        if let Some(until) = created_until {
                            if project.creation_date > until { continue; }
                        }
                        if let Some(since) = last_commit_since {
                            if project.last_commit_date.map_or(true, |d| d < since) { continue; }
                        }
                        if let Some(until) = last_commit_until {
                            if project.last_commit_date.map_or(true, |d| d > until) { continue; }
                        }
                        if let Some(since) = initial_commit_since {
                            if project.initial_commit_date.map_or(true, |d| d < since) { continue; }
                        }
                        if let Some(until) = initial_commit_until {
                            if project.initial_commit_date.map_or(true, |d| d > until) { continue; }
                        }

                        if let Some(ref lang) = language_filter {
                            if project.language != lang.to_lowercase() {
                                continue;
                            }
                        }
                        if seen_paths.insert(project.path.clone()) {
                            if tx.send(Some(project)).is_err() {
                                break;
                            }
                        }
                    }
                    if bare_mode {
                        if let Some(project) = detect_bare_project(entry.path(), filename) {
                            let mut skip = false;
                            if let Some(since) = created_since {
                                if project.creation_date < since { skip = true; }
                            }
                            if let Some(until) = created_until {
                                if project.creation_date > until { skip = true; }
                            }
                            if let Some(since) = last_commit_since {
                                if project.last_commit_date.map_or(true, |d| d < since) { skip = true; }
                            }
                            if let Some(until) = last_commit_until {
                                if project.last_commit_date.map_or(true, |d| d > until) { skip = true; }
                            }
                            if let Some(since) = initial_commit_since {
                                if project.initial_commit_date.map_or(true, |d| d < since) { skip = true; }
                            }
                            if let Some(until) = initial_commit_until {
                                if project.initial_commit_date.map_or(true, |d| d > until) { skip = true; }
                            }

                            if !skip {
                                bare_candidates.push(project);
                            }
                        }
                    }
                }
            } else if bare_mode && entry.file_type().is_dir() {
                // Check for .git directory to detect bare git repos
                if entry.file_name() == ".git" {
                    if let Some(project_path) = entry.path().parent() {
                        let project_path_str = project_path.to_string_lossy().to_string();
                        if !seen_paths.contains(&project_path_str) {
                            let project_name = project_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("unknown")
                                .to_string();

                            let creation_date = get_folder_creation_date(project_path);
                            let last_commit_date = get_last_commit_date(project_path);
                            let initial_commit_date = get_initial_commit_date(project_path);
                            let last_commit_message = get_last_commit_message(project_path);

                            let mut skip = false;
                            if let Some(since) = created_since {
                                if creation_date < since { skip = true; }
                            }
                            if let Some(until) = created_until {
                                if creation_date > until { skip = true; }
                            }
                            if let Some(since) = last_commit_since {
                                if last_commit_date.map_or(true, |d| d < since) { skip = true; }
                            }
                            if let Some(until) = last_commit_until {
                                if last_commit_date.map_or(true, |d| d > until) { skip = true; }
                            }
                            if let Some(since) = initial_commit_since {
                                if initial_commit_date.map_or(true, |d| d < since) { skip = true; }
                            }
                            if let Some(until) = initial_commit_until {
                                if initial_commit_date.map_or(true, |d| d > until) { skip = true; }
                            }

                            if !skip {
                                bare_candidates.push(Project {
                                    name: project_name,
                                    path: project_path_str,
                                    language: "unknown".to_string(),
                                    creation_date,
                                    last_commit_date,
                                    initial_commit_date,
                                    last_commit_message,
                                });
                            }
                        }
                    }
                }
            }
        }

        // Send bare candidates that weren't already found by regular markers
        if bare_mode {
            for project in bare_candidates {
                if seen_paths.insert(project.path.clone()) {
                    if let Some(ref lang) = language_filter {
                        if project.language != lang.to_lowercase() && lang.to_lowercase() != "unknown" {
                            // Allow bare projects to pass if no language filter,
                            // or if filter matches the bare project's language
                            // For .git "unknown" projects, only show when no filter or "unknown" filter
                            continue;
                        }
                    }
                    if tx.send(Some(project)).is_err() {
                        break;
                    }
                }
            }
        }

        let _ = tx.send(None); // Sentinel for "done"
    });

    let res = run_app(&mut terminal, &mut app, rx);

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Ok(Some(project)) = res {
        // Clear terminal after exit
        print!("\x1B[2J\x1B[1;1H");
        
        // Output the path for potential shell usage
        println!("{}", project.path);
        
        // Copy to clipboard if possible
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
