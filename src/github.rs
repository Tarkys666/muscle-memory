use crate::models::ProfileData;
use crate::vault::slugify;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};

pub const DEFAULT_GITHUB_CLIENT_ID: &str = "Ov23linR9Tl3tAlwTe4P";

const KEYRING_SERVICE: &str = "muscle-memory";
const KEYRING_USER: &str = "github_oauth_token";
const APP_USER_AGENT: &str = "muscle-memory-app/0.1";

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[allow(dead_code)]
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone)]
pub enum DevicePollStatus {
    Pending,
    SlowDown,
    Authorized(String),
    Expired,
    Denied,
    Error(String),
}

#[derive(Debug, Deserialize)]
struct TokenPollResponse {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubUser {
    login: String,
}

#[derive(Debug, Deserialize)]
struct RepoInfo {
    name: String,
    private: bool,
}

#[derive(Debug, Deserialize)]
struct ContentItem {
    name: String,
    path: String,
    sha: String,
    #[serde(rename = "type")]
    item_type: String,
    download_url: Option<String>,
    content: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreateRepoBody<'a> {
    name: &'a str,
    description: &'a str,
    private: bool,
    auto_init: bool,
}

#[derive(Debug, Serialize)]
struct UpdateRepoVisibilityBody {
    private: bool,
}

#[derive(Debug, Serialize)]
struct PutContentBody<'a> {
    message: &'a str,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha: Option<String>,
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .user_agent(APP_USER_AGENT)
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {e}"))
}

fn api_headers(token: Option<&str>) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(APP_USER_AGENT));
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    if let Some(t) = token {
        let val = HeaderValue::from_str(&format!("Bearer {t}"))
            .map_err(|e| format!("Geçersiz token başlığı: {e}"))?;
        headers.insert(AUTHORIZATION, val);
    }
    Ok(headers)
}

// --- Windows Credential Manager ---

pub fn save_token(token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("Keyring açılamadı: {e}"))?;
    entry
        .set_password(token)
        .map_err(|e| format!("Token kaydedilemedi: {e}"))
}

pub fn load_token() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?;
    entry.get_password().ok().filter(|s| !s.is_empty())
}

pub fn clear_token() -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("Keyring açılamadı: {e}"))?;
    let _ = entry.delete_credential();
    Ok(())
}

// --- GitHub OAuth Device Flow ---

pub fn start_device_flow(client_id: &str) -> Result<DeviceCodeResponse, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("Önce GitHub OAuth Client ID girin (veya GitHub Token yapıştırın).".into());
    }

    let client = http_client()?;
    let resp = client
        .post("https://github.com/login/device/code")
        .header(ACCEPT, "application/json")
        .form(&[("client_id", client_id), ("scope", "repo")])
        .send()
        .map_err(|e| format!("GitHub Device Flow başlatılamadı: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        return Err(format!("GitHub hata döndü ({status}): {body}"));
    }

    resp.json::<DeviceCodeResponse>()
        .map_err(|e| format!("Device Flow yanıtı çözümlenemedi: {e}"))
}

pub fn poll_device_token(client_id: &str, device_code: &str) -> DevicePollStatus {
    let Ok(client) = http_client() else {
        return DevicePollStatus::Error("HTTP istemcisi kurulamadı".into());
    };

    let resp = client
        .post("https://github.com/login/oauth/access_token")
        .header(ACCEPT, "application/json")
        .form(&[
            ("client_id", client_id.trim()),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send();

    let Ok(resp) = resp else {
        return DevicePollStatus::Error("Ağ hatası oluştu".into());
    };

    let Ok(parsed) = resp.json::<TokenPollResponse>() else {
        return DevicePollStatus::Error("Token yanıtı okunamadı".into());
    };

    if let Some(token) = parsed.access_token {
        return DevicePollStatus::Authorized(token);
    }

    match parsed.error.as_deref() {
        Some("authorization_pending") => DevicePollStatus::Pending,
        Some("slow_down") => DevicePollStatus::SlowDown,
        Some("expired_token") => DevicePollStatus::Expired,
        Some("access_denied") => DevicePollStatus::Denied,
        Some(other) => DevicePollStatus::Error(
            parsed
                .error_description
                .unwrap_or_else(|| other.to_string()),
        ),
        None => DevicePollStatus::Pending,
    }
}

// --- Kullanıcı & Repo İşlemleri ---

pub fn get_authenticated_user(token: &str) -> Result<String, String> {
    let client = http_client()?;
    let resp = client
        .get("https://api.github.com/user")
        .headers(api_headers(Some(token))?)
        .send()
        .map_err(|e| format!("GitHub kullanıcı bilgisi alınamadı: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub kimlik doğrulaması başarısız ({})",
            resp.status()
        ));
    }

    let user: GitHubUser = resp
        .json()
        .map_err(|e| format!("Kullanıcı JSON çözümlenemedi: {e}"))?;
    Ok(user.login)
}

/// Repo yoksa oluşturur, varsa mevcut gizlilik durumunu döner (is_private).
pub fn ensure_repo(
    token: &str,
    owner: &str,
    repo_name: &str,
    is_private: bool,
) -> Result<bool, String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}");
    let check = client
        .get(&url)
        .headers(api_headers(Some(token))?)
        .send()
        .map_err(|e| format!("Repo kontrol edilemedi: {e}"))?;

    if check.status().is_success() {
        let info: RepoInfo = check
            .json()
            .map_err(|e| format!("Repo bilgisi okunamadı: {e}"))?;
        let _ = info.name;
        let _ = ensure_vault_readme(token, owner, repo_name);
        return Ok(info.private);
    }

    // Repo yok -> oluştur
    let body = CreateRepoBody {
        name: repo_name,
        description: "Esports Windows, NVIDIA & Game CFG backup vault — powered by Muscle Memory",
        private: is_private,
        auto_init: true,
    };

    let create = client
        .post("https://api.github.com/user/repos")
        .headers(api_headers(Some(token))?)
        .json(&body)
        .send()
        .map_err(|e| format!("Repo oluşturulamadı: {e}"))?;

    if !create.status().is_success() {
        let status = create.status();
        let text = create.text().unwrap_or_default();
        return Err(format!("Repo oluşturma hatası ({status}): {text}"));
    }

    let _ = ensure_vault_readme(token, owner, repo_name);
    Ok(is_private)
}

