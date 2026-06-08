use std::{
    path::Path,
    time::SystemTime,
};

use crate::utils::{
    get_folder_creation_date,
    get_last_commit_date,
    get_initial_commit_date,
    get_last_commit_message,
};

/// Project type definition with its marker file
pub struct ProjectType {
    pub name: &'static str,
    pub marker: &'static str,
}

pub const PROJECT_TYPES: &[ProjectType] = &[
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

pub const BARE_PROJECT_TYPES: &[ProjectType] = &[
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

pub fn detect_project(path: &Path, filename: &str) -> Option<Project> {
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

pub fn detect_bare_project(path: &Path, filename: &str) -> Option<Project> {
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
