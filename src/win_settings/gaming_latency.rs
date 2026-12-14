use crate::models::GamingLatencySettings;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

pub fn read_gaming_latency_settings() -> Result<GamingLatencySettings, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    // GameDVR / Xbox Game Bar arka plan kaydı
    let app_capture = hkcu
        .open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR",
            KEY_READ,
        )
        .ok()
        .and_then(|k| k.get_value::<u32, _>("AppCaptureEnabled").ok());

    let dvr_store = hkcu
        .open_subkey_with_flags("System\\GameConfigStore", KEY_READ)
        .ok();

    let dvr_enabled_store = dvr_store
        .as_ref()
        .and_then(|k| k.get_value::<u32, _>("GameDVR_Enabled").ok());

    let game_dvr_enabled = match (app_capture, dvr_enabled_store) {
        (Some(0), _) | (_, Some(0)) => false,
        (Some(_), _) | (_, Some(_)) => true,
        (None, None) => true,
    };

    // Tam Ekran İyileştirmeleri (FSO): GameDVR_FSEBehaviorMode == 2 => devre dışı
    let fso_disabled = dvr_store
        .as_ref()
        .and_then(|k| k.get_value::<u32, _>("GameDVR_FSEBehaviorMode").ok())
        .map(|v| v == 2)
        .unwrap_or(false);

    // MPO (Multi-Plane Overlay): OverlayTestMode == 5 => devre dışı
    let mpo_disabled = hklm
        .open_subkey_with_flags("SOFTWARE\\Microsoft\\Windows\\Dwm", KEY_READ)
        .ok()
        .map(|k| k.get_value::<u32, _>("OverlayTestMode").ok() == Some(5));

    // Fare & Klavye veri kuyruğu boyutu
    let mouse_data_queue_size = hklm
        .open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Services\\mouclass\\Parameters",
            KEY_READ,
        )
        .ok()
        .and_then(|k| k.get_value::<u32, _>("MouseDataQueueSize").ok());

    let keyboard_data_queue_size = hklm
        .open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Services\\kbdclass\\Parameters",
            KEY_READ,
        )
        .ok()
        .and_then(|k| k.get_value::<u32, _>("KeyboardDataQueueSize").ok());

    Ok(GamingLatencySettings {
        game_dvr_enabled,
        fso_disabled,
        mpo_disabled,
        mouse_data_queue_size,
        keyboard_data_queue_size,
    })
}

pub fn apply_gaming_latency_settings(settings: &GamingLatencySettings) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut warnings = Vec::new();

    // GameDVR (HKCU — admin gerekmez)
    let dvr_val: u32 = if settings.game_dvr_enabled { 1 } else { 0 };
    if let Ok((key, _)) =
        hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR")
    {
        let _ = key.set_value("AppCaptureEnabled", &dvr_val);
    }
    if let Ok((key, _)) = hkcu.create_subkey("System\\GameConfigStore") {
        let _ = key.set_value("GameDVR_Enabled", &dvr_val);
        let fse_mode: u32 = if settings.fso_disabled { 2 } else { 0 };
        let _ = key.set_value("GameDVR_FSEBehaviorMode", &fse_mode);
        let _ = key.set_value("GameDVR_HonorUserFSEBehaviorMode", &1u32);
    }

    // HKLM ayarları (Admin gerekir — mevcut değer zaten aynıysa yazma)
    let current = read_gaming_latency_settings().ok();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut needs_admin = false;

    if let Some(mpo_off) = settings.mpo_disabled
        && current.as_ref().and_then(|c| c.mpo_disabled) != Some(mpo_off)
    {
        match hklm.open_subkey_with_flags("SOFTWARE\\Microsoft\\Windows\\Dwm", KEY_WRITE) {
            Ok(key) => {
                if mpo_off {
                    let _ = key.set_value("OverlayTestMode", &5u32);
                } else {
                    let _ = key.delete_value("OverlayTestMode");
                }
            }
            Err(_) => needs_admin = true,
        }
    }

    if let Some(mq) = settings.mouse_data_queue_size
        && current.as_ref().and_then(|c| c.mouse_data_queue_size) != Some(mq)
    {
        match hklm.open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Services\\mouclass\\Parameters",
            KEY_WRITE,
        ) {
            Ok(key) => {
                let _ = key.set_value("MouseDataQueueSize", &mq.clamp(16, 200));
            }
            Err(_) => needs_admin = true,
        }
    }

    if let Some(kq) = settings.keyboard_data_queue_size
        && current.as_ref().and_then(|c| c.keyboard_data_queue_size) != Some(kq)
    {
        match hklm.open_subkey_with_flags(
            "SYSTEM\\CurrentControlSet\\Services\\kbdclass\\Parameters",
            KEY_WRITE,
        ) {
            Ok(key) => {
                let _ = key.set_value("KeyboardDataQueueSize", &kq.clamp(16, 200));
            }
            Err(_) => needs_admin = true,
        }
    }

    if needs_admin {
        warnings.push("MPO / Kuyruk boyutları için Yönetici yetkisi gerekli (HKCU uygulandı)");
    }

    if warnings.is_empty() {
        Ok(())
    } else {
        Err(warnings.join("; "))
    }
}
