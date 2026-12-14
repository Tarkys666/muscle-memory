use crate::models::{StartupAppEntry, StartupSettings};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, REG_BINARY};
use winreg::{RegKey, RegValue};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPROVED_RUN_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

/// HKCU\...\Run altındaki başlangıç uygulamalarını ve StartupApproved durumlarını okur.
/// Gizlilik için dosya yolları/argümanlar kaydedilmez; yalnızca uygulama adı ve açık/kapalı durumu tutulur.
pub fn read_startup_settings() -> Result<StartupSettings, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run_key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ) else {
        return Ok(StartupSettings {
            entries: Vec::new(),
        });
    };

    let approved_key = hkcu
        .open_subkey_with_flags(APPROVED_RUN_KEY, KEY_READ)
        .ok();

    let mut entries = Vec::new();
    for (name, _val) in run_key.enum_values().flatten() {
        let enabled = approved_key
            .as_ref()
            .and_then(|ak| ak.get_raw_value(&name).ok())
            .and_then(|raw| raw.bytes.first().copied())
            .map(|first_byte| first_byte == 0x02 || first_byte == 0x06)
            .unwrap_or(true);

        entries.push(StartupAppEntry { name, enabled });
    }

    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(StartupSettings { entries })
}

/// Yalnızca bu PC'deki mevcut HKCU Run uygulamalarının açık/kapalı (StartupApproved) durumunu uygular.
/// Asla yeni çalıştırılabilir dosya eklemez.
pub fn apply_startup_settings(settings: &StartupSettings) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run_key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ) else {
        return Ok(());
    };

    let existing_names: Vec<String> = run_key
        .enum_values()
        .flatten()
        .map(|(n, _)| n)
        .collect();

    let (approved_key, _) = hkcu
        .create_subkey(APPROVED_RUN_KEY)
        .map_err(|e| format!("StartupApproved anahtarı açılamadı: {e}"))?;

    for entry in &settings.entries {
        let Some(actual_name) = existing_names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(&entry.name))
        else {
            continue;
        };

        let mut bytes = [0u8; 12];
        bytes[0] = if entry.enabled { 0x02 } else { 0x03 };

        let val = RegValue {
            bytes: bytes.to_vec(),
            vtype: REG_BINARY,
        };
        let _ = approved_key.set_raw_value(actual_name, &val);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_startup_readonly_works() {
        let st = read_startup_settings().expect("Startup okuma hata vermemeli");
        let _ = st.entries.len();
    }
}
