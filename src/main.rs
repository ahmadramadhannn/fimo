use anyhow::Result;
use clap::Parser;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use ratatui::{
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame, Terminal,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io,
    path::Path,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime},
};
use chrono::{DateTime, Local};
use walkdir::WalkDir;

/// Directories to skip during search
const EXCLUDED_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "crates",
    ".git",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".idea",
    ".vscode",
    "bin",
    "obj",
    "packages",
    ".dart_tool",
    ".pub-cache",
    "_build",
    ".cargo",
    ".rustup",
    ".antigravity",
    ".cache",
    ".local",
];

/// Project type definition with its marker file
struct ProjectType {
    name: &'static str,
    marker: &'static str,
}

const PROJECT_TYPES: &[ProjectType] = &[
    ProjectType {
        name: "rust",
        marker: "Cargo.toml",
    },
    ProjectType {
        name: "go",
        marker: "go.mod",
    },
    ProjectType {
        name: "node",
        marker: "package.json",
    },
    ProjectType {
        name: "python",
        marker: "pyproject.toml",
    },
    ProjectType {
        name: "python",
        marker: "requirements.txt",
    },
    ProjectType {
        name: "python",
        marker: "setup.py",
    },
    ProjectType {
        name: "flutter",
        marker: "pubspec.yaml",
    },
    ProjectType {
        name: "ruby",
        marker: "Gemfile",
    },
    ProjectType {
        name: "php",
        marker: "composer.json",
    },
    ProjectType {
        name: "java",
        marker: "pom.xml",
    },
    ProjectType {
        name: "java",
        marker: "build.gradle",
    },
    ProjectType {
        name: "dotnet",
        marker: "*.csproj",
    },
    ProjectType {
        name: "dotnet",
        marker: "*.sln",
    },
    ProjectType {
        name: "elixir",
        marker: "mix.exs",
    },
    ProjectType {
        name: "zig",
        marker: "build.zig",
    },
    ProjectType {
        name: "ocaml",
        marker: "dune-project",
    },
];

#[derive(Debug, Clone)]
struct Project {
    name: String,
    path: String,
    language: String,
    creation_date: SystemTime,
    last_commit_date: Option<SystemTime>,
    last_commit_message: String,
}

impl Project {
    fn language_icon(&self) -> &str {
        match self.language.as_str() {
            "rust" => "🦀",
            "go" => "🐹",
            "python" => "🐍",
            "node" => "⬢",
            "java" => "☕",
            "dotnet" => "🟦",
            "php" => "🐘",
            "ruby" => "💎",
            "flutter" => "🐦",
            "cpp" => "⚙️",
            "csharp" => "🔷",
            "elixir" => "💧",
            "zig" => "⚡",
            _ => "📦",
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "fimo")]
#[command(version, about = "Find projects by language in your directories")]
struct Args {
    /// Language/framework to search for (e.g., rust, go, node, python)
    /// Leave empty to show all projects
    #[arg(short, long)]
    language: Option<String>,

    /// Path to directory to search
    /// Defaults to current directory
    #[arg(short, long, default_value = ".")]
    path: String,

