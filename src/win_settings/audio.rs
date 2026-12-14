use crate::models::AudioSettings;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

const AUDIO_KEY: &str = "Software\\Microsoft\\Multimedia\\Audio";

pub fn read_audio_settings() -> Result<AudioSettings, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let ducking = hkcu
        .open_subkey_with_flags(AUDIO_KEY, KEY_READ)
        .ok()
        .and_then(|k| k.get_value::<u32, _>("UserDuckingPreference").ok())
        .unwrap_or(1);

    Ok(AudioSettings {
        communications_ducking: ducking,
    })
}

pub fn apply_audio_settings(settings: &AudioSettings) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(AUDIO_KEY)
        .map_err(|e| format!("Ses registry anahtarı açılamadı: {e}"))?;

    let val = settings.communications_ducking.min(3);
    key.set_value("UserDuckingPreference", &val)
        .map_err(|e| format!("Ses kısma ayarı yazılamadı: {e}"))?;

    Ok(())
}
