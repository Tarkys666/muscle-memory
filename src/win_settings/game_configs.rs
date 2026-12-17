use crate::models::{CustomGameRule, GameConfigBundle, GameConfigFile, GameConfigsSettings};
use crate::vault::slugify;
use serde::Serialize;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SteamUser {
    pub steam_id3: String,
    pub persona_name: String,
    pub account_name: String,
    pub most_recent: bool,
    pub timestamp: u64,
}

const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;
const MAX_CONFIG_FILE_BYTES: u64 = 512 * 1024; // 512 KB
const ALLOWED_EXTENSIONS: &[&str] = &["cfg", "ini", "vcfg", "txt", "json", "xml", "rc"];

/// Güvenlik: Başkasının public profilindeki göreli dosya adında `..` veya mutlak yol engellenir.
pub fn is_safe_relative_name(name: &str) -> bool {
    if name.trim().is_empty() || name.contains(':') || name.starts_with('\\') || name.starts_with('/')
    {
        return false;
    }
    let path = Path::new(name);
    for comp in path.components() {
        match comp {
            Component::Normal(_) => {}
            _ => return false,
        }
    }
    true
}

/// Steam kurulum klasörünü bulur.
fn find_steam_root() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags("Software\\Valve\\Steam", KEY_READ)
        && let Ok(p) = key.get_value::<String, _>("SteamPath")
    {
        let pb = PathBuf::from(p.replace('/', "\\"));
        if pb.exists() {
            return Some(pb);
        }
    }

    for fallback in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
        r"D:\Steam",
    ] {
        let pb = PathBuf::from(fallback);
        if pb.exists() {
            return Some(pb);
        }
    }
    None
}

/// `libraryfolders.vdf` içinden tüm Steam kütüphane yollarını çıkarır.
pub fn parse_library_folders_vdf(vdf_content: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for line in vdf_content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("\"path\"") {
            let rest = rest.trim();
            if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                let unescaped = inner.replace("\\\\", "\\");
                if !unescaped.is_empty() {
                    dirs.push(PathBuf::from(unescaped));
                }
            }
        }
    }
    dirs
}

fn find_steam_libraries(steam_root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam_root.to_path_buf()];
    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(&vdf_path) {
        for lib in parse_library_folders_vdf(&text) {
            if !libs.iter().any(|p| p.eq_ignore_ascii_case(&lib)) {
                libs.push(lib);
            }
        }
    }
    libs
}

trait PathEqIgnoreCase {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool;
}

impl PathEqIgnoreCase for PathBuf {
    fn eq_ignore_ascii_case(&self, other: &Path) -> bool {
        self.to_string_lossy()
            .eq_ignore_ascii_case(&other.to_string_lossy())
    }
}

/// VDF satırından `"anahtar" "değer"` çiftini çıkarır.
fn parse_vdf_kv(line: &str) -> Option<(String, String)> {
    let mut parts = Vec::with_capacity(2);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(nc) = chars.next() {
                if nc == '\\' {
                    if let Some(esc) = chars.next() {
                        buf.push(esc);
                    }
                } else if nc == '"' {
                    break;
                } else {
                    buf.push(nc);
                }
            }
            parts.push(buf);
            if parts.len() == 2 {
                break;
            }
        }
    }
    if parts.len() == 2 {
        Some((parts[0].clone(), parts[1].clone()))
    } else {
        None
    }
}

/// Tek tırnaklı blok başlığını (ör. `"76561198012345678"`) çıkarır.
fn parse_vdf_single_quoted(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('"')?.strip_suffix('"')?;
    if inner.contains('"') {
        return None;
    }
    Some(inner.to_string())
}

