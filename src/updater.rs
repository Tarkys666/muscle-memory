use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, HeaderMap, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const APP_USER_AGENT: &str = "MuscleMemory-App/0.1";
const REPO_OWNER: &str = "muscle-memory-app";
const REPO_NAME: &str = "muscle-memory";
const ASSET_EXE_NAME: &str = "muscle-memory.exe";
const ASSET_SHA_NAME: &str = "SHA256SUMS.txt";
const MAX_EXE_BYTES: u64 = 50 * 1024 * 1024; // 50 MB güvenlik üst sınırı
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub exe_download_url: String,
    pub sha256_download_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ReleaseDto {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAssetDto>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAssetDto {
    name: String,
    browser_download_url: String,
    size: u64,
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(APP_USER_AGENT)
        .http1_only()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("Güncelleme istemcisi başlatılamadı: {e}"))
}

fn headers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(USER_AGENT, HeaderValue::from_static(APP_USER_AGENT));
    h.insert(ACCEPT, HeaderValue::from_static("application/vnd.github+json"));
    h.insert("X-GitHub-Api-Version", HeaderValue::from_static("2022-11-28"));
    h
}

/// SemVer karşılaştırması: `remote > current` ise `true`.
pub fn is_newer_version(current: &str, remote: &str) -> bool {
    let parse = |s: &str| -> Option<(u64, u64, u64)> {
        let clean = s.trim().trim_start_matches(['v', 'V']);
        let core = clean.split('-').next()?;
        let mut it = core.split('.');
        let maj = it.next()?.parse().ok()?;
        let min = it.next().unwrap_or("0").parse().ok()?;
        let pat = it.next().unwrap_or("0").parse().ok()?;
        Some((maj, min, pat))
    };
    match (parse(current), parse(remote)) {
        (Some(c), Some(r)) => r > c,
        _ => false,
    }
}

/// Güvenlik: Yalnızca resmi GitHub Releases indirme adreslerine izin verir.
pub fn is_trusted_release_url(url: &str) -> bool {
    let expected_prefix = format!(
        "https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/download/"
    );
    url.starts_with(&expected_prefix)
}

/// `SHA256SUMS.txt` içeriğinden hedef dosya adına ait 64 karakterlik hex SHA-256 özetini çıkarır.
pub fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*');
        let base = Path::new(file)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file);
        if base.eq_ignore_ascii_case(asset_name)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// GitHub Releases'tan en son kararlı sürümü kontrol eder. Yeni sürüm varsa `Ok(Some(UpdateInfo))`.
pub fn check_latest_release() -> Result<Option<UpdateInfo>, String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let resp = client
        .get(&url)
        .headers(headers())
        .send()
        .map_err(|e| format!("Sürüm kontrolü yapılamadı: {e}"))?;

    if !resp.status().is_success() {
        return Ok(None);
    }

    let rel: ReleaseDto = resp
        .json()
        .map_err(|e| format!("Release yanıtı okunamadı: {e}"))?;

    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    if !is_newer_version(CURRENT_VERSION, &rel.tag_name) {
        return Ok(None);
    }

    let exe_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_EXE_NAME))
        .filter(|a| a.size > 0 && a.size <= MAX_EXE_BYTES && is_trusted_release_url(&a.browser_download_url));

    let Some(exe) = exe_asset else {
        return Ok(None);
    };

    let sha_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(ASSET_SHA_NAME))
        .filter(|a| is_trusted_release_url(&a.browser_download_url))
        .map(|a| a.browser_download_url.clone());

    Ok(Some(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: rel.tag_name.trim_start_matches(['v', 'V']).to_string(),
        release_url: rel.html_url,
        exe_download_url: exe.browser_download_url.clone(),
        sha256_download_url: sha_url,
    }))
}

