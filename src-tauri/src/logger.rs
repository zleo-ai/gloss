use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;

/// Maximum size of the active log file before rotating to `gloss.log.1`.
pub const MAX_LOG_BYTES: u64 = 512 * 1024;

static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

/// Resolves the platform-appropriate diagnostic log path for Gloss.
///
/// - Windows: `%APPDATA%\zleo\gloss\logs\gloss.log`
/// - macOS: `~/Library/Application Support/ai.zleo.gloss/logs/gloss.log`
/// - Other Unix: `~/.local/share/gloss/logs/gloss.log`
pub fn log_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("ai", "zleo", "gloss") {
        #[cfg(windows)]
        {
            if let Some(base) = dirs.config_dir().parent() {
                return base.join("logs").join("gloss.log");
            }
        }
        return dirs.data_dir().join("logs").join("gloss.log");
    }
    PathBuf::from("gloss.log")
}

/// Appends a single timestamped diagnostic line to `gloss.log`.
///
/// Callers MUST NOT pass secrets, API keys, or raw user text into `message`.
pub fn log_info(tag: &str, message: &str) {
    let path = log_path();
    let line = format_log_line(now_epoch_ms(), std::process::id(), tag, message);
    let lock = LOG_LOCK.get_or_init(|| Mutex::new(()));
    if let Ok(_guard) = lock.lock() {
        let _ = append_log_to(&path, &line, MAX_LOG_BYTES);
    }
}

/// Appends `line` (adding a trailing newline if absent) to `path`, rotating to `<path>.1`
/// when the existing file has reached or exceeded `max_bytes`.
pub fn append_log_to(path: &Path, line: &str, max_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    if max_bytes > 0 {
        if let Ok(meta) = fs::metadata(path) {
            if meta.len() >= max_bytes {
                let mut backup_name = path.as_os_str().to_os_string();
                backup_name.push(".1");
                let backup = PathBuf::from(backup_name);
                let _ = fs::remove_file(&backup);
                let _ = fs::rename(path, &backup);
            }
        }
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    if !line.ends_with('\n') {
        file.write_all(b"\n")?;
    }
    file.flush()
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Formats an ISO-8601 UTC log line without external datetime crates.
pub fn format_log_line(epoch_ms: u64, pid: u32, tag: &str, message: &str) -> String {
    let total_secs = epoch_ms / 1000;
    let millis = epoch_ms % 1000;
    let days = (total_secs / 86_400) as i64;
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let sec = secs_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    let sanitized = message.replace(['\r', '\n'], " ");
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z [pid={pid}] [{tag}] {sanitized}\n"
    )
}

/// Howard Hinnant's civil-from-days conversion (days since 1970-01-01 -> YYYY-MM-DD).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_log_line_produces_utc_iso_timestamp_and_sanitizes_newlines() {
        // 2026-12-10T00:00:00.123Z == 1796860800123 ms
        let line = format_log_line(1_796_860_800_123, 42, "trigger", "hello\nworld\r!");
        assert_eq!(
            line,
            "2026-12-10T00:00:00.123Z [pid=42] [trigger] hello world !\n"
        );
    }

    #[test]
    fn append_log_to_creates_appends_and_rotates() {
        let dir = std::env::temp_dir().join(format!(
            "gloss-logger-test-{}-{}",
            std::process::id(),
            now_epoch_ms()
        ));
        let path = dir.join("logs").join("gloss.log");
        let backup = dir.join("logs").join("gloss.log.1");

        append_log_to(&path, "first line", 64).expect("first write");
        append_log_to(&path, "second line", 64).expect("second write");
        let content = fs::read_to_string(&path).expect("read active log");
        assert!(content.contains("first line\n"));
        assert!(content.contains("second line\n"));

        // Exceed the 64-byte rotation threshold, then write one more line to trigger rotation.
        append_log_to(&path, &"x".repeat(60), 64).expect("fill write");
        append_log_to(&path, "after rotation", 64).expect("rotated write");

        assert!(backup.exists(), "backup gloss.log.1 should exist after rotation");
        let active = fs::read_to_string(&path).expect("read post-rotation active log");
        assert_eq!(active, "after rotation\n");

        let _ = fs::remove_dir_all(&dir);
    }
}