/// `Steam/config/loginusers.vdf` içeriğinden Steam hesaplarını (`SteamID3`, `PersonaName`, `MostRecent`) çıkarır.
pub fn parse_loginusers_vdf(vdf_content: &str) -> Vec<SteamUser> {
    let mut users = Vec::new();
    let mut depth: i32 = 0;
    let mut current_id3: Option<String> = None;
    let mut persona_name = String::new();
    let mut account_name = String::new();
    let mut most_recent = false;
    let mut timestamp: u64 = 0;

    for raw_line in vdf_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            depth += 1;
            continue;
        }
        if line == "}" {
            if depth == 2
                && let Some(id3) = current_id3.take()
            {
                let display = if !persona_name.trim().is_empty() {
                    persona_name.trim().to_string()
                } else if !account_name.trim().is_empty() {
                    account_name.trim().to_string()
                } else {
                    format!("Steam #{id3}")
                };
                users.push(SteamUser {
                    steam_id3: id3,
                    persona_name: display,
                    account_name: account_name.trim().to_string(),
                    most_recent,
                    timestamp,
                });
                persona_name.clear();
                account_name.clear();
                most_recent = false;
                timestamp = 0;
            }
            depth = (depth - 1).max(0);
            continue;
        }

        if depth == 1 {
            if let Some(key) = parse_vdf_single_quoted(line)
                && let Ok(id64) = key.parse::<u64>()
                && id64 > STEAM_ID64_BASE
            {
                current_id3 = Some((id64 - STEAM_ID64_BASE).to_string());
                persona_name.clear();
                account_name.clear();
                most_recent = false;
                timestamp = 0;
            }
        } else if depth == 2
            && current_id3.is_some()
            && let Some((k, v)) = parse_vdf_kv(line)
        {
            if k.eq_ignore_ascii_case("PersonaName") {
                persona_name = v;
            } else if k.eq_ignore_ascii_case("AccountName") {
                account_name = v;
            } else if k.eq_ignore_ascii_case("MostRecent") {
                most_recent = v == "1";
            } else if k.eq_ignore_ascii_case("Timestamp") {
                timestamp = v.parse::<u64>().unwrap_or(0);
            }
        }
    }

    users.sort_by(|a, b| {
        b.most_recent
            .cmp(&a.most_recent)
            .then_with(|| b.timestamp.cmp(&a.timestamp))
            .then_with(|| a.persona_name.to_lowercase().cmp(&b.persona_name.to_lowercase()))
    });
    users
}

fn list_steam_users_in(steam_root: &Path) -> Vec<SteamUser> {
    let mut users = Vec::new();
    let vdf_path = steam_root.join("config").join("loginusers.vdf");
    if let Ok(text) = fs::read_to_string(&vdf_path) {
        users = parse_loginusers_vdf(&text);
    }

    // `userdata` içinde loginusers.vdf'de olmayan sayısal hesap klasörlerini de ekle
    let userdata = steam_root.join("userdata");
    if let Ok(entries) = fs::read_dir(&userdata) {
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "0" || !name.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            if !users.iter().any(|u| u.steam_id3 == name) {
                users.push(SteamUser {
                    steam_id3: name.clone(),
                    persona_name: format!("Steam #{name}"),
                    account_name: String::new(),
                    most_recent: false,
                    timestamp: 0,
                });
            }
        }
    }

    users
}

/// Bu PC'deki tüm Steam hesaplarını (en son aktif olan üstte) döner.
pub fn list_steam_users() -> Vec<SteamUser> {
    let Some(steam) = find_steam_root() else {
        return Vec::new();
    };
    list_steam_users_in(&steam)
}

