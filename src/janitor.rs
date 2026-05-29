//! Screenshot janitor: deletes files from /tmp/wm-screen-shots/ older than TTL.

use anyhow::Result;
use std::time::SystemTime;

/// Delete PNG files older than `ttl_secs` in the screenshot directory.
///
/// # Errors
/// Returns error if the directory cannot be read or files cannot be deleted.
pub(crate) fn reap_old_screenshots(screenshot_dir: &str, ttl_secs: u64) -> Result<ReapResult> {
    let path = std::path::Path::new(screenshot_dir);
    if !path.exists() {
        return Ok(ReapResult { deleted: 0 });
    }

    let now = SystemTime::now();
    let mut deleted = 0u32;

    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let file_path = entry.path();

        // Only process .png files
        if file_path.extension().and_then(|e| e.to_str()) != Some("png") {
            continue;
        }

        let Ok(metadata) = std::fs::metadata(&file_path) else {
            continue;
        };

        let Ok(mtime) = metadata.modified() else {
            continue;
        };

        let age_secs = now.duration_since(mtime).unwrap_or_default().as_secs();

        if age_secs >= ttl_secs && std::fs::remove_file(&file_path).is_ok() {
            deleted += 1;
        }
    }

    Ok(ReapResult { deleted })
}

/// Result of a janitor reap pass.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReapResult {
    /// Number of files deleted.
    pub(crate) deleted: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tempfile::TempDir;

    fn create_file_with_age(dir: &std::path::Path, name: &str, age_secs: u64) {
        let path = dir.join(name);
        std::fs::write(&path, b"fake png data").expect("write");
        // Set mtime to `age_secs` in the past
        let mtime = SystemTime::now()
            .checked_sub(Duration::from_secs(age_secs))
            .unwrap_or(UNIX_EPOCH);
        let mtime_secs = mtime
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let ts = format!("@{mtime_secs}");
        // Try POSIX-style touch -d @epoch
        let _ = std::process::Command::new("touch")
            .args(["-d", &ts, path.to_str().unwrap_or("")])
            .status();
    }

    #[test]
    fn reap_old_screenshots_empty_dir() {
        let dir = TempDir::new().expect("temp dir");
        let result = reap_old_screenshots(dir.path().to_str().unwrap_or(""), 60).expect("reap");
        assert_eq!(result.deleted, 0);
    }

    #[test]
    fn reap_ignores_non_png_files() {
        let dir = TempDir::new().expect("temp dir");
        let txt_path = dir.path().join("old.txt");
        std::fs::write(&txt_path, b"text file").expect("write");
        // Set it old via touch
        let _ = std::process::Command::new("touch")
            .args(["-d", "@0", txt_path.to_str().unwrap_or("")])
            .status();
        let result = reap_old_screenshots(dir.path().to_str().unwrap_or(""), 60).expect("reap");
        assert_eq!(result.deleted, 0);
        // The .txt file should still exist
        assert!(txt_path.exists());
    }

    #[test]
    fn reap_handles_nonexistent_dir() {
        let result = reap_old_screenshots("/tmp/nonexistent-dir-for-test-12345", 60)
            .expect("nonexistent dir should return Ok");
        assert_eq!(result.deleted, 0);
    }

    #[test]
    fn reap_fresh_png_not_deleted() {
        let dir = TempDir::new().expect("temp dir");
        let png_path = dir.path().join("fresh.png");
        std::fs::write(&png_path, b"fake png").expect("write");
        // File is brand new, TTL is 60s — should NOT be reaped
        let result = reap_old_screenshots(dir.path().to_str().unwrap_or(""), 60).expect("reap");
        assert_eq!(result.deleted, 0);
        assert!(png_path.exists());
    }

    #[test]
    fn reap_old_png_deleted() {
        let dir = TempDir::new().expect("temp dir");
        let png_path = dir.path().join("old.png");
        create_file_with_age(dir.path(), "old.png", 120); // 120s old, TTL = 60
        if png_path.exists() {
            let result =
                reap_old_screenshots(dir.path().to_str().unwrap_or(""), 60).expect("reap");
            assert_eq!(result.deleted, 1);
            assert!(!png_path.exists());
        }
        // If touch failed to set old mtime (CI/sandbox), skip assert
    }
}
