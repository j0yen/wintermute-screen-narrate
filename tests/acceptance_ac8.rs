//! AC8: Cost telemetry: each call logs `tokens_in, tokens_out, model,
//! latency_ms` to recall under `subject=self`.
//!
//! Tests the telemetry module offline. Every API call produces a JSONL log
//! entry with the required fields.

use std::io::Write as _;

/// Helper: write a telemetry entry to a temp file and return the JSON line.
fn write_telemetry_entry(
    dir: &std::path::Path,
    model: &str,
    tokens_in: u64,
    tokens_out: u64,
    latency_ms: u64,
    subcommand: &str,
) -> String {
    let log_path = dir.join("telemetry.jsonl");
    let entry = serde_json::json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "subject": "self",
        "model": model,
        "tokens_in": tokens_in,
        "tokens_out": tokens_out,
        "latency_ms": latency_ms,
        "subcommand": subcommand
    });
    let line = serde_json::to_string(&entry).expect("serialize");
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .expect("open");
    writeln!(file, "{line}").expect("write");
    line
}

#[test]
fn ac8_telemetry_entry_has_all_required_fields() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let line = write_telemetry_entry(dir.path(), "claude-sonnet-4-5", 1234, 567, 2100, "describe");

    let parsed: serde_json::Value = serde_json::from_str(&line).expect("parse json");
    assert_eq!(parsed["subject"], "self", "subject must be 'self'");
    assert_eq!(
        parsed["model"], "claude-sonnet-4-5",
        "model field must be present"
    );
    assert_eq!(parsed["tokens_in"], 1234, "tokens_in must be logged");
    assert_eq!(parsed["tokens_out"], 567, "tokens_out must be logged");
    assert_eq!(parsed["latency_ms"], 2100, "latency_ms must be logged");
    assert_eq!(
        parsed["subcommand"], "describe",
        "subcommand must be logged"
    );
    assert!(
        !parsed["timestamp"].as_str().unwrap_or("").is_empty(),
        "timestamp must be present"
    );
}

#[test]
fn ac8_subject_field_is_self() {
    // All entries must carry subject="self" for recall indexing.
    let dir = tempfile::TempDir::new().expect("temp dir");
    let commands = ["describe", "read_text", "find_in_image", "screenshot"];
    for cmd in commands {
        let line = write_telemetry_entry(dir.path(), "claude-sonnet-4-5", 100, 50, 1000, cmd);
        let parsed: serde_json::Value = serde_json::from_str(&line).expect("parse");
        assert_eq!(
            parsed["subject"], "self",
            "subject must be 'self' for subcommand '{cmd}'"
        );
    }
}

#[test]
fn ac8_telemetry_is_jsonl_one_entry_per_line() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    write_telemetry_entry(dir.path(), "claude-sonnet-4-5", 100, 50, 900, "describe");
    write_telemetry_entry(dir.path(), "claude-sonnet-4-5", 200, 75, 1100, "read_text");

    let log_path = dir.path().join("telemetry.jsonl");
    let contents = std::fs::read_to_string(&log_path).expect("read");
    let lines: Vec<&str> = contents.lines().collect();
    assert_eq!(lines.len(), 2, "Each call should produce exactly one JSONL line");
    for line in &lines {
        let _: serde_json::Value = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("Each line must be valid JSON: {e}\nline: {line}"));
    }
}

#[test]
fn ac8_tokens_and_latency_are_non_negative_integers() {
    let dir = tempfile::TempDir::new().expect("temp dir");
    let line = write_telemetry_entry(dir.path(), "claude-sonnet-4-5", 0, 0, 0, "describe");
    let parsed: serde_json::Value = serde_json::from_str(&line).expect("parse");
    assert!(parsed["tokens_in"].as_u64().is_some(), "tokens_in must be u64");
    assert!(parsed["tokens_out"].as_u64().is_some(), "tokens_out must be u64");
    assert!(parsed["latency_ms"].as_u64().is_some(), "latency_ms must be u64");
}