fn build_vault_readme(owner: &str) -> String {
    format!(
        "# Muscle Memory Vault — @{owner}\n\n\
Competitive Windows, NVIDIA, Services & Game CFG profiles synced automatically with **[Muscle Memory](https://github.com/Tarkys666/muscle-memory)**.\n\n\
## Included Modules\n\n\
- **Input & Display:** Mouse (speed, EPP, curve, wheel), Keyboard (repeat & accessibility), Resolution, Refresh Rate & DPI\n\
- **Performance & Latency:** Power Plan, Game Mode, HAGS, GameDVR, FSO, MPO, Input Queue Sizes, Network (Nagle / Throttling)\n\
- **System & GPU:** Esports Windows Services allowlist, Startup apps, NVIDIA NVAPI DRS settings\n\
- **Game CFGs:** CS2, Rust, Valorant, Apex Legends, Escape from Tarkov & custom games *(all personal paths & SteamIDs are abstracted for privacy)*\n\n\
---\n\n\
**Back up and sync your own esports muscle memory in one click:**\n\
[Download Muscle Memory (Open Source · GPLv3)](https://github.com/Tarkys666/muscle-memory)\n"
    )
}

fn should_replace_default_readme(existing: &str, repo_name: &str) -> bool {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains("Tarkys666/muscle-memory") {
        return false;
    }
    // Yalnızca GitHub'ın otomatik oluşturduğu kısa varsayılan README ise güncelle
    trimmed.len() < 180
        && trimmed
            .lines()
            .next()
            .map(|l| l.trim().eq_ignore_ascii_case(&format!("# {repo_name}")))
            .unwrap_or(false)
}

/// Vault reposunda README yoksa veya hâlâ GitHub'ın varsayılan 1 satırlık dosyasıysa İngilizce Muscle Memory README'sini yazar.
/// Kullanıcının kendi düzenlediği README'yi asla ezmez.
fn ensure_vault_readme(token: &str, owner: &str, repo_name: &str) -> Result<(), String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}/contents/README.md");

    let mut existing_sha: Option<String> = None;
    let get_resp = client
        .get(&url)
        .headers(api_headers(Some(token))?)
        .send()
        .map_err(|e| format!("README kontrol edilemedi: {e}"))?;

    if get_resp.status().is_success() {
        if let Ok(item) = get_resp.json::<ContentItem>() {
            let decoded = item
                .content
                .as_deref()
                .and_then(|b64| {
                    let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
                    BASE64.decode(cleaned).ok()
                })
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_default();

            if !should_replace_default_readme(&decoded, repo_name) {
                return Ok(());
            }
            if !item.sha.is_empty() {
                existing_sha = Some(item.sha);
            }
        }
    } else if get_resp.status().as_u16() != 404 {
        return Ok(());
    }

    let content_b64 = BASE64.encode(build_vault_readme(owner).as_bytes());
    let body = PutContentBody {
        message: "Add Muscle Memory vault README",
        content: content_b64,
        sha: existing_sha,
    };

    let _ = client
        .put(&url)
        .headers(api_headers(Some(token))?)
        .json(&body)
        .send();

    Ok(())
}

/// Tek tıkla Private <-> Public geçişi yapar.
pub fn set_repo_visibility(
    token: &str,
    owner: &str,
    repo_name: &str,
    is_private: bool,
) -> Result<(), String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}");
    let resp = client
        .patch(&url)
        .headers(api_headers(Some(token))?)
        .json(&UpdateRepoVisibilityBody {
            private: is_private,
        })
        .send()
        .map_err(|e| format!("Repo görünürlüğü değiştirilemedi: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        return Err(format!("Görünürlük hatası ({status}): {text}"));
    }
    Ok(())
}

// --- Tek Tıkla Push & Pull ---

