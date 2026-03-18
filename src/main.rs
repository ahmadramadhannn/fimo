use clap::Parser;
use comfy_table::Table;
use inquire::Select;
use std::{path::Path, process::Command};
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

/// Discovered project info
#[derive(Debug, Clone)]
struct Project {
    name: String,
    path: String,
    language: String,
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

impl std::fmt::Display for Project {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}  {}", self.language_icon(), self.name)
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

    /// Show language icons mapping and exit
    #[arg(long)]
    show_icons: bool,
}

fn should_skip_dir(dir_name: &str) -> bool {
    EXCLUDED_DIRS.iter().any(|excluded| *excluded == dir_name)
}

fn detect_project(path: &Path, filename: &str) -> Option<Project> {
    for pt in PROJECT_TYPES {
        let matches = if pt.marker.starts_with('*') {
            // Handle glob patterns like *.csproj
            let ext = &pt.marker[1..]; // ".csproj"
            filename.ends_with(ext)
        } else {
            filename == pt.marker
        };

        if matches {
            // Get the project directory (parent of the marker file)
            let project_path = path.parent()?;
            let project_name = project_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();

            return Some(Project {
                name: project_name,
                path: project_path.to_string_lossy().to_string(),
                language: pt.name.to_string(),
            });
        }
    }
    None
}

fn find_projects(
    search_path: &str,
    language_filter: Option<&str>,
    no_excluded_filter: bool,
) -> Vec<Project> {
    let mut projects: Vec<Project> = Vec::new();
    let mut seen_paths: std::collections::HashSet<String> = std::collections::HashSet::new();

    let walker = WalkDir::new(search_path).into_iter().filter_entry(|e| {
        if no_excluded_filter {
            return true;
        }
        // Skip excluded directories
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
                    // Apply language filter if specified
                    if let Some(lang) = language_filter {
                        if project.language != lang.to_lowercase() {
                            continue;
                        }
                    }

                    // Avoid duplicate projects (same path)
                    if seen_paths.insert(project.path.clone()) {
                        projects.push(project);
                    }
                }
            }
        }
    }

    // Sort by language, then by name
    projects.sort_by(|a, b| {
        a.language
            .cmp(&b.language)
            .then_with(|| a.name.cmp(&b.name))
    });

    projects
}

fn main() {
    let args = Args::parse();

    if args.show_icons {
        println!("📋 Language Icon Mapping:\n");
        let icons = vec![
            ("🦀", "Rust"),
            ("🐹", "Go"),
            ("🐍", "Python"),
            ("⬢", "Node.js"),
            ("☕", "Java"),
            ("🟦", ".NET"),
            ("🐘", "PHP"),
            ("💎", "Ruby"),
            ("🐦", "Flutter"),
            ("⚙️", "C++"),
            ("🔷", "C#"),
            ("💧", "Elixir"),
            ("⚡", "Zig"),
            ("📦", "Other"),
        ];
        for (icon, lang) in icons {
            println!("  {} → {}", icon, lang);
        }
        println!();
        return;
    }

    let language_filter = args.language.as_deref();

    println!("🔍 Searching for projects in: {}", args.path);
    if let Some(lang) = language_filter {
        println!("   Filtering by language: {}", lang);
    }
    println!();

    let projects = find_projects(&args.path, language_filter, args.no_excluded);

    if projects.is_empty() {
        println!("No projects found.");
        return;
    }

    println!("Found {} project(s):\n", projects.len());

    let selection = Select::new("Select a project to navigate to:", projects.clone())
        .with_page_size(15)
        .with_vim_mode(true)
        .prompt();

    match selection {
        Ok(project) => {
            let mut table = Table::new();
            table.set_header(vec!["Property", "Value"]);
            table.add_row(vec!["📁 Name", &project.name]);
            table.add_row(vec!["📂 Path", &project.path]);
            table.add_row(vec!["💡 Command", &format!("cd {}", project.path)]);
            println!("\n{}\n", table);

            // Try to copy to clipboard if xclip is available
            let cd_cmd = format!("cd {}", project.path);
            if Command::new("xclip")
                .args(["-selection", "clipboard"])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write;
                    if let Some(stdin) = child.stdin.as_mut() {
                        stdin.write_all(cd_cmd.as_bytes())?;
                    }
                    child.wait()
                })
                .is_ok()
            {
                println!("\n📋 Command copied to clipboard!");
            }
        }
        Err(_) => println!("Selection cancelled."),
    }
}
