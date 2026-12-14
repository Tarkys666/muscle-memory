use crate::models::MouseSettings;
use std::ffi::c_void;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETWHEELSCROLLLINES,
    SPI_SETMOUSE, SPI_SETMOUSEBUTTONSWAP, SPI_SETMOUSESPEED, SPI_SETWHEELSCROLLLINES,
    SM_SWAPBUTTON, GetSystemMetrics, SystemParametersInfoW,
};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::{RegKey, RegValue};

pub fn read_mouse_settings() -> Result<MouseSettings, String> {
    let mut speed: u32 = 10;
    let mut mouse_params: [i32; 3] = [0, 0, 0];
    let mut wheel_lines: u32 = 3;

    unsafe {
        if SystemParametersInfoW(
            SPI_GETMOUSESPEED,
            0,
            &mut speed as *mut u32 as *mut c_void,
            0,
        ) == 0
        {
            return Err("Fare hızı okunamadı".into());
        }

        if SystemParametersInfoW(
            SPI_GETMOUSE,
            0,
            mouse_params.as_mut_ptr() as *mut c_void,
            0,
        ) == 0
        {
            return Err("Fare ivme (EPP) ayarı okunamadı".into());
        }

        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            &mut wheel_lines as *mut u32 as *mut c_void,
            0,
        );
    }

    let swap_buttons = unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 };
    let enhance_pointer_precision = mouse_params[2] != 0;

    let (smooth_x_curve, smooth_y_curve) = read_smooth_curves();

    Ok(MouseSettings {
        speed,
        enhance_pointer_precision,
        wheel_scroll_lines: wheel_lines,
        swap_buttons,
        smooth_x_curve,
        smooth_y_curve,
    })
}

fn read_smooth_curves() -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags("Control Panel\\Mouse", KEY_READ) else {
        return (None, None);
    };
    let x = key.get_raw_value("SmoothMouseXCurve").ok().map(|v| v.bytes);
    let y = key.get_raw_value("SmoothMouseYCurve").ok().map(|v| v.bytes);
    (x, y)
}

pub fn apply_mouse_settings(settings: &MouseSettings) -> Result<(), String> {
    let speed = settings.speed.clamp(1, 20);
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;

    // EPP açıkken standart eşikler [6, 10, 1], kapalıyken [0, 0, 0]
    let mut mouse_params: [i32; 3] = if settings.enhance_pointer_precision {
        [6, 10, 1]
    } else {
        [0, 0, 0]
    };

    unsafe {
        if SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            speed as usize as *mut c_void,
            flags,
        ) == 0
        {
            return Err("Fare hızı uygulanamadı".into());
        }

        if SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            mouse_params.as_mut_ptr() as *mut c_void,
            flags,
        ) == 0
        {
            return Err("Fare ivme (EPP) ayarı uygulanamadı".into());
        }

        SystemParametersInfoW(
            SPI_SETWHEELSCROLLLINES,
            settings.wheel_scroll_lines,
            std::ptr::null_mut(),
            flags,
        );

        SystemParametersInfoW(
            SPI_SETMOUSEBUTTONSWAP,
            if settings.swap_buttons { 1 } else { 0 },
            std::ptr::null_mut(),
            flags,
        );
    }

    // Eğriler varsa registry'e yaz
    if settings.smooth_x_curve.is_some() || settings.smooth_y_curve.is_some() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags("Control Panel\\Mouse", KEY_WRITE) {
            if let Some(ref x) = settings.smooth_x_curve {
                let val = RegValue {
                    bytes: x.clone(),
                    vtype: winreg::enums::REG_BINARY,
                };
                let _ = key.set_raw_value("SmoothMouseXCurve", &val);
            }
            if let Some(ref y) = settings.smooth_y_curve {
                let val = RegValue {
                    bytes: y.clone(),
                    vtype: winreg::enums::REG_BINARY,
                };
                let _ = key.set_raw_value("SmoothMouseYCurve", &val);
            }
        }
    }

    Ok(())
}