/// `Steam/userdata/<steam_id>` içinden seçili veya aktif hesap klasörünü bulur.
fn find_active_steam_userdata(
    steam_root: &Path,
    app_id: &str,
    preferred_steam_id3: Option<&str>,
) -> Option<PathBuf> {
    let userdata = steam_root.join("userdata");

    // 1. Kullanıcı Ayarlar'dan belirli bir Steam hesabı seçtiyse önce onu kullan
    if let Some(pref) = preferred_steam_id3.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = userdata.join(pref).join(app_id).join("local").join("cfg");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }

    // 2. loginusers.vdf içinde MostRecent = 1 olan aktif hesabın klasörünü dene
    for u in list_steam_users_in(steam_root) {
        if u.most_recent {
            let candidate = userdata
                .join(&u.steam_id3)
                .join(app_id)
                .join("local")
                .join("cfg");
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }

    // 3. Fallback: tüm userdata hesapları arasında en son değiştirilen klasör
    let entries = fs::read_dir(&userdata).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let candidate = entry.path().join(app_id).join("local").join("cfg");
        if candidate.is_dir() {
            let modified = fs::metadata(&candidate)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                best = Some((modified, candidate));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Steam kütüphanelerinde `steamapps/common/<subpath>` arar.
fn find_steam_common_path(steam_root: &Path, relative_under_common: &str) -> Option<PathBuf> {
    for lib in find_steam_libraries(steam_root) {
        let candidate = lib
            .join("steamapps")
            .join("common")
            .join(relative_under_common);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Valorant Config klasöründe en son güncellenen hesap klasörünün `Windows` alt dizinini bulur.
fn find_valorant_config_dir() -> Option<PathBuf> {
    let local = env::var("LOCALAPPDATA").ok()?;
    let cfg_root = PathBuf::from(local).join("VALORANT").join("Saved").join("Config");
    let entries = fs::read_dir(&cfg_root).ok()?;

    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case("Windows") || name.eq_ignore_ascii_case("CrashReportClient") {
            continue;
        }
        let win_dir = entry.path().join("Windows");
        let ini = win_dir.join("GameUserSettings.ini");
        if ini.is_file() {
            let modified = fs::metadata(&ini)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                best = Some((modified, win_dir));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Kişisel kullanıcı yollarını gizlilik için `%USERPROFILE%` / `%APPDATA%` / `%LOCALAPPDATA%` ile soyutlar.
pub fn abstract_path(raw: &Path) -> String {
    let raw_str = raw.to_string_lossy().replace('/', "\\");
    for (var_name, token) in [
        ("LOCALAPPDATA", "%LOCALAPPDATA%"),
        ("APPDATA", "%APPDATA%"),
        ("USERPROFILE", "%USERPROFILE%"),
    ] {
        if let Ok(val) = env::var(var_name)
            && !val.is_empty()
            && raw_str.to_ascii_lowercase().starts_with(&val.to_ascii_lowercase())
        {
            let rest = &raw_str[val.len()..];
            return format!("{token}{}", rest.replace('\\', "/"));
        }
    }
    raw_str.replace('\\', "/")
}

/// Soyutlanmış şablon yolu mevcut PC'deki gerçek klasöre çözümler.
pub fn resolve_template_dir(template: &str, preferred_steam_id3: Option<&str>) -> Option<PathBuf> {
    let norm = template.trim().replace('\\', "/");

    if let Some(rest) = norm.strip_prefix("%STEAM_USERDATA%/") {
        let steam = find_steam_root()?;
        // Örn: "730/local/cfg" -> app_id = "730"
        let app_id = rest.split('/').next()?;
        return find_active_steam_userdata(&steam, app_id, preferred_steam_id3);
    }

    if let Some(rest) = norm.strip_prefix("%STEAM_COMMON%/") {
        let steam = find_steam_root()?;
        return find_steam_common_path(&steam, &rest.replace('/', "\\"));
    }

    if norm.eq_ignore_ascii_case("%VALORANT_CONFIG%") {
        return find_valorant_config_dir();
    }

    for (token, var_name) in [
        ("%LOCALAPPDATA%", "LOCALAPPDATA"),
        ("%APPDATA%", "APPDATA"),
        ("%USERPROFILE%", "USERPROFILE"),
    ] {
        if let Some(rest) = norm.strip_prefix(token) {
            let base = env::var(var_name).ok()?;
            let cleaned = rest.trim_start_matches('/').replace('/', "\\");
            return Some(PathBuf::from(base).join(cleaned));
        }
    }

    Some(PathBuf::from(template))
}

fn resolve_steam_userdata_dirs_for_apply_in(
    steam: &Path,
    rest: &str,
    preferred_steam_id3: Option<&str>,
    apply_to_all_steam_users: bool,
) -> Vec<PathBuf> {
    let rest_win = rest.replace('/', "\\");
    let userdata = steam.join("userdata");

    if apply_to_all_steam_users {
        let mut dirs = Vec::new();
        for u in list_steam_users_in(steam) {
            let user_root = userdata.join(&u.steam_id3);
            if user_root.is_dir() {
                dirs.push(user_root.join(&rest_win));
            }
        }
        if !dirs.is_empty() {
            return dirs;
        }
    }

    // Seçili hesap varsa (klasörü henüz yoksa bile userdata/<id> mevcutsa oluşturabilmek için)
    if let Some(pref) = preferred_steam_id3.map(str::trim).filter(|s| !s.is_empty()) {
        let user_root = userdata.join(pref);
        if user_root.is_dir() {
            return vec![user_root.join(&rest_win)];
        }
    }

    // Aktif MostRecent hesabı
    if let Some(active) = list_steam_users_in(steam).into_iter().find(|u| u.most_recent) {
        let user_root = userdata.join(&active.steam_id3);
        if user_root.is_dir() {
            return vec![user_root.join(&rest_win)];
        }
    }

    if let Some(app_id) = rest.split('/').next()
        && let Some(dir) = find_active_steam_userdata(steam, app_id, preferred_steam_id3)
    {
        return vec![dir];
    }
    Vec::new()
}

/// Uygulama aşamasında hedef klasörleri çözümler.
/// `%STEAM_USERDATA%/...` için `apply_to_all_steam_users` açıksa PC'deki tüm Steam hesaplarına yazar.
fn resolve_template_dirs_for_apply(
    template: &str,
    preferred_steam_id3: Option<&str>,
    apply_to_all_steam_users: bool,
) -> Vec<PathBuf> {
    let norm = template.trim().replace('\\', "/");

    if let Some(rest) = norm.strip_prefix("%STEAM_USERDATA%/") {
        let Some(steam) = find_steam_root() else {
            return Vec::new();
        };
        return resolve_steam_userdata_dirs_for_apply_in(
            &steam,
            rest,
            preferred_steam_id3,
            apply_to_all_steam_users,
        );
    }

    resolve_template_dir(template, preferred_steam_id3)
        .into_iter()
        .collect()
}

fn read_allowed_files_in_dir(dir: &Path, specific_names: Option<&[&str]>) -> Vec<GameConfigFile> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return files;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        if let Some(filter) = specific_names {
            if !filter.iter().any(|f| f.eq_ignore_ascii_case(fname)) {
                continue;
            }
        } else {
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| {
                    ALLOWED_EXTENSIONS
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(e))
                })
                .unwrap_or(false);
            if !ext_ok {
                continue;
            }
        }

        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_CONFIG_FILE_BYTES {
            continue;
        }

        if let Ok(content) = fs::read_to_string(&path) {
            files.push(GameConfigFile {
                relative_name: fname.to_string(),
                content,
            });
        }
    }

    files.sort_by(|a, b| a.relative_name.to_lowercase().cmp(&b.relative_name.to_lowercase()));
    files
}

/// `userdata/<SteamID3>/config/localconfig.vdf` içinden yalnızca `apps -> <AppID> -> LaunchOptions`
/// değerlerini salt-okunur olarak çıkarır (sohbet/hesap verilerine dokunmaz).
pub fn parse_steam_launch_options(vdf_content: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut pending_section: Option<String> = None;

    for raw_line in vdf_content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            stack.push(pending_section.take().unwrap_or_default());
            continue;
        }
        if line == "}" {
            stack.pop();
            pending_section = None;
            continue;
        }
        if let Some((k, v)) = parse_vdf_kv(line) {
            pending_section = None;
            if k.eq_ignore_ascii_case("LaunchOptions") && stack.len() >= 2 {
                let app_id = &stack[stack.len() - 1];
                let parent = &stack[stack.len() - 2];
                let trimmed = v.trim();
                if parent.eq_ignore_ascii_case("apps")
                    && !app_id.is_empty()
                    && app_id.chars().all(|c| c.is_ascii_digit())
                    && !trimmed.is_empty()
                {
                    result.insert(app_id.clone(), trimmed.to_string());
                }
            }
        } else if let Some(sec) = parse_vdf_single_quoted(line) {
            pending_section = Some(sec);
        }
    }

    result
}

