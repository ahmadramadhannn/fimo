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
use chrono::{DateTime, Local, NaiveDate, TimeZone};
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

const BARE_PROJECT_TYPES: &[ProjectType] = &[
    ProjectType {
        name: "cpp",
        marker: "Makefile",
    },
    ProjectType {
        name: "cpp",
        marker: "CMakeLists.txt",
    },
    ProjectType {
        name: "c",
        marker: "configure",
    },
    ProjectType {
        name: "generic",
        marker: ".fimo",
    },
];

#[derive(Debug, Clone)]
struct Project {
    name: String,
    path: String,
    language: String,
    creation_date: SystemTime,
    last_commit_date: Option<SystemTime>,
    initial_commit_date: Option<SystemTime>,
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
            "c" => "🔧",
            "generic" => "📌",
            "unknown" => "❓",
            _ => "📦",
        }
    }
}

#[derive(Debug, Clone)]
enum DisplayEntry {
    Header { name: String },
    Project { score: i64, project: Project, is_grouped: bool },
}

#[derive(Parser, Debug)]
#[command(name = "fimo")]
#[command(version, about = "Find projects by language in your directories")]
#[command(after_long_help = "\
\x1b[1;33mDate Formats:\x1b[0m
  Relative:  7d (7 days ago), 3w (3 weeks ago), 2mo (2 months ago)
  ISO date:  2025-06-01       (interpreted in local time)
  RFC 3339:  2025-06-01T12:00:00Z

\x1b[1;33mExamples:\x1b[0m
  \x1b[1mShow all projects:\x1b[0m
    fimo --path ~/projects

  \x1b[1mFilter by language:\x1b[0m
    fimo --language rust --path ~/projects

  \x1b[1mProjects touched in the last 30 days:\x1b[0m
    fimo --last-commit-since 30d --path ~/projects

  \x1b[1mProjects NOT touched since 2025:\x1b[0m
    fimo --last-commit-until 2025-01-01

  \x1b[1mProjects created in the last 2 months:\x1b[0m
    fimo --created-since 2mo --path ~/projects

  \x1b[1mProjects first committed after a date:\x1b[0m
    fimo --initial-commit-since 2025-06-01

  \x1b[1mCombine filters (Rust projects touched recently):\x1b[0m
    fimo --language rust --last-commit-since 2mo --path ~/projects

  \x1b[1mInclude bare/unmanaged projects:\x1b[0m
    fimo --bare --path ~/projects
")]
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

    /// Include bare/unmanaged projects (git repos, Makefile, CMakeLists.txt, .fimo markers)
    #[arg(long)]
    bare: bool,

    /// Show projects last committed since this date
    #[arg(long)]
    last_commit_since: Option<String>,

    /// Show projects last committed until this date
    #[arg(long)]
    last_commit_until: Option<String>,

    /// Show projects initially committed since this date
    #[arg(long)]
    initial_commit_since: Option<String>,

    /// Show projects initially committed until this date
    #[arg(long)]
    initial_commit_until: Option<String>,

    /// Show projects created since this date
    #[arg(long)]
    created_since: Option<String>,

    /// Show projects created until this date
    #[arg(long)]
    created_until: Option<String>,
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

fn get_initial_commit_date(path: &Path) -> Option<SystemTime> {
    let output = Command::new("git")
        .args(["-C", &path.to_string_lossy(), "log", "--max-parents=0", "HEAD", "--format=%ct"])
        .output();
    
    match output {
        Ok(output) => {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = stdout.lines().next() {
                    let timestamp_str = first_line.trim();
                    timestamp_str.parse::<i64>().ok().map(|ts| {
                        SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)
                    })
                } else {
                    None
                }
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

fn parse_date(date_str: &str) -> Option<SystemTime> {
    if let Some(days) = date_str.strip_suffix("d") {
        if let Ok(d) = days.parse::<u64>() {
            return Some(SystemTime::now() - Duration::from_secs(d * 86400));
        }
    } else if let Some(weeks) = date_str.strip_suffix("w") {
        if let Ok(w) = weeks.parse::<u64>() {
            return Some(SystemTime::now() - Duration::from_secs(w * 7 * 86400));
        }
    } else if let Some(months) = date_str.strip_suffix("mo") {
        if let Ok(m) = months.parse::<u64>() {
            return Some(SystemTime::now() - Duration::from_secs(m * 30 * 86400));
        }
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(date_str) {
        return Some(dt.into());
    }

    if let Ok(naive_date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
        if let Some(dt) = naive_date.and_hms_opt(0, 0, 0) {
            if let Some(local_dt) = Local.from_local_datetime(&dt).single() {
                return Some(local_dt.into());
            }
        }
    }

    None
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
            let initial_commit_date = get_initial_commit_date(project_path);
            let last_commit_message = get_last_commit_message(project_path);

            return Some(Project {
                name: project_name,
                path: project_path.to_string_lossy().to_string(),
                language: pt.name.to_string(),
                creation_date,
                last_commit_date,
                initial_commit_date,
                last_commit_message,
            });
        }
    }
    None
}

fn detect_bare_project(path: &Path, filename: &str) -> Option<Project> {
    for pt in BARE_PROJECT_TYPES {
        if filename == pt.marker {
            let project_path = path.parent()?;
            let project_name = project_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();

            let creation_date = get_folder_creation_date(project_path);
            let last_commit_date = get_last_commit_date(project_path);
            let initial_commit_date = get_initial_commit_date(project_path);
            let last_commit_message = get_last_commit_message(project_path);

            return Some(Project {
                name: project_name,
                path: project_path.to_string_lossy().to_string(),
                language: pt.name.to_string(),
                creation_date,
                last_commit_date,
                initial_commit_date,
                last_commit_message,
            });
        }
    }
    None
}

struct App {
    all_projects: Vec<Project>,
    filtered_entries: Vec<DisplayEntry>,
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
            filtered_entries: Vec::new(),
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

        let mut matched_projects: Vec<(i64, Project)> = if self.input.is_empty() {
            projects.into_iter().cloned().enumerate().map(|(i, p)| (-(i as i64), p)).collect()
        } else {
            let mut matches: Vec<(i64, Project)> = projects
                .into_iter()
                .filter_map(|p| {
                    let score = matcher.fuzzy_match(&p.name, &self.input)?;
                    Some((score, p.clone()))
                })
                .collect();
            matches.sort_by(|a, b| b.0.cmp(&a.0));
            matches
        };

        // Sort by parent path for consistent tree grouping
        matched_projects.sort_by(|a, b| {
            let parent_a = Path::new(&a.1.path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let parent_b = Path::new(&b.1.path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            parent_a.cmp(&parent_b).then(a.1.name.cmp(&b.1.name))
        });

        // Count projects per parent
        let mut parent_counts: HashMap<String, usize> = HashMap::new();
        for (_, p) in &matched_projects {
            if let Some(parent) = Path::new(&p.path).parent() {
                let parent_str = parent.to_string_lossy().to_string();
                *parent_counts.entry(parent_str).or_insert(0) += 1;
            }
        }

        // Build tree entries
        let mut entries = Vec::new();
        let mut last_parent: Option<String> = None;
        for (score, p) in matched_projects {
            let parent_str = Path::new(&p.path)
                .parent()
                .map(|par| par.to_string_lossy().to_string())
                .unwrap_or_default();
            let count = parent_counts.get(&parent_str).copied().unwrap_or(0);

            if count > 1 && last_parent.as_ref() != Some(&parent_str) {
                if let Some(parent_path) = Path::new(&p.path).parent() {
                    if let Some(parent_name) = parent_path.file_name().and_then(|n| n.to_str()) {
                        entries.push(DisplayEntry::Header {
                            name: parent_name.to_string(),
                        });
                    }
                }
                last_parent = Some(parent_str);
            }
            entries.push(DisplayEntry::Project { score, project: p, is_grouped: count > 1 });
        }

        self.filtered_entries = entries;

        if self.filtered_entries.is_empty() {
            self.list_state.select(None);
        } else {
            let current_selected = self.list_state.selected().unwrap_or(0);
            if current_selected >= self.filtered_entries.len() {
                self.list_state.select(self.first_project_index());
            } else if matches!(self.filtered_entries.get(current_selected), Some(DisplayEntry::Header { .. })) {
                self.list_state.select(self.first_project_index());
            }
        }
    }

    fn first_project_index(&self) -> Option<usize> {
        self.filtered_entries.iter().position(|e| matches!(e, DisplayEntry::Project { .. }))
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
        if self.filtered_entries.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                let mut next = (i + 1) % self.filtered_entries.len();
                while matches!(self.filtered_entries[next], DisplayEntry::Header { .. }) {
                    next = (next + 1) % self.filtered_entries.len();
                    if next == i {
                        return;
                    }
                }
                next
            }
            None => self.first_project_index().unwrap_or(0),
        };
        self.list_state.select(Some(i));
    }

    fn previous(&mut self) {
        if self.filtered_entries.is_empty() {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => {
                let mut prev = if i == 0 {
                    self.filtered_entries.len() - 1
                } else {
                    i - 1
                };
                while matches!(self.filtered_entries[prev], DisplayEntry::Header { .. }) {
                    prev = if prev == 0 {
                        self.filtered_entries.len() - 1
                    } else {
                        prev - 1
                    };
                    if prev == i {
                        return;
                    }
                }
                prev
            }
            None => self.first_project_index().unwrap_or(0),
        };
        self.list_state.select(Some(i));
    }

}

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
                    app.update_filter();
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
                                if let Some(DisplayEntry::Project { project, .. }) = app.filtered_entries.get(i) {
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
        .filtered_entries
        .iter()
        .map(|entry| {
            match entry {
                DisplayEntry::Header { name } => {
                    let content = Line::from(vec![
                        Span::styled("📁 ", Style::default().fg(Color::Yellow)),
                        Span::styled(format!("{}/", name), Style::default().add_modifier(Modifier::BOLD).fg(Color::Yellow)),
                    ]);
                    ListItem::new(content)
                }
                DisplayEntry::Project { project: p, is_grouped, .. } => {
                    let indent = if *is_grouped { "    " } else { "" };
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
                        Span::raw(indent),
                        Span::styled(format!(" {} ", p.language_icon()), Style::default()),
                        Span::styled(format!("{:<25}", p.name), Style::default().add_modifier(Modifier::BOLD)),
                        Span::styled(format!("  {:<12}", created_str), Style::default().fg(Color::Cyan)),
                        Span::styled(format!("  {}", last_commit_str), Style::default().fg(Color::DarkGray)),
                    ]);
                    ListItem::new(content)
                }
            }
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
