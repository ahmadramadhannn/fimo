mod args;
mod ui;

use anyhow::Result;
use clap::Parser;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use fimo_core::discovery::spawn_discovery;
use fimo_core::filters::{DateFilters, DiscoveryConfig};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{io, process::Command, sync::mpsc};

use crate::args::Args;
use crate::ui::{run_app, App};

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

// ── Application entry ─────────────────────────────────────────────────────────

fn run(args: Args) -> Result<()> {
    let filters = DateFilters::new(
        args.created_since.as_ref(),
        args.created_until.as_ref(),
        args.last_commit_since.as_ref(),
        args.last_commit_until.as_ref(),
        args.initial_commit_since.as_ref(),
        args.initial_commit_until.as_ref(),
    )?;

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