    /// Search without excluding common directories (node_modules, target, .git, etc.)
    #[arg(long)]
    no_excluded: bool,
}

fn should_skip_dir(dir_name: &str) -> bool {
    EXCLUDED_DIRS.iter().any(|excluded| *excluded == dir_name)
}

fn get_folder_creation_date(path: &Path) -> SystemTime {
    match fs::metadata(path) {
        Ok(metadata) => {
            // Try to get created time, fall back to modified time on systems that don't support created
            metadata.created()
                .or_else(|_| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH)
        }
        Err(_) => SystemTime::UNIX_EPOCH,
    }
}

fn get_last_commit_date(path: &Path) -> Option<SystemTime> {
    let output = Command::new("git")
        .args(["-C", &path.to_string_lossy(), "log", "-1", "--pretty=%ct"])
        .output();
    
    match output {
        Ok(output) => {
            if output.status.success() {
                let timestamp_str = String::from_utf8_lossy(&output.stdout);
                let timestamp_str = timestamp_str.trim();
                timestamp_str.parse::<i64>().ok().map(|ts| {
                    SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)
                })
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

fn get_last_commit_message(path: &Path) -> String {
    let output = Command::new("git")
        .args(["-C", &path.to_string_lossy(), "log", "-1", "--pretty=%s"])
        .output();
    
    match output {
        Ok(output) => {
            if output.status.success() {
                let message = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if message.len() > 25 {
                    format!("{}...", &message[..22])
                } else {
                    message
                }
            } else {
                String::new()
            }
        }
        Err(_) => String::new(),
    }
}

fn format_time_ago(time: SystemTime) -> String {
    match SystemTime::now().duration_since(time) {
        Ok(duration) => {
            let days = duration.as_secs() / 86400;
            if days == 0 {
                "today".to_string()
            } else if days < 7 {
                format!("{}d ago", days)
            } else if days < 30 {
                format!("{}w ago", days / 7)
            } else if days < 365 {
                format!("{}mo ago", days / 30)
            } else {
                format!("{}y ago", days / 365)
            }
        }
        Err(_) => "unknown".to_string(),
    }
}

fn format_date(time: SystemTime) -> String {
    let datetime: DateTime<Local> = time.into();
    datetime.format("%Y-%m-%d %H:%M").to_string()
}

fn detect_project(path: &Path, filename: &str) -> Option<Project> {
    for pt in PROJECT_TYPES {
        let matches = if pt.marker.starts_with('*') {
            let ext = &pt.marker[1..];
            filename.ends_with(ext)
        } else {
            filename == pt.marker
        };

        if matches {
            let project_path = path.parent()?;
            let project_name = project_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();

            let creation_date = get_folder_creation_date(project_path);
            let last_commit_date = get_last_commit_date(project_path);
            let last_commit_message = get_last_commit_message(project_path);

            return Some(Project {
                name: project_name,
                path: project_path.to_string_lossy().to_string(),
                language: pt.name.to_string(),
                creation_date,
                last_commit_date,
                last_commit_message,
            });
        }
    }
    None
}

struct App {
    all_projects: Vec<Project>,
    filtered_projects: Vec<(i64, Project)>,
    list_state: ListState,
    input: String,
    search_path: String,
    searching_complete: bool,
    language_filter: Option<String>,
    language_counts: HashMap<String, usize>,
    language_mode: bool,
    language_input: String,
}

impl App {
    fn new(search_path: String) -> App {
        App {
            all_projects: Vec::new(),
            filtered_projects: Vec::new(),
            list_state: ListState::default(),
            input: String::new(),
            search_path,
            searching_complete: false,
            language_filter: None,
            language_counts: HashMap::new(),
            language_mode: false,
            language_input: String::new(),
        }
    }

    fn update_filter(&mut self) {
        let matcher = SkimMatcherV2::default();
        let projects: Vec<&Project> = if let Some(ref lang) = self.language_filter {
            self.all_projects.iter().filter(|p| &p.language == lang).collect()
        } else {
            self.all_projects.iter().collect()
        };

        if self.input.is_empty() {
            self.filtered_projects = projects
                .into_iter()
                .cloned()
                .enumerate()
                .map(|(i, p)| (-(i as i64), p)) // Keep original order if no input
                .collect();
        } else {
            let mut matches: Vec<(i64, Project)> = projects
                .into_iter()
                .filter_map(|p| {
                    let score = matcher.fuzzy_match(&p.name, &self.input)?;
                    Some((score, p.clone()))
                })
                .collect();
            matches.sort_by(|a, b| b.0.cmp(&a.0));
            self.filtered_projects = matches;
        }

        if self.filtered_projects.is_empty() {
            self.list_state.select(None);
        } else {
            let current_selected = self.list_state.selected().unwrap_or(0);
            if current_selected >= self.filtered_projects.len() {
                self.list_state.select(Some(self.filtered_projects.len().saturating_sub(1)));
            } else {
                self.list_state.select(Some(current_selected));
            }
        }
    }

    fn toggle_language_mode(&mut self) {
        self.language_mode = !self.language_mode;
        if self.language_mode {
            self.language_input = self.language_filter.clone().unwrap_or_default();
        } else {
            self.language_filter = if self.language_input.is_empty() {
                None
            } else {
                Some(self.language_input.clone())
            };
            self.language_input.clear();
        }
        self.update_filter();
    }

    fn next(&mut self) {
        if self.filtered_projects.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i >= self.filtered_projects.len() - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered_projects.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                if i == 0 {
                    self.filtered_projects.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.list_state.select(Some(i));
    }

}

fn main() -> Result<()> {
    let args = Args::parse();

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

    thread::spawn(move || {
        let mut seen_paths = HashSet::new();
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

fn run_app<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    rx: mpsc::Receiver<Option<Project>>,
) -> Result<Option<Project>> 
where
    B::Error: std::error::Error + Send + Sync + 'static,
{
    let tick_rate = Duration::from_millis(16); // ~60fps for smooth updates
    let mut last_tick = Instant::now();

    loop {
        terminal.draw(|f| ui(f, app))?;

        // Process new projects from background thread
        let mut got_new = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Some(project) => {
                    *app.language_counts.entry(project.language.clone()).or_insert(0) += 1;
                    app.all_projects.push(project);
                    got_new = true;
                }
                None => {
                    app.searching_complete = true;
                }
            }
        }
        if got_new {
            app.update_filter();
        }

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Esc => {
                            if app.language_mode {
                                app.toggle_language_mode();
                            } else {
                                return Ok(None);
                            }
                        }
                        KeyCode::Char('q') | KeyCode::Char('Q') => return Ok(None),
                        KeyCode::Enter => {
                            if app.language_mode {
                                app.toggle_language_mode();
                            } else if let Some(i) = app.list_state.selected() {
                                if let Some((_, project)) = app.filtered_projects.get(i) {
                                    return Ok(Some(project.clone()));
                                }
                            }
                        }
                        KeyCode::Down => app.next(),
                        KeyCode::Up => app.previous(),
                        KeyCode::Backspace => {
                            if app.language_mode {
                                app.language_input.pop();
                            } else {
                                app.input.pop();
                                app.update_filter();
                            }
                        }
                        KeyCode::Char(c) => {
                            if c == 'l' || c == 'L' {
                                app.toggle_language_mode();
                            } else if app.language_mode {
                                app.language_input.push(c);
                            } else {
                                app.input.push(c);
                                app.update_filter();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if last_tick.elapsed() >= tick_rate {
            last_tick = Instant::now();
        }
    }
}

fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(f.area());

    // List of projects
    let items: Vec<ListItem> = app
        .filtered_projects
        .iter()
        .map(|(_, p)| {
            let created_str = format!("📁 {}", format_time_ago(p.creation_date));
            
            let last_commit_str = if let Some(commit_date) = p.last_commit_date {
                let date_str = format_date(commit_date);
                if p.last_commit_message.is_empty() {
                    format!("🔧 {}", date_str)
                } else {
                    format!("🔧 {} {}", date_str, p.last_commit_message)
                }
            } else {
                "not git repo".to_string()
            };
            
            let content = Line::from(vec![
                Span::styled(format!(" {} ", p.language_icon()), Style::default()),
                Span::styled(format!("{:<20}", p.name), Style::default().add_modifier(Modifier::BOLD)),
                Span::styled(format!("  {:<12}", created_str), Style::default().fg(Color::Cyan)),
                Span::styled(format!("  {}", last_commit_str), Style::default().fg(Color::DarkGray)),
            ]);
            ListItem::new(content)
        })
        .collect();

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(" Projects "))
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(40, 40, 40))
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(">> ");

    f.render_stateful_widget(list, chunks[0], &mut app.list_state);

    // Search bar
    let status = if app.searching_complete {
        let mut lang_breakdown: Vec<_> = app
            .language_counts
            .iter()
            .map(|(lang, count)| format!("{}: {}", lang, count))
            .collect();
        lang_breakdown.sort();
        let breakdown_str = if lang_breakdown.is_empty() {
            format!("{} projects", app.all_projects.len())
        } else {
            format!(
                "{} projects ({})",
                app.all_projects.len(),
                lang_breakdown.join(", ")
            )
        };
        breakdown_str
    } else {
        format!("Searching... {} found", app.all_projects.len())
    };

    let filter_indicator = if let Some(ref lang) = app.language_filter {
        format!(" [Filter: {}]", lang)
    } else {
        String::new()
    };

    let search_block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Search in {} ( {}{} ) ", app.search_path, status, filter_indicator));
    
    let search_text = if app.language_mode {
        Paragraph::new(Line::from(vec![
            Span::styled("Filter: ", Style::default().fg(Color::Yellow)),
            Span::raw(&app.language_input),
        ]))
        .block(search_block)
    } else {
        Paragraph::new(Line::from(vec![
            Span::styled("> ", Style::default().fg(Color::Yellow)),
            Span::raw(&app.input),
        ]))
        .block(search_block)
    };
    
    f.render_widget(search_text, chunks[1]);

    // Footer / Help
    let help_text = if app.language_mode {
        "Enter: Apply Filter | Esc: Cancel | Type language name"
    } else {
        "Up/Down: Navigate | Enter: Select | Esc/q: Quit | l: Filter by Language | Type to Filter"
    };
    let help_text = Paragraph::new(help_text)
        .block(Block::default().borders(Borders::ALL))
        .style(Style::default().fg(Color::Cyan));
    f.render_widget(help_text, chunks[2]);
}
