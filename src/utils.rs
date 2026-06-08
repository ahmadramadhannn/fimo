use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, SystemTime},
};
use chrono::{DateTime, Local, NaiveDate, TimeZone};

/// Directories to skip during search
pub const EXCLUDED_DIRS: &[&str] = &[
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

pub fn should_skip_dir(dir_name: &str) -> bool {
    EXCLUDED_DIRS.iter().any(|excluded| *excluded == dir_name)
}

pub fn get_folder_creation_date(path: &Path) -> SystemTime {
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

pub fn get_last_commit_date(path: &Path) -> Option<SystemTime> {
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

pub fn get_initial_commit_date(path: &Path) -> Option<SystemTime> {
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

pub fn get_last_commit_message(path: &Path) -> String {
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

pub fn format_time_ago(time: SystemTime) -> String {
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

pub fn format_date(time: SystemTime) -> String {
    let datetime: DateTime<Local> = time.into();
    datetime.format("%Y-%m-%d %H:%M").to_string()
}

pub fn parse_date(date_str: &str) -> Option<SystemTime> {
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
