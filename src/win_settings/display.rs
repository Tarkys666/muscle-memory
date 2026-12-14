use crate::models::DisplaySettings;
use windows_sys::Win32::Graphics::Gdi::{
    CDS_TEST, CDS_UPDATEREGISTRY, ChangeDisplaySettingsW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_BITSPERPEL, DM_DISPLAYFREQUENCY, DM_PELSWIDTH, DM_PELSHEIGHT, ENUM_CURRENT_SETTINGS,
    EnumDisplaySettingsW,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

pub fn read_display_settings() -> Result<DisplaySettings, String> {
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;

    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if ok == 0 {
        return Err("Ekran çözünürlüğü ve Hz bilgisi okunamadı".into());
    }

    let dpi_scale_percent = read_dpi_scale_percent();

    Ok(DisplaySettings {
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        refresh_hz: mode.dmDisplayFrequency,
        bits_per_pixel: mode.dmBitsPerPel,
        dpi_scale_percent,
    })
}

fn read_dpi_scale_percent() -> u32 {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags("Control Panel\\Desktop\\WindowMetrics", KEY_READ)
        && let Ok(log_pixels) = key.get_value::<u32, _>("AppliedDPI")
        && log_pixels > 0
    {
        return ((log_pixels as f32 / 96.0) * 100.0).round() as u32;
    }
    if let Ok(key) = hkcu.open_subkey_with_flags("Control Panel\\Desktop", KEY_READ)
        && let Ok(log_pixels) = key.get_value::<u32, _>("LogPixels")
        && log_pixels > 0
    {
        return ((log_pixels as f32 / 96.0) * 100.0).round() as u32;
    }
    100
}

pub fn apply_display_settings(settings: &DisplaySettings) -> Result<(), String> {
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;

    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if ok == 0 {
        return Err("Mevcut ekran modu okunamadı".into());
    }

    // Zaten aynıysa ekranı gereksiz yere karartma
    if mode.dmPelsWidth == settings.width
        && mode.dmPelsHeight == settings.height
        && mode.dmDisplayFrequency == settings.refresh_hz
    {
        return Ok(());
    }

    mode.dmPelsWidth = settings.width;
    mode.dmPelsHeight = settings.height;
    mode.dmDisplayFrequency = settings.refresh_hz;
    if settings.bits_per_pixel > 0 {
        mode.dmBitsPerPel = settings.bits_per_pixel;
    }
    mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;

    // Önce monitör bu modu destekliyor mu test et
    let test_res = unsafe { ChangeDisplaySettingsW(&mode, CDS_TEST) };
    if test_res != DISP_CHANGE_SUCCESSFUL {
        return Err(format!(
            "Monitör {}x{} @{}Hz modunu desteklemiyor (kod: {})",
            settings.width, settings.height, settings.refresh_hz, test_res
        ));
    }

    let apply_res = unsafe { ChangeDisplaySettingsW(&mode, CDS_UPDATEREGISTRY) };
    if apply_res != DISP_CHANGE_SUCCESSFUL {
        return Err(format!("Ekran ayarı uygulanamadı (kod: {})", apply_res));
    }

    Ok(())
}
