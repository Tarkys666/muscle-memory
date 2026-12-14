use crate::models::PowerSettings;
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const GUID_HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const GUID_ULTIMATE_PERFORMANCE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

pub fn read_power_settings() -> Result<PowerSettings, String> {
    let (guid, name) = read_active_power_scheme()?;
    let game_mode_enabled = read_game_mode();
    let hags_enabled = read_hags();

    Ok(PowerSettings {
        active_scheme_guid: guid,
        active_scheme_name: name,
        game_mode_enabled,
        hags_enabled,
    })
}

fn extract_guid_and_name(line: &str) -> Option<(String, String)> {
    let guid = line
        .split_whitespace()
        .find(|tok| tok.len() == 36 && tok.chars().filter(|&c| c == '-').count() == 4)?
        .to_ascii_lowercase();

    let name = line
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap_or("Bilinmeyen Plan")
        .trim()
        .to_string();

    Some((guid, name))
}

fn run_powercfg_utf8(args: &[&str]) -> Option<String> {
    let joined = args.join(" ");
    let cmd = format!("chcp 65001 >nul && powercfg {joined}");
    let out = Command::new("cmd")
        .args(["/C", &cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn read_active_power_scheme() -> Result<(String, String), String> {
    let text = run_powercfg_utf8(&["/getactivescheme"])
        .ok_or_else(|| "powercfg çalıştırılamadı".to_string())?;
    extract_guid_and_name(&text).ok_or_else(|| "Aktif güç planı GUID okunamadı".to_string())
}

fn list_power_schemes() -> Vec<(String, String)> {
    let Some(text) = run_powercfg_utf8(&["/list"]) else {
        return Vec::new();
    };
    text.lines().filter_map(extract_guid_and_name).collect()
}

fn canonical_plan_kind(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if lower.contains("ultimate") || lower.contains("nihai") {
        Some("ultimate")
    } else if lower.contains("high performance") || lower.contains("yüksek performans") {
        Some("high")
    } else if lower.contains("balanced") || lower.contains("dengeli") {
        Some("balanced")
    } else if lower.contains("power saver") || lower.contains("güç tasarrufu") {
        Some("saver")
    } else {
        None
    }
}

/// Hedef plan adına göre mevcut sistemdeki güç planlarından eşleşen GUID'yi bulur.
pub fn find_matching_scheme_guid(
    schemes: &[(String, String)],
    target_name: &str,
) -> Option<String> {
    // 1. Birebir isim eşleşmesi
    if let Some((g, _)) = schemes
        .iter()
        .find(|(_, n)| n.eq_ignore_ascii_case(target_name.trim()))
    {
        return Some(g.clone());
    }
    // 2. Kanonik plan türü eşleşmesi (TR/EN farklı dillerdeki Windows'lar arası)
    if let Some(target_kind) = canonical_plan_kind(target_name)
        && let Some((g, _)) = schemes
            .iter()
            .find(|(_, n)| canonical_plan_kind(n) == Some(target_kind))
    {
        return Some(g.clone());
    }
    None
}

fn try_set_active_guid(guid: &str) -> bool {
    Command::new("powercfg")
        .args(["/setactive", guid])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn try_duplicate_and_activate(template_guid: &str) -> Option<String> {
    let out = Command::new("powercfg")
        .args(["/duplicatescheme", template_guid])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (new_guid, _) = extract_guid_and_name(&text)?;
    if try_set_active_guid(&new_guid) {
        Some(new_guid)
    } else {
        None
    }
}

fn read_game_mode() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags("Software\\Microsoft\\GameBar", KEY_READ)
        && let Ok(val) = key.get_value::<u32, _>("AutoGameModeEnabled")
    {
        return val != 0;
    }
    true
}

fn read_hags() -> Option<bool> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers",
            KEY_READ,
        )
        .ok()?;
    let val: u32 = key.get_value("HwSchMode").ok()?;
    Some(val == 2)
}

pub fn apply_power_settings(settings: &PowerSettings) -> Result<(), String> {
    if !settings.active_scheme_guid.is_empty() {
        // 1. Önce kayıtlı GUID ile dene
        let mut applied = try_set_active_guid(&settings.active_scheme_guid);

        // 2. Bu PC'de GUID yoksa plan adına / dil-bağımsız kanonik türe göre eşleştir
        if !applied && !settings.active_scheme_name.is_empty() {
            let schemes = list_power_schemes();
            if let Some(matched_guid) =
                find_matching_scheme_guid(&schemes, &settings.active_scheme_name)
            {
                applied = try_set_active_guid(&matched_guid);
            }
        }

        // 3. Hâlâ yoksa Ultimate veya High Performance planını otomatik oluşturup aktif et
        if !applied {
            let template = match canonical_plan_kind(&settings.active_scheme_name) {
                Some("ultimate") => Some(GUID_ULTIMATE_PERFORMANCE),
                Some("high") => Some(GUID_HIGH_PERFORMANCE),
                _ => None,
            };
            if let Some(tpl) = template {
                applied = try_duplicate_and_activate(tpl).is_some();
            }
        }

        if !applied {
            return Err(format!(
                "Güç planı uygulanamadı: '{}' ({})",
                settings.active_scheme_name, settings.active_scheme_guid
            ));
        }
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\Microsoft\\GameBar") {
        let _ = key.set_value(
            "AutoGameModeEnabled",
            &(if settings.game_mode_enabled { 1u32 } else { 0u32 }),
        );
    }

    // HAGS yazmak yönetici izni ister; sadece izin varsa güncelle
    if let Some(hags) = settings.hags_enabled {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        if let Ok(key) = hklm.open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers",
            KEY_WRITE,
        ) {
            let _ = key.set_value("HwSchMode", &(if hags { 2u32 } else { 1u32 }));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_language_power_plan_matching() {
        let schemes = vec![
            (
                "381b4222-f694-41f0-9685-ff5bb260df2e".to_string(),
                "Dengeli".to_string(),
            ),
            (
                "11111111-2222-3333-4444-555555555555".to_string(),
                "Nihai Performans".to_string(),
            ),
        ];

        assert_eq!(
            find_matching_scheme_guid(&schemes, "Ultimate Performance").as_deref(),
            Some("11111111-2222-3333-4444-555555555555")
        );
        assert_eq!(
            find_matching_scheme_guid(&schemes, "Balanced").as_deref(),
            Some("381b4222-f694-41f0-9685-ff5bb260df2e")
        );
    }
}
