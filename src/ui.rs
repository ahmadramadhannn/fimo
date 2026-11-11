use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use fimo_core::project::Project;
use fimo_core::utils::{format_date, format_time_ago};
use ratatui::{
    backend::Backend,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
    Frame, Terminal,
};
use std::{
    collections::HashMap,
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub enum DisplayEntry {
    Header { name: String },
    Project { score: i64, project: Project, is_grouped: bool },
}

const SPINNER_FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub struct App {
    pub all_projects: Vec<Project>,
    pub filtered_entries: Vec<DisplayEntry>,
    pub list_state: ListState,
    pub input: String,
    pub search_path: String,
    pub searching_complete: bool,
    pub language_filter: Option<String>,
    pub language_counts: HashMap<String, usize>,
    pub language_mode: bool,
    pub language_input: String,
    pub tick: usize,
}

impl App {
    pub fn new(search_path: String) -> App {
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
            tick: 0,
        }
    }

    pub fn update_filter(&mut self) {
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

    pub fn first_project_index(&self) -> Option<usize> {
        self.filtered_entries.iter().position(|e| matches!(e, DisplayEntry::Project { .. }))
    }

    pub fn toggle_language_mode(&mut self) {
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

    pub fn next(&mut self) {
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

    pub fn previous(&mut self) {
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

pub fn run_app<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    rx: mpsc::Receiver<Option<Project>>,
) -> Result<Option<Project>>
where
    B::Error: std::error::Error + Send + Sync + 'static,
{
    let tick_rate = Duration::from_millis(80); // spinner advances ~12fps, smooth enough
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
                                if let Some(DisplayEntry::Project { project, .. }) =
                                    app.filtered_entries.get(i)
                                {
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
            app.tick = app.tick.wrapping_add(1);
            last_tick = Instant::now();
        }
    }
}

pub fn ui(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(f.area());

    // While still scanning and nothing has arrived yet, show a spinner.
    if !app.searching_complete && app.filtered_entries.is_empty() {
        let spinner = SPINNER_FRAMES[app.tick % SPINNER_FRAMES.len()];
        let loading = Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{} Scanning...", spinner),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
        ]))
        .alignment(Alignment::Center)
        .block(Block::default().borders(Borders::ALL).title(" Projects "));
        f.render_widget(loading, chunks[0]);
    } else {
        // Normal project list
        let items: Vec<ListItem> = app
            .filtered_entries
            .iter()
            .map(|entry| match entry {
                DisplayEntry::Header { name } => {
                    let content = Line::from(vec![
                        Span::styled("📁 ", Style::default().fg(Color::Yellow)),
                        Span::styled(
                            format!("{}/", name),
                            Style::default()
                                .add_modifier(Modifier::BOLD)
                                .fg(Color::Yellow),
                        ),
                    ]);
                    ListItem::new(content)
                }
                DisplayEntry::Project { project: p, is_grouped, .. } => {
                    let indent = if *is_grouped { "    " } else { "" };
                    let dim  = Style::default().fg(Color::DarkGray);
                    let cyan = Style::default().fg(Color::Cyan);
                    let gray = Style::default().fg(Color::Gray);

                    // Column 1 — folder creation date
                    let created_value = format_time_ago(p.creation_date);

                    // Column 2 — last commit
                    let (commit_date_str, commit_msg) = match p.last_commit_date {
                        Some(d) => (format_date(d), p.last_commit_message.as_str()),
                        None    => (String::new(), ""),
                    };

                    let mut spans = vec![
                        Span::raw(indent),
                        Span::styled(format!(" {} ", p.language_icon()), Style::default()),
                        Span::styled(
                            format!("{:<25}", p.name),
                            Style::default().add_modifier(Modifier::BOLD),
                        ),
                        // created label + value
                        Span::styled("  📁 ", dim),
                        Span::styled(format!("{:<10}", created_value), cyan),
                    ];

                    // commit label + value
                    if p.last_commit_date.is_some() {
                        spans.push(Span::styled("  🔧 ", dim));
                        spans.push(Span::styled(commit_date_str, gray));
                        if !commit_msg.is_empty() {
                            spans.push(Span::styled(format!("  {}", commit_msg), dim));
                        }
                    } else {
                        spans.push(Span::styled("  no commits", dim));
                    }

                    ListItem::new(Line::from(spans))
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
    }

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

    let search_block = Block::default().borders(Borders::ALL).title(format!(
        " Search in {} ( {}{} ) ",
        app.search_path, status, filter_indicator
    ));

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
