use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::settings::settings_dir;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Queued,
    Running,
    Paused,
    Done,
    Failed,
}

impl JobStatus {
    pub fn label(self) -> &'static str {
        match self {
            JobStatus::Queued => "Queued",
            JobStatus::Running => "Running",
            JobStatus::Paused => "Paused",
            JobStatus::Done => "Done",
            JobStatus::Failed => "Failed",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Priority::Low => "Low",
            Priority::Normal => "Normal",
            Priority::High => "High",
        }
    }

    /// Start order: high grabs free slots first, low goes last.
    pub fn rank(self) -> u8 {
        match self {
            Priority::High => 0,
            Priority::Normal => 1,
            Priority::Low => 2,
        }
    }
}

/// The six tag pills, same set as the Android build.
pub const JOB_TAGS: [&str; 6] = ["Video", "Music", "Docs", "Apps", "Archives", "Other"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub folder: String,
    pub status: JobStatus,
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
    #[serde(default)]
    pub no_resume: bool,
    #[serde(default)]
    pub speed_limit_kbps: u64,
    #[serde(default)]
    pub quality: Option<String>,
    /// Mirror URLs tried in order if the primary URL fails.
    #[serde(default)]
    pub mirrors: Vec<String>,
    #[serde(default)]
    pub start_at: Option<u64>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub tag: String,
    #[serde(skip)]
    pub speed_bps: u64,
}

impl DownloadJob {
    pub fn new_queued(url: String, filename: String, folder: String) -> Self {
        Self {
            id: next_id(),
            url,
            filename,
            folder,
            status: JobStatus::Queued,
            received_bytes: 0,
            total_bytes: 0,
            error: None,
            no_resume: false,
            speed_limit_kbps: 0,
            quality: None,
            mirrors: Vec::new(),
            start_at: None,
            priority: Priority::Normal,
            tag: String::new(),
            speed_bps: 0,
        }
    }

    /// Fail over to the next mirror: the URL that just failed goes to the
    /// back of the list, the next alternate becomes the primary. Round-robin,
    /// so a retry budget of three cycles through every source. Returns false
    /// when there is nothing to switch to.
    pub fn rotate_mirror(&mut self) -> bool {
        if self.mirrors.is_empty() {
            return false;
        }
        let failed = std::mem::replace(&mut self.url, self.mirrors.remove(0));
        self.mirrors.push(failed);
        true
    }
}

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    let counter = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{millis}-{counter}")
}

pub fn queue_path() -> Option<PathBuf> {
    settings_dir().map(|dir| dir.join("queue.json"))
}

pub fn load() -> Vec<DownloadJob> {
    let Some(path) = queue_path() else {
        return Vec::new();
    };
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save(jobs: &[DownloadJob]) -> Result<(), String> {
    let dir = settings_dir().ok_or_else(|| "no config directory".to_string())?;
    std::fs::create_dir_all(&dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let json = serde_json::to_string_pretty(jobs).map_err(|err| err.to_string())?;
    std::fs::write(dir.join("queue.json"), json).map_err(|err| err.to_string())
}

pub fn derive_filename(url: &str) -> String {
    if url.trim_start().to_ascii_lowercase().starts_with("magnet:") {
        return "torrent".to_string();
    }
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit('/').next().unwrap_or("").trim();
    if last.is_empty() {
        "download".to_string()
    } else {
        last.to_string()
    }
}

pub fn host_of(url: &str) -> String {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().unwrap_or(host_port)
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    if host.is_empty() {
        url.to_string()
    } else {
        host.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job_with_mirrors() -> DownloadJob {
        let mut job = DownloadJob::new_queued(
            "https://a.example/file.bin".to_string(),
            "file.bin".to_string(),
            "C:/Downloads".to_string(),
        );
        job.mirrors = vec![
            "https://b.example/file.bin".to_string(),
            "https://c.example/file.bin".to_string(),
        ];
        job
    }

    #[test]
    fn rotation_is_round_robin_and_never_runs_dry() {
        let mut job = job_with_mirrors();
        assert!(job.rotate_mirror());
        assert_eq!(job.url, "https://b.example/file.bin");
        assert_eq!(
            job.mirrors,
            vec![
                "https://c.example/file.bin".to_string(),
                "https://a.example/file.bin".to_string()
            ]
        );
        assert!(job.rotate_mirror());
        assert_eq!(job.url, "https://c.example/file.bin");
        assert!(job.rotate_mirror());
        assert_eq!(job.url, "https://a.example/file.bin");
        // still round-robining, never empties while the budget lasts
        assert!(job.rotate_mirror());
        assert_eq!(job.url, "https://b.example/file.bin");
    }

    #[test]
    fn a_single_source_job_has_nowhere_to_rotate() {
        let mut job = DownloadJob::new_queued(
            "https://a.example/file.bin".to_string(),
            "file.bin".to_string(),
            "C:/Downloads".to_string(),
        );
        assert!(!job.rotate_mirror());
        assert_eq!(job.url, "https://a.example/file.bin");
        assert!(job.mirrors.is_empty());
    }
}
