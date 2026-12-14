use crate::models::VisualFocusSettings;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETCLIENTAREAANIMATION, SPI_SETCLIENTAREAANIMATION,
    SystemParametersInfoW,
};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const USB_SUBGROUP_GUID: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const USB_SELECTIVE_SUSPEND_GUID: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

pub fn read_visual_focus_settings() -> Result<VisualFocusSettings, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let transparency_enabled = hkcu
        .open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
            KEY_READ,
        )
        .ok()
        .and_then(|k| k.get_value::<u32, _>("EnableTransparency").ok())
        .map(|v| v != 0)
        .unwrap_or(true);

    let mut anim: i32 = 1;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut anim as *mut i32 as *mut c_void,
            0,
        );
    }
    let animations_enabled = anim != 0;

    let notifications_enabled = hkcu
        .open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications",
            KEY_READ,
        )
        .ok()
        .and_then(|k| k.get_value::<u32, _>("ToastEnabled").ok())
        .map(|v| v != 0)
        .unwrap_or(true);

    let usb_selective_suspend_ac = read_usb_selective_suspend_ac();

    Ok(VisualFocusSettings {
        transparency_enabled,
        animations_enabled,
        notifications_enabled,
        usb_selective_suspend_ac,
    })
}

fn read_usb_selective_suspend_ac() -> Option<bool> {
    let out = Command::new("powercfg")
        .args([
            "/query",
            "SCHEME_CURRENT",
            USB_SUBGROUP_GUID,
            USB_SELECTIVE_SUSPEND_GUID,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;

    if !out.status.success() {
        return None;
    }

    let text = String::from_utf8_lossy(&out.stdout);
    // "Current AC Power Setting Index: 0x00000000" veya Türkçe eşdeğeri -> ilk 0x... AC değeri
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if (lower.contains("ac") || lower.contains("priz"))
            && let Some(hex_tok) = line.split_whitespace().find(|t| t.starts_with("0x"))
            && let Ok(val) = u32::from_str_radix(hex_tok.trim_start_matches("0x"), 16)
        {
            return Some(val != 0);
        }
    }
    None
}

pub fn apply_visual_focus_settings(settings: &VisualFocusSettings) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;

    if let Ok((key, _)) =
        hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
    {
        let _ = key.set_value(
            "EnableTransparency",
            &(if settings.transparency_enabled { 1u32 } else { 0u32 }),
        );
    }

    unsafe {
        let anim_ptr = if settings.animations_enabled {
            1usize as *mut c_void
        } else {
            std::ptr::null_mut()
        };
        SystemParametersInfoW(SPI_SETCLIENTAREAANIMATION, 0, anim_ptr, flags);
    }

    if let Ok((key, _)) =
        hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications")
    {
        let _ = key.set_value(
            "ToastEnabled",
            &(if settings.notifications_enabled { 1u32 } else { 0u32 }),
        );
    }

    if let Some(usb_suspend) = settings.usb_selective_suspend_ac {
        let val = if usb_suspend { "1" } else { "0" };
        let _ = Command::new("powercfg")
            .args([
                "/setacvalueindex",
                "SCHEME_CURRENT",
                USB_SUBGROUP_GUID,
                USB_SELECTIVE_SUSPEND_GUID,
                val,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        let _ = Command::new("powercfg")
            .args(["/setactive", "SCHEME_CURRENT"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    Ok(())
}