pub fn push_profile(
    token: &str,
    owner: &str,
    repo_name: &str,
    profile: &ProfileData,
    commit_message: &str,
) -> Result<(), String> {
    let client = http_client()?;
    let slug = slugify(&profile.name);
    let path = format!("profiles/{slug}.json");
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}/contents/{path}");

    // Mevcut dosya varsa SHA'sını al
    let existing_sha = client
        .get(&url)
        .headers(api_headers(Some(token))?)
        .send()
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.json::<ContentItem>().ok())
        .map(|item| item.sha);

    let json = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Profil JSON hatası: {e}"))?;
    let encoded = BASE64.encode(json.as_bytes());

    let body = PutContentBody {
        message: commit_message,
        content: encoded,
        sha: existing_sha,
    };

    let resp = client
        .put(&url)
        .headers(api_headers(Some(token))?)
        .json(&body)
        .send()
        .map_err(|e| format!("Profil GitHub'a gönderilemedi: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        return Err(format!("GitHub Push hatası ({status}): {text}"));
    }

    Ok(())
}

/// Kendi reposundan veya başka bir oyuncunun PUBLIC reposundan (token=None ile) tüm profilleri çeker.
pub fn pull_all_profiles(
    token: Option<&str>,
    owner: &str,
    repo_name: &str,
) -> Result<Vec<ProfileData>, String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}/contents/profiles");

    let resp = client
        .get(&url)
        .headers(api_headers(token)?)
        .send()
        .map_err(|e| format!("GitHub profilleri listelenemedi: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Ok(Vec::new());
    }
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().unwrap_or_default();
        return Err(format!("GitHub Pull hatası ({status}): {text}"));
    }

    let items: Vec<ContentItem> = resp
        .json()
        .map_err(|e| format!("Repo dosya listesi çözümlenemedi: {e}"))?;

    let mut profiles = Vec::new();
    for item in items {
        if item.item_type != "file" || !item.name.ends_with(".json") {
            continue;
        }
        let file_url = format!(
            "https://api.github.com/repos/{owner}/{repo_name}/contents/{}",
            item.path
        );
        let file_resp = client
            .get(&file_url)
            .headers(api_headers(token)?)
            .send()
            .map_err(|e| format!("{} indirilemedi: {e}", item.name))?;

        if !file_resp.status().is_success() {
            continue;
        }

        let file_item: ContentItem = file_resp
            .json()
            .map_err(|e| format!("{} çözümlenemedi: {e}", item.name))?;

        let raw_json = if let Some(b64) = file_item.content {
            let cleaned: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = BASE64
                .decode(cleaned)
                .map_err(|e| format!("{} base64 hatası: {e}", item.name))?;
            String::from_utf8(bytes).map_err(|e| format!("{} UTF-8 hatası: {e}", item.name))?
        } else if let Some(dl) = file_item.download_url {
            client
                .get(&dl)
                .headers(api_headers(token)?)
                .send()
                .map_err(|e| format!("{} indirilemedi: {e}", item.name))?
                .text()
                .map_err(|e| format!("{} okunamadı: {e}", item.name))?
        } else {
            continue;
        };

        if let Ok(profile) = serde_json::from_str::<ProfileData>(&raw_json) {
            profiles.push(profile);
        }
    }

    profiles.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(profiles)
}

#[cfg(test)]
pub fn delete_remote_profile(
    token: &str,
    owner: &str,
    repo_name: &str,
    profile_name: &str,
) -> Result<(), String> {
    let slug = slugify(profile_name);
    let path = format!("profiles/{slug}.json");
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}/contents/{path}");
    let client = http_client()?;

    let get_resp = client
        .get(&url)
        .headers(api_headers(Some(token))?)
        .send()
        .map_err(|e| format!("Uzak profil okunamadı: {e}"))?;

    if get_resp.status().as_u16() == 404 {
        return Ok(());
    }
    let item: ContentItem = get_resp
        .json()
        .map_err(|e| format!("Uzak SHA çözümlenemedi: {e}"))?;
    if item.sha.is_empty() {
        return Ok(());
    }

    let body = serde_json::json!({
        "message": format!("E2E test temizliği: {profile_name}"),
        "sha": item.sha,
    });

    let del_resp = client
        .delete(&url)
        .headers(api_headers(Some(token))?)
        .json(&body)
        .send()
        .map_err(|e| format!("Uzak profil silinemedi: {e}"))?;

    if !del_resp.status().is_success() {
        let status = del_resp.status();
        let text = del_resp.text().unwrap_or_default();
        return Err(format!("GitHub silme hatası ({status}): {text}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_readme_respects_custom_user_readme() {
        let default_gh = "# muscle-memory-vault\nKas Hafızası — E-spor Windows ayarları yedek deposu\n";
        assert!(should_replace_default_readme(default_gh, "muscle-memory-vault"));

        let generated = build_vault_readme("Tarkys666");
        assert!(generated.contains("https://github.com/Tarkys666/muscle-memory"));
        assert!(!should_replace_default_readme(&generated, "muscle-memory-vault"));

        let custom = "# My Custom CS2 Configs\nHere are my pro settings for Faceit lvl 10.";
        assert!(!should_replace_default_readme(custom, "muscle-memory-vault"));
    }
}
