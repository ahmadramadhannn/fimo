use clap::Parser;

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
pub struct Args {
    /// Language/framework to search for (e.g., rust, go, node, python)
    /// Leave empty to show all projects
    #[arg(short, long)]
    pub language: Option<String>,

    /// Path to directory to search
    /// Defaults to current directory
    #[arg(short, long, default_value = ".")]
    pub path: String,

    /// Search without excluding common directories (node_modules, target, .git, etc.)
    #[arg(long)]
    pub no_excluded: bool,

    /// Include bare/unmanaged projects (git repos, Makefile, CMakeLists.txt, .fimo markers)
    #[arg(long)]
    pub bare: bool,

    /// Show projects whose last commit is on or after DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub last_commit_since: Option<String>,

    /// Show projects whose last commit is on or before DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub last_commit_until: Option<String>,

    /// Show projects whose initial commit is on or after DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub initial_commit_since: Option<String>,

    /// Show projects whose initial commit is on or before DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub initial_commit_until: Option<String>,

    /// Show projects created (folder mtime) on or after DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub created_since: Option<String>,

    /// Show projects created (folder mtime) on or before DATE.
    /// Accepts: 7d (days), 3w (weeks), 2mo (months), 2025-06-01, 2025-06-01T12:00:00Z
    #[arg(long, value_name = "DATE")]
    pub created_until: Option<String>,
}
