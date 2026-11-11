use std::{
    path::Path,
    time::SystemTime,
};

use crate::filters::DateFilters;
use crate::utils::{
    get_folder_creation_date,
    get_initial_commit_date,
    get_last_commit_date,
    get_last_commit_message,
};

/// A known project type and its marker file.
pub struct ProjectType {
    pub name: &'static str,
    pub marker: &'static str,
}

pub const PROJECT_TYPES: &[ProjectType] = &[
    ProjectType { name: "rust",    marker: "Cargo.toml" },
    ProjectType { name: "go",      marker: "go.mod" },
    ProjectType { name: "node",    marker: "package.json" },
    ProjectType { name: "python",  marker: "pyproject.toml" },
    ProjectType { name: "python",  marker: "requirements.txt" },
    ProjectType { name: "python",  marker: "setup.py" },
    ProjectType { name: "flutter", marker: "pubspec.yaml" },
    ProjectType { name: "ruby",    marker: "Gemfile" },
    ProjectType { name: "php",     marker: "composer.json" },
    ProjectType { name: "java",    marker: "pom.xml" },
    ProjectType { name: "java",    marker: "build.gradle" },
    ProjectType { name: "dotnet",  marker: "*.csproj" },
    ProjectType { name: "dotnet",  marker: "*.sln" },
    ProjectType { name: "elixir",  marker: "mix.exs" },
    ProjectType { name: "zig",     marker: "build.zig" },
    ProjectType { name: "ocaml",   marker: "dune-project" },
];

pub const BARE_PROJECT_TYPES: &[ProjectType] = &[
    ProjectType { name: "cpp",     marker: "Makefile" },
    ProjectType { name: "cpp",     marker: "CMakeLists.txt" },
    ProjectType { name: "c",       marker: "configure" },
    ProjectType { name: "generic", marker: ".fimo" },
];

#[derive(Debug, Clone)]
pub struct Project {
    pub name: String,
    pub path: String,
    pub language: String,
    pub creation_date: SystemTime,
    pub last_commit_date: Option<SystemTime>,
    pub initial_commit_date: Option<SystemTime>,
    pub last_commit_message: String,
}

impl Project {
    pub fn language_icon(&self) -> &str {
        match self.language.as_str() {
            "rust"    => "🦀",
            "go"      => "🐹",
            "python"  => "🐍",
            "node"    => "⬢",
            "java"    => "☕",
            "dotnet"  => "🟦",
            "php"     => "🐘",
            "ruby"    => "💎",
            "flutter" => "🐦",
            "cpp"     => "⚙️",
            "csharp"  => "🔷",
            "elixir"  => "💧",
            "zig"     => "⚡",
            "c"       => "🔧",
            "generic" => "📌",
            "unknown" => "❓",
            _         => "📦",
        }
    }
}

/// Build a [`Project`] for `project_path` with early-exit filtering.
///
/// Expensive git subprocesses are called one at a time; after each one the
/// relevant filter bounds are checked so we bail out as soon as we know the
/// project will be rejected — without making the remaining git calls.
pub fn build_project_filtered(
    project_path: &Path,
    language: &str,
    filters: &DateFilters,
) -> Option<Project> {
    let name = project_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let path = project_path.to_string_lossy().to_string();

    // 1. Folder creation date — cheap fs::metadata call.
    let creation_date = get_folder_creation_date(project_path);
    if filters.created_since.is_some_and(|s| creation_date < s) {
        return None;
    }
    if filters.created_until.is_some_and(|u| creation_date > u) {
        return None;
    }

    // 2. Last commit date — first (and often only) git subprocess.
    let last_commit_date = get_last_commit_date(project_path);
    if filters
        .last_commit_since
        .is_some_and(|s| last_commit_date.map_or(true, |d| d < s))
    {
        return None;
    }
    if filters
        .last_commit_until
        .is_some_and(|u| last_commit_date.map_or(true, |d| d > u))
    {
        return None;
    }

    // 3. Initial commit date — second git subprocess, skipped if filter absent.
    let initial_commit_date = get_initial_commit_date(project_path);
    if filters
        .initial_commit_since
        .is_some_and(|s| initial_commit_date.map_or(true, |d| d < s))
    {
        return None;
    }
    if filters
        .initial_commit_until
        .is_some_and(|u| initial_commit_date.map_or(true, |d| d > u))
    {
        return None;
    }

    // 4. Last commit message — third git subprocess, only reached if all filters pass.
    let last_commit_message = get_last_commit_message(project_path);

    Some(Project {
        name,
        path,
        language: language.to_string(),
        creation_date,
        last_commit_date,
        initial_commit_date,
        last_commit_message,
    })
}

pub fn detect_project(path: &Path, filename: &str, filters: &DateFilters) -> Option<Project> {
    for pt in PROJECT_TYPES {
        let matches = if pt.marker.starts_with('*') {
            filename.ends_with(&pt.marker[1..])
        } else {
            filename == pt.marker
        };

        if matches {
            let project_path = path.parent()?;
            return build_project_filtered(project_path, pt.name, filters);
        }
    }
    None
}

pub fn detect_bare_project(
    path: &Path,
    filename: &str,
    filters: &DateFilters,
) -> Option<Project> {
    for pt in BARE_PROJECT_TYPES {
        if filename == pt.marker {
            let project_path = path.parent()?;
            return build_project_filtered(project_path, pt.name, filters);
        }
    }
    None
}