/// Aktif veya seçili Steam hesabının `localconfig.vdf` dosyasından başlatma seçeneklerini okur.
fn read_steam_launch_options(
    steam_root: &Path,
    preferred_steam_id3: Option<&str>,
) -> HashMap<String, String> {
    const MAX_LOCALCONFIG_BYTES: u64 = 16 * 1024 * 1024;
    let userdata = steam_root.join("userdata");
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(pref) = preferred_steam_id3.map(str::trim).filter(|s| !s.is_empty()) {
        candidates.push(userdata.join(pref).join("config").join("localconfig.vdf"));
    }
    for u in list_steam_users_in(steam_root) {
        let p = userdata
            .join(&u.steam_id3)
            .join("config")
            .join("localconfig.vdf");
        if !candidates.contains(&p) {
            candidates.push(p);
        }
    }

    for path in candidates {
        if let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
            && meta.len() <= MAX_LOCALCONFIG_BYTES
            && let Ok(text) = fs::read_to_string(&path)
        {
            return parse_steam_launch_options(&text);
        }
    }
    HashMap::new()
}

/// Sistemdeki kurulu 5 e-spor oyununu + kullanıcının özel oyun kurallarını tarar.
pub fn read_game_configs(
    custom_games: &[CustomGameRule],
    disabled_ids: &[String],
    preferred_steam_id3: Option<&str>,
) -> Result<GameConfigsSettings, String> {
    let mut games = Vec::new();
    let steam_root = find_steam_root();
    let steam_launch_opts = steam_root
        .as_ref()
        .map(|s| read_steam_launch_options(s, preferred_steam_id3))
        .unwrap_or_default();
    let is_enabled = |id: &str| !disabled_ids.iter().any(|d| d.eq_ignore_ascii_case(id));

    // 1. CS2
    if is_enabled("cs2")
        && let Some(ref steam) = steam_root
        && let Some(cs2_dir) = find_active_steam_userdata(steam, "730", preferred_steam_id3)
    {
        let files = read_allowed_files_in_dir(&cs2_dir, None);
        if !files.is_empty() {
            games.push(GameConfigBundle {
                game_id: "cs2".into(),
                display_name: "Counter-Strike 2".into(),
                target_template: "%STEAM_USERDATA%/730/local/cfg".into(),
                files,
                launch_options: steam_launch_opts.get("730").cloned(),
            });
        }
    }

    // 2. Rust
    if is_enabled("rust")
        && let Some(ref steam) = steam_root
        && let Some(rust_dir) = find_steam_common_path(steam, r"Rust\cfg")
    {
        let files = read_allowed_files_in_dir(&rust_dir, Some(&["client.cfg", "keys.cfg"]));
        if !files.is_empty() {
            games.push(GameConfigBundle {
                game_id: "rust".into(),
                display_name: "Rust".into(),
                target_template: "%STEAM_COMMON%/Rust/cfg".into(),
                files,
                launch_options: steam_launch_opts.get("252490").cloned(),
            });
        }
    }

    // 3. Valorant
    if is_enabled("valorant")
        && let Some(val_dir) = find_valorant_config_dir()
    {
        let files = read_allowed_files_in_dir(&val_dir, Some(&["GameUserSettings.ini"]));
        if !files.is_empty() {
            games.push(GameConfigBundle {
                game_id: "valorant".into(),
                display_name: "Valorant".into(),
                target_template: "%VALORANT_CONFIG%".into(),
                files,
                launch_options: None,
            });
        }
    }

    // 4. Apex Legends
    if is_enabled("apex")
        && let Ok(userprofile) = env::var("USERPROFILE")
    {
        let apex_dir = PathBuf::from(&userprofile)
            .join("Saved Games")
            .join("Respawn")
            .join("Apex")
            .join("local");
        if apex_dir.is_dir() {
            let files =
                read_allowed_files_in_dir(&apex_dir, Some(&["settings.cfg", "videoconfig.txt"]));
            if !files.is_empty() {
                games.push(GameConfigBundle {
                    game_id: "apex".into(),
                    display_name: "Apex Legends".into(),
                    target_template: "%USERPROFILE%/Saved Games/Respawn/Apex/local".into(),
                    files,
                    launch_options: steam_launch_opts.get("1172470").cloned(),
                });
            }
        }
    }

    // 5. Escape from Tarkov
    if is_enabled("tarkov")
        && let Ok(appdata) = env::var("APPDATA")
    {
        let eft_dir = PathBuf::from(&appdata)
            .join("Battlestate Games")
            .join("Escape from Tarkov")
            .join("Settings");
        if eft_dir.is_dir() {
            let files = read_allowed_files_in_dir(&eft_dir, None);
            if !files.is_empty() {
                games.push(GameConfigBundle {
                    game_id: "tarkov".into(),
                    display_name: "Escape from Tarkov".into(),
                    target_template: "%APPDATA%/Battlestate Games/Escape from Tarkov/Settings"
                        .into(),
                    files,
                    launch_options: None,
                });
            }
        }
    }

    // 6. Özel Oyun Kuralları
    for rule in custom_games {
        let gid = format!("custom-{}", slugify(&rule.name));
        if !is_enabled(&gid) {
            continue;
        }
        let trimmed = rule.path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = resolve_template_dir(trimmed, preferred_steam_id3)
            .unwrap_or_else(|| PathBuf::from(trimmed));
        if p.is_file() {
            if let Some(fname) = p.file_name().and_then(|n| n.to_str())
                && let Some(parent) = p.parent()
                && let Ok(meta) = fs::metadata(&p)
                && meta.len() <= MAX_CONFIG_FILE_BYTES
                && let Ok(content) = fs::read_to_string(&p)
            {
                games.push(GameConfigBundle {
                    game_id: gid,
                    display_name: rule.name.clone(),
                    target_template: abstract_path(parent),
                    files: vec![GameConfigFile {
                        relative_name: fname.to_string(),
                        content,
                    }],
                    launch_options: None,
                });
            }
        } else if p.is_dir() {
            let files = read_allowed_files_in_dir(&p, None);
            if !files.is_empty() {
                games.push(GameConfigBundle {
                    game_id: gid,
                    display_name: rule.name.clone(),
                    target_template: abstract_path(&p),
                    files,
                    launch_options: None,
                });
            }
        }
    }

    Ok(GameConfigsSettings { games })
}

