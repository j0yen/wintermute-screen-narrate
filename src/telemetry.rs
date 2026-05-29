//! JSONL telemetry logging for API call cost tracking.

use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::PathBuf;

/// A single telemetry entry logged per API call.
#[derive(Debug, Deserialize, Serialize, Clone)]
pub(crate) struct TelemetryEntry {
    /// ISO 8601 timestamp.
    pub(crate) timestamp: String,
    /// Subject identifier (always "self" for wintermute).
    pub(crate) subject: String,
    /// API model used.
    pub(crate) model: String,
    /// Input tokens consumed.
    pub(crate) tokens_in: u64,
    /// Output tokens consumed.
    pub(crate) tokens_out: u64,
    /// Total round-trip latency in milliseconds.
    pub(crate) latency_ms: u64,
    /// Subcommand that triggered this call.
    pub(crate) subcommand: String,
}

impl TelemetryEntry {
    /// Create a new telemetry entry with the current timestamp.
    #[must_use]
    pub(crate) fn new(
        model: String,
        tokens_in: u64,
        tokens_out: u64,
        latency_ms: u64,
        subcommand: String,
    ) -> Self {
        Self {
            timestamp: Utc::now().to_rfc3339(),
            subject: "self".to_owned(),
            model,
            tokens_in,
            tokens_out,
            latency_ms,
            subcommand,
        }
    }
}

/// Returns the path to the telemetry log file.
///
/// # Errors
/// Returns error if the data directory cannot be determined.
pub(crate) fn telemetry_log_path() -> Result<PathBuf> {
    let data_dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("cannot determine data directory"))?;
    Ok(data_dir
        .join("wintermute")
        .join("screen-narrate-telemetry.jsonl"))
}

/// Append a telemetry entry to the JSONL log file.
///
/// Creates the file and parent directories if they do not exist.
///
/// # Errors
/// Returns error if the entry cannot be serialized or written.
pub(crate) fn append_entry(entry: &TelemetryEntry) -> Result<()> {
    let path = telemetry_log_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let line = serde_json::to_string(entry)?;
    writeln!(file, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn telemetry_entry_has_required_fields() {
        let entry = TelemetryEntry::new(
            "claude-sonnet-4-5".to_owned(),
            1000,
            250,
            1234,
            "describe".to_owned(),
        );
        assert_eq!(entry.subject, "self");
        assert_eq!(entry.model, "claude-sonnet-4-5");
        assert_eq!(entry.tokens_in, 1000);
        assert_eq!(entry.tokens_out, 250);
        assert_eq!(entry.latency_ms, 1234);
        assert_eq!(entry.subcommand, "describe");
        // timestamp should be a non-empty RFC3339 string
        assert!(!entry.timestamp.is_empty());
        assert!(entry.timestamp.contains('T'));
    }

    #[test]
    fn telemetry_entry_serializes_to_valid_json() {
        let entry = TelemetryEntry::new(
            "claude-opus-4-5".to_owned(),
            500,
            100,
            3000,
            "read_text".to_owned(),
        );
        let json = serde_json::to_string(&entry).expect("serialize");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse");
        assert_eq!(parsed["subject"], "self");
        assert_eq!(parsed["model"], "claude-opus-4-5");
        assert_eq!(parsed["tokens_in"], 500);
        assert_eq!(parsed["tokens_out"], 100);
        assert_eq!(parsed["latency_ms"], 3000);
        assert_eq!(parsed["subcommand"], "read_text");
    }

    #[test]
    fn telemetry_appends_multiple_lines() {
        let dir = TempDir::new().expect("temp dir");
        let log_path = dir.path().join("telemetry.jsonl");

        let write_entry = |subcommand: &str| {
            let entry = TelemetryEntry::new(
                "claude-sonnet-4-5".to_owned(),
                100,
                50,
                500,
                subcommand.to_owned(),
            );
            let json = serde_json::to_string(&entry).expect("serialize");
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
                .expect("open");
            writeln!(file, "{json}").expect("write");
        };

        write_entry("describe");
        write_entry("read_text");
        write_entry("find_in_image");

        let contents = std::fs::read_to_string(&log_path).expect("read");
        let lines: Vec<&str> = contents.lines().collect();
        assert_eq!(lines.len(), 3);

        // Each line should be valid JSON
        for line in &lines {
            let parsed: serde_json::Value = serde_json::from_str(line).expect("parse line");
            assert_eq!(parsed["subject"], "self");
        }
    }
}
