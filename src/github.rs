use crate::models::{ProfileData, ServiceStartType};
use crate::vault::slugify;
use crate::win_settings::nvidia;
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
struct UpdateRepoVisibilityBody<'a> {
    private: bool,
    visibility: &'a str,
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
        .http1_only()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|e| format!("HTTP istemcisi başlatılamadı: {}", format_req_err(&e)))
}

fn format_req_err(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut parts = vec![e.to_string()];
    let mut src = e.source();
    while let Some(s) = src {
        parts.push(s.to_string());
        src = s.source();
    }
    parts.join(" -> ")
}

fn api_headers(token: Option<&str>) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(APP_USER_AGENT));
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    headers.insert(
        "X-GitHub-Api-Version",
        HeaderValue::from_static("2022-11-28"),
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

const AUTO_README_MARKER: &str = "<!-- muscle-memory:auto-readme -->";

fn build_vault_readme(owner: &str, profiles: &[ProfileData]) -> String {
    let mut out = String::new();
    out.push_str(AUTO_README_MARKER);
    out.push('\n');
    out.push_str(
        "<p align=\"left\"><img src=\"https://raw.githubusercontent.com/Tarkys666/muscle-memory/main/assets/logo.png\" width=\"48\" alt=\"Muscle Memory\" /></p>\n\n",
    );
    out.push_str(&format!("# Muscle Memory Vault — @{owner}\n\n"));
    out.push_str(
        "Competitive Windows, NVIDIA, Services & Game CFG settings synced automatically with **[Muscle Memory](https://github.com/Tarkys666/muscle-memory)**.\n\n",
    );

    if profiles.is_empty() {
        out.push_str("_No profiles synced yet._\n\n");
    } else {
        // Özet tablo
        out.push_str("## Profiles\n\n");
        out.push_str("| Profile | Hardware | Mouse | Display | Power Plan | Games |\n");
        out.push_str("|---|---|---|---|---|---|\n");
        for p in profiles {
            let hw = p
                .hardware_note
                .as_ref()
                .filter(|h| !h.is_empty())
                .map(|h| h.summary())
                .unwrap_or_else(|| "—".into());
            let mouse = p
                .mouse
                .as_ref()
                .map(|m| {
                    format!(
                        "{}/20 · EPP {}",
                        m.speed,
                        if m.enhance_pointer_precision { "On" } else { "Off" }
                    )
                })
                .unwrap_or_else(|| "—".into());
            let disp = p
                .display
                .as_ref()
                .map(|d| format!("{}×{} @ {}Hz", d.width, d.height, d.refresh_hz))
                .unwrap_or_else(|| "—".into());
            let pwr = p
                .power
                .as_ref()
                .map(|pw| pw.active_scheme_name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "—".into());
            let games = p
                .game_configs
                .as_ref()
                .map(|gc| {
                    if gc.games.is_empty() {
                        "—".into()
                    } else {
                        gc.games
                            .iter()
                            .map(|g| g.display_name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                })
                .unwrap_or_else(|| "—".into());

            out.push_str(&format!(
                "| **{}** | {} | {} | {} | {} | {} |\n",
                md_escape(&p.name),
                md_escape(&hw),
                md_escape(&mouse),
                md_escape(&disp),
                md_escape(&pwr),
                md_escape(&games),
            ));
        }
        out.push('\n');

        // Her profil için açılır-kapanır detay
        for (idx, p) in profiles.iter().enumerate() {
            let open_attr = if idx == 0 { " open" } else { "" };
            out.push_str(&format!(
                "<details{open_attr}>\n<summary><strong>{}</strong></summary>\n\n",
                html_escape(&p.name)
            ));

            // 1. Input & Display
            out.push_str("### Input, Display & Power\n\n");
            out.push_str("| Setting | Value |\n|---|---|\n");
            if let Some(ref hw) = p.hardware_note
                && !hw.is_empty()
            {
                out.push_str(&format!("| Hardware Note | {} |\n", md_escape(&hw.summary())));
            }
            if let Some(ref m) = p.mouse {
                out.push_str(&format!("| Mouse Speed | {}/20 |\n", m.speed));
                out.push_str(&format!(
                    "| Enhance Pointer Precision (EPP) | {} |\n",
                    on_off(m.enhance_pointer_precision)
                ));
                out.push_str(&format!("| Wheel Scroll Lines | {} |\n", m.wheel_scroll_lines));
                out.push_str(&format!("| Swap Mouse Buttons | {} |\n", on_off(m.swap_buttons)));
            }
            if let Some(ref k) = p.keyboard {
                out.push_str(&format!(
                    "| Keyboard Repeat Delay / Speed | {} / {} |\n",
                    k.repeat_delay, k.repeat_speed
                ));
                out.push_str(&format!(
                    "| StickyKeys / FilterKeys | {} / {} |\n",
                    on_off(k.sticky_keys_enabled),
                    on_off(k.filter_keys_enabled)
                ));
            }
            if let Some(ref d) = p.display {
                out.push_str(&format!(
                    "| Resolution & Refresh Rate | {}×{} @ {}Hz ({}% DPI) |\n",
                    d.width, d.height, d.refresh_hz, d.dpi_scale_percent
                ));
            }
            if let Some(ref pw) = p.power {
                out.push_str(&format!("| Power Plan | {} |\n", md_escape(&pw.active_scheme_name)));
                out.push_str(&format!("| Game Mode | {} |\n", on_off(pw.game_mode_enabled)));
                if let Some(hags) = pw.hags_enabled {
                    out.push_str(&format!("| Hardware-Accelerated GPU Scheduling (HAGS) | {} |\n", on_off(hags)));
                }
            }
            out.push('\n');

            // 2. Latency, Visual, Audio & Network
            if p.gaming_latency.is_some()
                || p.visual_focus.is_some()
                || p.audio.is_some()
                || p.network.is_some()
            {
                out.push_str("### Latency, Visual & Network\n\n");
                out.push_str("| Setting | Value |\n|---|---|\n");
                if let Some(ref g) = p.gaming_latency {
                    out.push_str(&format!("| Xbox GameDVR | {} |\n", on_off(g.game_dvr_enabled)));
                    out.push_str(&format!("| Disable Fullscreen Optimizations (FSO) | {} |\n", on_off(g.fso_disabled)));
                    if let Some(mpo) = g.mpo_disabled {
                        out.push_str(&format!("| Disable MPO | {} |\n", on_off(mpo)));
                    }
                    if let Some(mq) = g.mouse_data_queue_size {
                        out.push_str(&format!("| MouseDataQueueSize | {mq} |\n"));
                    }
                    if let Some(kq) = g.keyboard_data_queue_size {
                        out.push_str(&format!("| KeyboardDataQueueSize | {kq} |\n"));
                    }
                }
                if let Some(ref v) = p.visual_focus {
                    out.push_str(&format!(
                        "| Transparency / Animations | {} / {} |\n",
                        on_off(v.transparency_enabled),
                        on_off(v.animations_enabled)
                    ));
                    out.push_str(&format!("| Notifications | {} |\n", on_off(v.notifications_enabled)));
                }
                if let Some(ref a) = p.audio {
                    let duck = match a.communications_ducking {
                        0 => "Mute all other sounds",
                        1 => "Reduce by 80%",
                        2 => "Reduce by 50%",
                        3 => "Do nothing",
                        _ => "Default",
                    };
                    out.push_str(&format!("| Communications Ducking | {duck} |\n"));
                }
                if let Some(ref n) = p.network {
                    if let Some(nagle) = n.nagle_disabled {
                        out.push_str(&format!("| Nagle Disabled (TCPNoDelay) | {} |\n", on_off(nagle)));
                    }
                    if let Some(nti) = n.network_throttling_index {
                        let lbl = if nti == 0xFFFF_FFFF {
                            "Disabled (0xFFFFFFFF)".into()
                        } else {
                            nti.to_string()
                        };
                        out.push_str(&format!("| NetworkThrottlingIndex | {lbl} |\n"));
                    }
                    if let Some(sr) = n.system_responsiveness {
                        out.push_str(&format!("| SystemResponsiveness | {sr}% |\n"));
                    }
                }
                out.push('\n');
            }

            // 3. NVIDIA (NVAPI DRS)
            if let Some(ref nv) = p.nvidia
                && !nv.drs_entries.is_empty()
            {
                let shown: Vec<_> = nv
                    .drs_entries
                    .iter()
                    .filter(|e| nvidia::is_allowed_drs_id(e.setting_id))
                    .collect();
                if !shown.is_empty() {
                    out.push_str("### NVIDIA (NVAPI DRS)\n\n");
                    out.push_str("| Setting | Value |\n|---|---|\n");
                    for e in shown {
                        let val = nvidia::format_drs_value(e.setting_id, e.value, e.is_user_defined)
                            .replace("Kapalı (Off)", "Off")
                            .replace("Açık (On)", "On")
                            .replace("3D Uygulama", "3D App")
                            .replace("Off (Limitsiz)", "Off (Unlimited)")
                            .replace("(Varsayılan)", "(Default)");
                        out.push_str(&format!("| {} | {} |\n", md_escape(&e.label), md_escape(&val)));
                    }
                    out.push('\n');
                }
            }

            // 4. Windows Services
            if let Some(ref svc) = p.services
                && !svc.entries.is_empty()
            {
                out.push_str("### Windows Services\n\n");
                out.push_str("| Service | Startup Type |\n|---|---|\n");
                for e in &svc.entries {
                    let st = match e.start_type {
                        ServiceStartType::Automatic => "Automatic",
                        ServiceStartType::AutomaticDelayed => "Automatic (Delayed)",
                        ServiceStartType::Manual => "Manual",
                        ServiceStartType::Disabled => "Disabled",
                    };
                    out.push_str(&format!("| `{}` | {st} |\n", md_escape(&e.name)));
                }
                out.push('\n');
            }

            // 5. Game Configs
            if let Some(ref gc) = p.game_configs
                && !gc.games.is_empty()
            {
                out.push_str("### Game Configs\n\n");
                for g in &gc.games {
                    let files = g
                        .files
                        .iter()
                        .map(|f| format!("`{}`", f.relative_name))
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("- **{}** — {}\n", md_escape(&g.display_name), files));
                }
                out.push('\n');
            }

            out.push_str("</details>\n\n");
        }
    }

    out.push_str("---\n\n");
    out.push_str(
        "**Back up & sync your own esports setup in one click (Open Source · GPLv3):**\n\
[Download Muscle Memory](https://github.com/Tarkys666/muscle-memory) · Quick run: `irm https://raw.githubusercontent.com/Tarkys666/muscle-memory/main/install.ps1 | iex`\n",
    );
    out
}

fn on_off(b: bool) -> &'static str {
    if b { "On" } else { "Off" }
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn should_replace_default_readme(existing: &str, repo_name: &str) -> bool {
    let trimmed = existing.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.contains(AUTO_README_MARKER) || trimmed.contains("Tarkys666/muscle-memory") {
        return true;
    }
    // Yalnızca GitHub'ın otomatik oluşturduğu kısa varsayılan README ise güncelle
    trimmed.len() < 180
        && trimmed
            .lines()
            .next()
            .map(|l| l.trim().eq_ignore_ascii_case(&format!("# {repo_name}")))
            .unwrap_or(false)
}

/// Vault reposundaki README.md'yi profil ayar tablolarıyla günceller.
/// Kullanıcının kendi özel yazdığı README'yi (marker/Muscle Memory içermiyorsa) asla ezmez.
pub fn update_vault_readme(
    token: &str,
    owner: &str,
    repo_name: &str,
    profiles: &[ProfileData],
) -> Result<(), String> {
    let client = http_client()?;
    let url = format!("https://api.github.com/repos/{owner}/{repo_name}/contents/README.md");

    let mut existing_sha: Option<String> = None;
    let get_resp = client
        .get(&url)
        .headers(api_headers(Some(token))?)
        .send()
        .map_err(|e| format!("README kontrol edilemedi: {e}"))?;

    let new_md = build_vault_readme(owner, profiles);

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
            if decoded.trim() == new_md.trim() {
                return Ok(());
            }
            if !item.sha.is_empty() {
                existing_sha = Some(item.sha);
            }
        }
    } else if get_resp.status().as_u16() != 404 {
        return Ok(());
    }

    let content_b64 = BASE64.encode(new_md.as_bytes());
    let body = PutContentBody {
        message: "Update Muscle Memory vault README",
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

fn ensure_vault_readme(token: &str, owner: &str, repo_name: &str) -> Result<(), String> {
    update_vault_readme(token, owner, repo_name, &[])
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
    let body = UpdateRepoVisibilityBody {
        private: is_private,
        visibility: if is_private { "private" } else { "public" },
    };

    let mut last_err = String::new();
    for attempt in 0..2 {
        match client
            .patch(&url)
            .headers(api_headers(Some(token))?)
            .json(&body)
            .send()
        {
            Ok(resp) => {
                if !resp.status().is_success() {
                    let status = resp.status();
                    let text = resp.text().unwrap_or_default();
                    return Err(format!("Görünürlük hatası ({status}): {text}"));
                }
                return Ok(());
            }
            Err(e) => {
                last_err = format!("Repo görünürlüğü değiştirilemedi: {}", format_req_err(&e));
                if attempt == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(600));
                }
            }
        }
    }
    Err(last_err)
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

        let generated = build_vault_readme("Tarkys666", &[]);
        assert!(generated.contains("https://github.com/Tarkys666/muscle-memory"));
        assert!(generated.contains(AUTO_README_MARKER));
        // Auto-generated README güncellenebilir olmalı
        assert!(should_replace_default_readme(&generated, "muscle-memory-vault"));

        // Kullanıcının kendi özel README'si asla ezilmemeli
        let custom = "# My Custom CS2 Configs\nHere are my pro settings for Faceit lvl 10.";
        assert!(!should_replace_default_readme(custom, "muscle-memory-vault"));
    }

    #[test]
    fn vault_readme_renders_profile_tables() {
        let p = ProfileData {
            name: "Tournament CS2".into(),
            description: String::new(),
            updated_at: "2026-12-15T00:00:00Z".into(),
            schema_version: 2,
            hardware_note: Some(crate::models::HardwareNote {
                mouse_dpi: Some(400),
                polling_rate_hz: Some(1000),
                note: String::new(),
            }),
            mouse: Some(crate::models::MouseSettings {
                speed: 10,
                enhance_pointer_precision: false,
                wheel_scroll_lines: 3,
                swap_buttons: false,
                smooth_x_curve: None,
                smooth_y_curve: None,
            }),
            keyboard: None,
            display: Some(crate::models::DisplaySettings {
                width: 1440,
                height: 1080,
                refresh_hz: 144,
                bits_per_pixel: 32,
                dpi_scale_percent: 100,
            }),
            power: None,
            gaming_latency: None,
            visual_focus: None,
            audio: None,
            network: None,
            services: None,
            game_configs: None,
            nvidia: None,
            startup: None,
        };
        let md = build_vault_readme("Tarkys666", &[p]);
        assert!(md.contains("Tournament CS2"));
        assert!(md.contains("400 DPI"));
        assert!(md.contains("10/20"));
        assert!(md.contains("1440×1080 @ 144Hz"));
        assert!(md.contains("<details open>"));
    }
}