/// Yeni sürümü indirir, SHA-256 ve PE (`MZ`) imzasını doğrular, atomik değişimle uygular ve yeniden başlatır.
/// Güvenlik kuralı: `SHA256SUMS.txt` yoksa veya hash uyuşmazsa asla `.exe` çalıştırmaz.
pub fn download_verify_and_apply(info: &UpdateInfo) -> Result<(), String> {
    if !is_trusted_release_url(&info.exe_download_url) {
        return Err("Güvenilmeyen güncelleme bağlantısı engellendi.".into());
    }
    let Some(ref sha_url) = info.sha256_download_url else {
        let _ = open::that(&info.release_url);
        return Err("Bu sürümde SHA256SUMS.txt bulunamadı — manuel indirme için GitHub sayfası açıldı.".into());
    };
    if !is_trusted_release_url(sha_url) {
        return Err("Güvenilmeyen SHA256 bağlantısı engellendi.".into());
    }

    let client = http_client()?;

    // 1. Resmi SHA256SUMS.txt dosyasını indir
    let sums_text = client
        .get(sha_url)
        .headers(headers())
        .send()
        .map_err(|e| format!("SHA256SUMS.txt indirilemedi: {e}"))?
        .error_for_status()
        .map_err(|e| format!("SHA256SUMS.txt HTTP hatası: {e}"))?
        .text()
        .map_err(|e| format!("SHA256SUMS.txt okunamadı: {e}"))?;

    let expected_hash = parse_sha256_for_asset(&sums_text, ASSET_EXE_NAME)
        .ok_or_else(|| "SHA256SUMS.txt içinde muscle-memory.exe özeti bulunamadı.".to_string())?;

    // 2. Yeni EXE dosyasını indir
    let exe_bytes = client
        .get(&info.exe_download_url)
        .headers(headers())
        .send()
        .map_err(|e| format!("Güncelleme dosyası indirilemedi: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Güncelleme HTTP hatası: {e}"))?
        .bytes()
        .map_err(|e| format!("Güncelleme baytları okunamadı: {e}"))?;

    if exe_bytes.len() as u64 > MAX_EXE_BYTES || exe_bytes.len() < 1024 {
        return Err("İndirilen dosya boyutu güvenlik sınırının dışında.".into());
    }
    // Windows PE başlığı ("MZ") doğrulaması
    if !exe_bytes.starts_with(b"MZ") {
        return Err("İndirilen dosya geçerli bir Windows çalıştırılabilir dosyası değil.".into());
    }

    // 3. Kriptografik SHA-256 bütünlük doğrulaması
    let actual_hash = sha256_hex(&exe_bytes);
    if actual_hash != expected_hash {
        return Err("SHA-256 doğrulaması başarısız — güncelleme güvenlik nedeniyle iptal edildi.".into());
    }

    // 4. Mevcut EXE yanına `.new` olarak yaz ve atomik swap scripti ile değiştirip yeniden başlat
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Mevcut uygulama yolu alınamadı: {e}"))?;
    let new_exe = with_suffix(&current_exe, ".new");
    let old_exe = with_suffix(&current_exe, ".old");
    fs::write(&new_exe, &exe_bytes)
        .map_err(|e| format!("Yeni sürüm diske yazılamadı: {e}"))?;

    let pid = std::process::id();
    let script_path = std::env::temp_dir().join(format!("mm_update_{pid}.cmd"));
    let script = format!(
        "@echo off\r\n\
         set \"CUR={cur}\"\r\n\
         set \"NEW={new}\"\r\n\
         set \"OLD={old}\"\r\n\
         :waitloop\r\n\
         tasklist /FI \"PID eq {pid}\" 2>NUL | find \"{pid}\" >NUL\r\n\
         if not errorlevel 1 (\r\n\
           ping -n 2 127.0.0.1 >NUL\r\n\
           goto waitloop\r\n\
         )\r\n\
         if exist \"%OLD%\" del /F /Q \"%OLD%\" >NUL 2>&1\r\n\
         move /Y \"%CUR%\" \"%OLD%\" >NUL 2>&1\r\n\
         move /Y \"%NEW%\" \"%CUR%\" >NUL 2>&1\r\n\
         if errorlevel 1 (\r\n\
           if exist \"%OLD%\" move /Y \"%OLD%\" \"%CUR%\" >NUL 2>&1\r\n\
           goto cleanup\r\n\
         )\r\n\
         start \"\" \"%CUR%\"\r\n\
         :cleanup\r\n\
         del /F /Q \"%~f0\" >NUL 2>&1\r\n",
        cur = current_exe.to_string_lossy(),
        new = new_exe.to_string_lossy(),
        old = old_exe.to_string_lossy(),
    );
    fs::write(&script_path, script)
        .map_err(|e| format!("Güncelleme betiği oluşturulamadı: {e}"))?;

    Command::new("cmd")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Güncelleme başlatılamadı: {e}"))?;

    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
        assert!(!is_newer_version("0.1.0", "invalid"));
    }

    #[test]
    fn trusted_release_url_blocks_spoofed_domains() {
        assert!(is_trusted_release_url(
            "https://github.com/muscle-memory-app/muscle-memory/releases/download/v0.2.0/muscle-memory.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://evil.com/muscle-memory-app/muscle-memory/releases/download/v0.2.0/muscle-memory.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://github.com/OtherUser/muscle-memory/releases/download/v0.2.0/muscle-memory.exe"
        ));
        assert!(!is_trusted_release_url(
            "http://github.com/muscle-memory-app/muscle-memory/releases/download/v0.2.0/muscle-memory.exe"
        ));
    }

    #[test]
    fn sha256_parser_and_digest_match() {
        let digest = sha256_hex(b"muscle-memory-test");
        assert_eq!(digest.len(), 64);
        let sums = format!(
            "# Muscle Memory checksums\n{digest}  muscle-memory.exe\n0000000000000000000000000000000000000000000000000000000000000000  other.exe\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&sums, "muscle-memory.exe"),
            Some(digest)
        );
        assert_eq!(parse_sha256_for_asset(&sums, "missing.exe"), None);
        assert_eq!(parse_sha256_for_asset("not-a-hash  muscle-memory.exe", "muscle-memory.exe"), None);
    }
}