pub fn apply_game_configs(
    settings: &GameConfigsSettings,
    preferred_steam_id3: Option<&str>,
    apply_to_all_steam_users: bool,
) -> Result<(), String> {
    let mut warnings = Vec::new();

    for bundle in &settings.games {
        let target_dirs = resolve_template_dirs_for_apply(
            &bundle.target_template,
            preferred_steam_id3,
            apply_to_all_steam_users,
        );
        if target_dirs.is_empty() {
            warnings.push(format!(
                "{}: Bu PC'de oyun klasörü bulunamadı ({})",
                bundle.display_name, bundle.target_template
            ));
            continue;
        }

        for target_dir in target_dirs {
            if let Err(e) = fs::create_dir_all(&target_dir) {
                warnings.push(format!("{}: klasör açılamadı ({e})", bundle.display_name));
                continue;
            }

            for file in &bundle.files {
                if !is_safe_relative_name(&file.relative_name) {
                    warnings.push(format!(
                        "{}: güvensiz dosya adı atlandı ({})",
                        bundle.display_name, file.relative_name
                    ));
                    continue;
                }
                let dest = target_dir.join(&file.relative_name);
                if let Err(e) = fs::write(&dest, &file.content) {
                    warnings.push(format!(
                        "{}/{}: yazılamadı ({e})",
                        bundle.display_name, file.relative_name
                    ));
                }
            }
        }
    }

    if warnings.is_empty() {
        Ok(())
    } else {
        Err(warnings.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_traversal_is_blocked() {
        assert!(is_safe_relative_name("client.cfg"));
        assert!(is_safe_relative_name("GameUserSettings.ini"));
        assert!(!is_safe_relative_name("../evil.cfg"));
        assert!(!is_safe_relative_name(r"..\..\Windows\win.ini"));
        assert!(!is_safe_relative_name(r"C:\evil.cfg"));
        assert!(!is_safe_relative_name("/etc/passwd"));
    }

    #[test]
    fn steam_vdf_parser_extracts_paths() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"		"C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path"		"D:\\SteamLibrary"
    }
}
"#;
        let libs = parse_library_folders_vdf(sample);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[0], PathBuf::from(r"C:\Program Files (x86)\Steam"));
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));
    }

    #[test]
    fn loginusers_vdf_parser_extracts_and_sorts_accounts() {
        let sample = r#"
"users"
{
    "76561198000000100"
    {
        "AccountName"		"smurf_acc"
        "PersonaName"		"Smurf"
        "MostRecent"		"0"
        "Timestamp"		"1700000000"
    }
    "76561198000000200"
    {
        "AccountName"		"main_acc"
        "PersonaName"		"Tarky"
        "MostRecent"		"1"
        "Timestamp"		"1690000000"
    }
}
"#;
        let users = parse_loginusers_vdf(sample);
        assert_eq!(users.len(), 2);
        // MostRecent = 1 olan hesap ilk sırada gelmeli
        assert_eq!(users[0].persona_name, "Tarky");
        assert!(users[0].most_recent);
        assert_eq!(
            users[0].steam_id3,
            (76561198000000200u64 - STEAM_ID64_BASE).to_string()
        );
        assert_eq!(users[1].persona_name, "Smurf");
        assert!(!users[1].most_recent);
    }

    #[test]
    fn read_game_configs_readonly_does_not_fail() {
        let cfg = read_game_configs(&[], &[], None).expect("Oyun taraması hata vermemeli");
        // Sistemde kurulu oyun varsa dosyalar geçerli olmalı
        for g in &cfg.games {
            assert!(!g.files.is_empty());
        }
    }

    #[test]
    fn multi_steam_user_selection_and_apply_all_works() {
        let root = std::env::temp_dir().join(format!(
            "mm_steam_multi_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let main_id64: u64 = STEAM_ID64_BASE + 111111;
        let smurf_id64: u64 = STEAM_ID64_BASE + 222222;

        fs::create_dir_all(root.join("config")).unwrap();
        fs::create_dir_all(root.join("userdata\\111111\\730\\local\\cfg")).unwrap();
        fs::create_dir_all(root.join("userdata\\222222\\730\\local\\cfg")).unwrap();

        let vdf = format!(
            r#"
"users"
{{
    "{smurf_id64}"
    {{
        "AccountName"		"smurf"
        "PersonaName"		"SmurfAcc"
        "MostRecent"		"0"
        "Timestamp"		"1700000000"
    }}
    "{main_id64}"
    {{
        "AccountName"		"main"
        "PersonaName"		"MainAcc"
        "MostRecent"		"1"
        "Timestamp"		"1690000000"
    }}
}}
"#
        );
        fs::write(root.join("config\\loginusers.vdf"), vdf).unwrap();

        // Otomatik seçim MostRecent = 1 olan MainAcc (111111) olmalı
        let auto_dir = find_active_steam_userdata(&root, "730", None).unwrap();
        assert!(auto_dir.to_string_lossy().contains("111111"));

        // Manuel seçim SmurfAcc (222222) üzerine geçmeli
        let pref_dir = find_active_steam_userdata(&root, "730", Some("222222")).unwrap();
        assert!(pref_dir.to_string_lossy().contains("222222"));

        // Tüm hesap listesi 2 kullanıcı dönmeli ve MainAcc üstte olmalı
        let users = list_steam_users_in(&root);
        assert_eq!(users.len(), 2);
        assert_eq!(users[0].steam_id3, "111111");
        assert_eq!(users[1].steam_id3, "222222");

        // apply_to_all_steam_users = false iken tek hedef (aktif 111111)
        let single_dirs = resolve_steam_userdata_dirs_for_apply_in(&root, "730/local/cfg", None, false);
        assert_eq!(single_dirs.len(), 1);
        assert!(single_dirs[0].to_string_lossy().contains("111111"));

        // apply_to_all_steam_users = true iken HER İKİ hesaba (main + smurf) birden hedef üretilmeli
        let all_dirs = resolve_steam_userdata_dirs_for_apply_in(&root, "730/local/cfg", None, true);
        assert_eq!(all_dirs.len(), 2);
        for d in &all_dirs {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join("autoexec.cfg"), "sensitivity 1.5\n").unwrap();
        }
        assert_eq!(
            fs::read_to_string(root.join("userdata\\111111\\730\\local\\cfg\\autoexec.cfg")).unwrap(),
            "sensitivity 1.5\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("userdata\\222222\\730\\local\\cfg\\autoexec.cfg")).unwrap(),
            "sensitivity 1.5\n"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn abstract_path_hides_userprofile() {
        if let Ok(up) = env::var("USERPROFILE") {
            let raw = PathBuf::from(&up).join("Saved Games").join("TestGame");
            let abs = abstract_path(&raw);
            assert!(abs.starts_with("%USERPROFILE%/"), "Soyutlama başarısız: {abs}");
            assert!(!abs.to_lowercase().contains(&up.to_lowercase()));
        }
    }

    #[test]
    fn parse_steam_launch_options_extracts_app_ids() {
        let vdf = r#"
"UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"730"
					{
						"LastPlayed"		"1734000000"
						"LaunchOptions"		"-novid -freq 240 +exec autoexec"
					}
					"252490"
					{
						"LaunchOptions"		"-gc.buffer 2048 -high"
					}
					"1172470"
					{
						"LaunchOptions"		"   "
					}
				}
			}
		}
	}
	"friends"
	{
		"PersonaName"		"PrivateUser"
		"LaunchOptions"		"should-not-match-outside-apps"
	}
}
"#;
        let opts = parse_steam_launch_options(vdf);
        assert_eq!(
            opts.get("730").map(String::as_str),
            Some("-novid -freq 240 +exec autoexec")
        );
        assert_eq!(
            opts.get("252490").map(String::as_str),
            Some("-gc.buffer 2048 -high")
        );
        assert!(!opts.contains_key("1172470"));
        assert_eq!(opts.len(), 2);
    }
}
