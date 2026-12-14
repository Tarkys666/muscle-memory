use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Uygulama şu an Yönetici (Administrator) yetkisiyle mi çalışıyor?
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut TOKEN_ELEVATION as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Mevcut exe'yi UAC istemiyle Yönetici olarak yeniden başlatır.
#[allow(dead_code)]
pub fn relaunch_as_admin() -> Result<(), String> {
    relaunch_as_admin_with_args(None)
}

/// Mevcut exe'yi opsiyonel argümanlarla UAC istemiyle Yönetici olarak yeniden başlatır.
pub fn relaunch_as_admin_with_args(args: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Exe yolu alınamadı: {e}"))?;
    let exe_w = to_wide(exe.as_os_str());
    let verb_w = to_wide(OsStr::new("runas"));
    let args_w = args.map(|a| to_wide(OsStr::new(a)));
    let args_ptr = args_w
        .as_ref()
        .map(|v| v.as_ptr())
        .unwrap_or(std::ptr::null());

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            exe_w.as_ptr(),
            args_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if (res as isize) <= 32 {
        return Err("Yönetici izni verilmedi.".into());
    }
    Ok(())
}

fn to_wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}
