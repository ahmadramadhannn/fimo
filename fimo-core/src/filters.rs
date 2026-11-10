use anyhow::Result;
use std::time::SystemTime;

use crate::project::Project;
use crate::utils::parse_date;

/// Parsed date-range filters derived from CLI arguments.
pub struct DateFilters {
    pub created_since: Option<SystemTime>,
    pub created_until: Option<SystemTime>,
    pub last_commit_since: Option<SystemTime>,
    pub last_commit_until: Option<SystemTime>,
    pub initial_commit_since: Option<SystemTime>,
    pub initial_commit_until: Option<SystemTime>,
}

impl DateFilters {
    pub fn new(
        created_since: Option<&String>,
        created_until: Option<&String>,
        last_commit_since: Option<&String>,
        last_commit_until: Option<&String>,
        initial_commit_since: Option<&String>,
        initial_commit_until: Option<&String>,
    ) -> Result<Self> {
        Ok(Self {
            created_since: parse_opt_date(created_since)?,
            created_until: parse_opt_date(created_until)?,
            last_commit_since: parse_opt_date(last_commit_since)?,
            last_commit_until: parse_opt_date(last_commit_until)?,
            initial_commit_since: parse_opt_date(initial_commit_since)?,
            initial_commit_until: parse_opt_date(initial_commit_until)?,
        })
    }
}

/// Configuration for the background discovery thread.
pub struct DiscoveryConfig {
    pub search_path: String,
    pub no_excluded: bool,
    pub language_filter: Option<String>,
    pub bare_mode: bool,
    pub filters: DateFilters,
}

/// Parse an optional date string into an optional `SystemTime`.
pub fn parse_opt_date(opt: Option<&String>) -> Result<Option<SystemTime>> {
    match opt {
        None => Ok(None),
        Some(s) => parse_date(s)
            .map(Some)
            .ok_or_else(|| anyhow::anyhow!("Failed to parse date: {}", s)),
    }
}

/// Returns `true` when a project's dates all satisfy every active filter bound.
pub fn passes_date_filters(project: &Project, f: &DateFilters) -> bool {
    if f.created_since.is_some_and(|s| project.creation_date < s) {
        return false;
    }
    if f.created_until.is_some_and(|u| project.creation_date > u) {
        return false;
    }
    if f.last_commit_since
        .is_some_and(|s| project.last_commit_date.map_or(true, |d| d < s))
    {
        return false;
    }
    if f.last_commit_until
        .is_some_and(|u| project.last_commit_date.map_or(true, |d| d > u))
    {
        return false;
    }
    if f.initial_commit_since
        .is_some_and(|s| project.initial_commit_date.map_or(true, |d| d < s))
    {
        return false;
    }
    if f.initial_commit_until
        .is_some_and(|u| project.initial_commit_date.map_or(true, |d| d > u))
    {
        return false;
    }
    true
}
