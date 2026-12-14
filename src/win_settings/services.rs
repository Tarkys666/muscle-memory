use crate::models::{ServiceEntry, ServiceStartType, ServicesSettings};
use crate::win_settings::admin;
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

const CREATE_NO_WINDOW: u32 = 0x08000000;

/// E-sporcuların güvenli şekilde yönettiği bilinen Windows servisleri (allowlist).
/// Başka bir profilde allowlist dışındaki kritik bir servis adı gelse bile ASLA dokunulmaz.
pub const SAFE_ESPORTS_SERVICES: &[(&str, &str)] = &[
    ("SysMain", "SysMain (Superfetch)"),
    ("DiagTrack", "Telemetri (DiagTrack)"),
    ("WSearch", "Windows Search (Dizin)"),
    ("Spooler", "Yazıcı (Print Spooler)"),
    ("WerSvc", "Windows Hata Raporlama"),
    ("MapsBroker", "İndirilen Haritalar"),
    ("XblAuthManager", "Xbox Live Kimlik Doğrulama"),
    ("XblGameSave", "Xbox Live Oyun Kaydetme"),
    ("XboxGipSvc", "Xbox Aksesuar Yönetimi"),
    ("bthserv", "Bluetooth Destek Hizmeti"),
];

pub fn is_allowed_service(name: &str) -> bool {
    SAFE_ESPORTS_SERVICES
        .iter()
        .any(|(allowed, _)| allowed.eq_ignore_ascii_case(name))
}

pub fn read_services_settings() -> Result<ServicesSettings, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut entries = Vec::new();

    for &(svc_name, display) in SAFE_ESPORTS_SERVICES {
        let key_path = format!("SYSTEM\\CurrentControlSet\\Services\\{svc_name}");
        let Ok(key) = hklm.open_subkey_with_flags(&key_path, KEY_READ) else {
            continue;
        };

        let Ok(start_val) = key.get_value::<u32, _>("Start") else {
            continue;
        };

        let delayed = key
            .get_value::<u32, _>("DelayedAutostart")
            .ok()
            .map(|v| v != 0)
            .unwrap_or(false);

        let start_type = match start_val {
            2 if delayed => ServiceStartType::AutomaticDelayed,
            2 => ServiceStartType::Automatic,
            3 => ServiceStartType::Manual,
            4 => ServiceStartType::Disabled,
            _ => ServiceStartType::Manual,
        };

        entries.push(ServiceEntry {
            name: svc_name.to_string(),
            display_name: display.to_string(),
            start_type,
        });
    }

    Ok(ServicesSettings { entries })
}

pub fn apply_services_settings(settings: &ServicesSettings) -> Result<(), String> {
    let current = read_services_settings().ok();

    let pending: Vec<_> = settings
        .entries
        .iter()
        .filter(|entry| {
            if !is_allowed_service(&entry.name) {
                return false;
            }
            if let Some(ref cur) = current
                && let Some(cur_entry) = cur
                    .entries
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(&entry.name))
                && cur_entry.start_type == entry.start_type
            {
                return false;
            }
            true
        })
        .collect();

    if pending.is_empty() {
        return Ok(());
    }

    if !admin::is_elevated() {
        return Err("Windows servislerini değiştirmek için Yönetici yetkisi gerekli".into());
    }

    let mut errors = Vec::new();

    for entry in pending {

        let out = Command::new("sc")
            .args(["config", &entry.name, "start=", entry.start_type.sc_arg()])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match out {
            Ok(o) if o.status.success() => {
                // Devre dışı bırakıldıysa çalışıyorsa durdur
                if entry.start_type == ServiceStartType::Disabled {
                    let _ = Command::new("sc")
                        .args(["stop", &entry.name])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status();
                }
            }
            Ok(o) => {
                let msg = String::from_utf8_lossy(&o.stdout).trim().to_string();
                errors.push(format!("{} ({})", entry.name, msg));
            }
            Err(e) => errors.push(format!("{}: {e}", entry.name)),
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("Bazı servisler değiştirilemedi: {}", errors.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_blocks_critical_services() {
        assert!(is_allowed_service("SysMain"));
        assert!(is_allowed_service("diagtrack"));
        assert!(!is_allowed_service("RpcSs"));
        assert!(!is_allowed_service("Audiosrv"));
        assert!(!is_allowed_service("WinDefend"));
    }

    #[test]
    fn read_services_readonly() {
        let svc = read_services_settings().expect("Servisler okunabilmeli");
        assert!(!svc.entries.is_empty());
    }
}
