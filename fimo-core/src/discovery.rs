use std::collections::HashSet;
use std::sync::mpsc;
use std::thread;

use walkdir::WalkDir;

use crate::filters::{passes_date_filters, DiscoveryConfig};
use crate::project::{detect_bare_project, detect_project, Project};
use crate::utils::{
    get_folder_creation_date, get_initial_commit_date, get_last_commit_date,
    get_last_commit_message, should_skip_dir,
};

/// Spawns a background thread that walks the filesystem, detects projects, applies
/// all date and language filters, and sends each matching [`Project`] through `tx`.
/// Sends `None` as a sentinel when the walk is complete.
pub fn spawn_discovery(cfg: DiscoveryConfig, tx: mpsc::Sender<Option<Project>>) {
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
                        if seen_paths.insert(project.path.clone())
                            && tx.send(Some(project)).is_err()
                        {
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
                    if project.language != lang.to_lowercase()
                        && lang.to_lowercase() != "unknown"
                    {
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
