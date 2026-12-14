use chrono::Local;
use directories::ProjectDirs;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Aktif log dosyası üst sınırı: 256 KB.
/// En fazla 1 yedek (`muscle-memory.prev.log`) tutulur → toplam disk kullanımı ≤ 512 KB.
pub const MAX_LOG_BYTES: u64 = 256 * 1024;

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log_dir() -> Option<PathBuf> {
    let dirs = ProjectDirs::from("com", "MuscleMemory", "MuscleMemory")?;
    Some(dirs.data_local_dir().join("logs"))
}

pub fn log_file_path() -> Option<PathBuf> {
    Some(log_dir()?.join("muscle-memory.log"))
}

pub fn info(msg: &str) {
    write_entry("INFO", msg);
}

pub fn warn(msg: &str) {
    write_entry("WARN", msg);
}

pub fn error(msg: &str) {
    write_entry("ERROR", msg);
}

fn write_entry(level: &str, msg: &str) {
    let Some(path) = log_file_path() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = append_with_limit(&path, MAX_LOG_BYTES, level, msg);
}

fn append_with_limit(path: &Path, max_bytes: u64, level: &str, msg: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Boyut limiti aşıldıysa eski yedeği üzerine yazarak tek dosyaya döndür
    if let Ok(meta) = fs::metadata(path)
        && meta.len() >= max_bytes
    {
        let prev = path.with_file_name("muscle-memory.prev.log");
        let _ = fs::remove_file(&prev);
        let _ = fs::rename(path, &prev);
    }

    let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
    let clean_msg = msg.replace(['\r', '\n'], " ");
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "[{ts}] [{level}] {clean_msg}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_rotates_and_respects_size_limit() {
        let dir = std::env::temp_dir().join(format!(
            "mm_log_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("muscle-memory.log");
        let prev = dir.join("muscle-memory.prev.log");

        // Küçük limit (512 byte) ile rotasyon testi
        for i in 0..40 {
            append_with_limit(&path, 512, "INFO", &format!("Test satiri #{i} - muscle memory"))
                .unwrap();
        }

        assert!(path.is_file());
        assert!(prev.is_file());
        let active_len = fs::metadata(&path).unwrap().len();
        let prev_len = fs::metadata(&prev).unwrap().len();
        assert!(active_len < 1024, "Aktif log limiti aşmamalı: {active_len}");
        assert!(prev_len < 1024, "Yedek log limiti aşmamalı: {prev_len}");

        let _ = fs::remove_dir_all(&dir);
    }
}
