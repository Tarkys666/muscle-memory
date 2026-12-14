use crate::models::KeyboardSettings;
use std::ffi::c_void;
use windows_sys::Win32::UI::Accessibility::{FILTERKEYS, SKF_STICKYKEYSON, STICKYKEYS};

const FKF_FILTERKEYSON: u32 = 0x0000_0001;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETFILTERKEYS, SPI_GETKEYBOARDDELAY,
    SPI_GETKEYBOARDSPEED, SPI_GETSTICKYKEYS, SPI_SETFILTERKEYS, SPI_SETKEYBOARDDELAY,
    SPI_SETKEYBOARDSPEED, SPI_SETSTICKYKEYS, SystemParametersInfoW,
};

pub fn read_keyboard_settings() -> Result<KeyboardSettings, String> {
    let mut delay: u32 = 1;
    let mut speed: u32 = 31;

    let mut sticky = STICKYKEYS {
        cbSize: std::mem::size_of::<STICKYKEYS>() as u32,
        dwFlags: 0,
    };
    let mut filter = FILTERKEYS {
        cbSize: std::mem::size_of::<FILTERKEYS>() as u32,
        dwFlags: 0,
        iWaitMSec: 0,
        iDelayMSec: 0,
        iRepeatMSec: 0,
        iBounceMSec: 0,
    };

    unsafe {
        if SystemParametersInfoW(
            SPI_GETKEYBOARDDELAY,
            0,
            &mut delay as *mut u32 as *mut c_void,
            0,
        ) == 0
        {
            return Err("Klavye tekrar gecikmesi okunamadı".into());
        }

        if SystemParametersInfoW(
            SPI_GETKEYBOARDSPEED,
            0,
            &mut speed as *mut u32 as *mut c_void,
            0,
        ) == 0
        {
            return Err("Klavye tekrar hızı okunamadı".into());
        }

        SystemParametersInfoW(
            SPI_GETSTICKYKEYS,
            sticky.cbSize,
            &mut sticky as *mut STICKYKEYS as *mut c_void,
            0,
        );

        SystemParametersInfoW(
            SPI_GETFILTERKEYS,
            filter.cbSize,
            &mut filter as *mut FILTERKEYS as *mut c_void,
            0,
        );
    }

    Ok(KeyboardSettings {
        repeat_delay: delay,
        repeat_speed: speed,
        sticky_keys_enabled: (sticky.dwFlags & SKF_STICKYKEYSON) != 0,
        filter_keys_enabled: (filter.dwFlags & FKF_FILTERKEYSON) != 0,
    })
}

pub fn apply_keyboard_settings(settings: &KeyboardSettings) -> Result<(), String> {
    let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    let delay = settings.repeat_delay.min(3);
    let speed = settings.repeat_speed.min(31);

    unsafe {
        if SystemParametersInfoW(SPI_SETKEYBOARDDELAY, delay, std::ptr::null_mut(), flags) == 0 {
            return Err("Klavye tekrar gecikmesi uygulanamadı".into());
        }

        if SystemParametersInfoW(SPI_SETKEYBOARDSPEED, speed, std::ptr::null_mut(), flags) == 0 {
            return Err("Klavye tekrar hızı uygulanamadı".into());
        }

        let mut sticky = STICKYKEYS {
            cbSize: std::mem::size_of::<STICKYKEYS>() as u32,
            dwFlags: 0,
        };
        if SystemParametersInfoW(
            SPI_GETSTICKYKEYS,
            sticky.cbSize,
            &mut sticky as *mut STICKYKEYS as *mut c_void,
            0,
        ) != 0
        {
            if settings.sticky_keys_enabled {
                sticky.dwFlags |= SKF_STICKYKEYSON;
            } else {
                sticky.dwFlags &= !SKF_STICKYKEYSON;
            }
            SystemParametersInfoW(
                SPI_SETSTICKYKEYS,
                sticky.cbSize,
                &mut sticky as *mut STICKYKEYS as *mut c_void,
                flags,
            );
        }

        let mut filter = FILTERKEYS {
            cbSize: std::mem::size_of::<FILTERKEYS>() as u32,
            dwFlags: 0,
            iWaitMSec: 0,
            iDelayMSec: 0,
            iRepeatMSec: 0,
            iBounceMSec: 0,
        };
        if SystemParametersInfoW(
            SPI_GETFILTERKEYS,
            filter.cbSize,
            &mut filter as *mut FILTERKEYS as *mut c_void,
            0,
        ) != 0
        {
            if settings.filter_keys_enabled {
                filter.dwFlags |= FKF_FILTERKEYSON;
            } else {
                filter.dwFlags &= !FKF_FILTERKEYSON;
            }
            SystemParametersInfoW(
                SPI_SETFILTERKEYS,
                filter.cbSize,
                &mut filter as *mut FILTERKEYS as *mut c_void,
                flags,
            );
        }
    }

    Ok(())
}
