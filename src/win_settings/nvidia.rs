use crate::models::{NvidiaDrsEntry, NvidiaSettings};
use std::ffi::c_void;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

const NVAPI_OK: i32 = 0;
const NVAPI_SETTING_NOT_FOUND: i32 = -160;
const NVDRS_DWORD_TYPE: u32 = 0;
const NVDRS_CURRENT_PROFILE_LOCATION: u32 = 0;

// NVAPI QueryInterface fonksiyon ID'leri (nvapi_interface.h)
const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_DRS_CREATE_SESSION: u32 = 0x0694_D52E;
const ID_DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
const ID_DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
const ID_DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
const ID_DRS_GET_BASE_PROFILE: u32 = 0xDA84_66A0;
const ID_DRS_GET_SETTING: u32 = 0x73BF_8338;
const ID_DRS_SET_SETTING: u32 = 0x577D_D202;
const ID_DRS_DELETE_PROFILE_SETTING: u32 = 0xE4A2_6362;

/// TARS-Setup ile doğrulanmış 20 resmi NVIDIA DRS setting ID'si (allowlist).
pub const ALLOWED_DRS_SETTINGS: &[(u32, &str)] = &[
    (0x00A8_79CF, "Vertical Sync (V-Sync)"),
    (0x1057_EB71, "Power Management Mode"),
    (0x00CE_2691, "Texture Filtering - Quality"),
    (0x20C1_221E, "Threaded Optimization"),
    (0x1194_F158, "Global G-SYNC Mode"),
    (0x20FD_D1F9, "Triple Buffering (OpenGL)"),
    (0x1083_5002, "Max Frame Rate"),
    (0x00AC_8497, "Shader Cache Size"),
    (0x0098_C1AC, "MFAA"),
    (0x1074_C972, "FXAA"),
    (0x00E7_3211, "Anisotropic Sample Optimization"),
    (0x002E_CAF2, "Trilinear Optimization"),
    (0x0019_BB68, "Negative LOD Bias"),
    (0x20D6_90F8, "Vulkan/OpenGL Present Method"),
    (0x101E_61A9, "Anisotropic Filtering - Level"),
    (0x10D2_BB16, "Anisotropic Filtering - Mode"),
    (0x107E_FC5B, "Antialiasing - Mode"),
    (0x10D7_73D2, "Antialiasing - Method"),
    (0x10D4_8A85, "Antialiasing - Transparency SS"),
    (0x10FC_2D9C, "Antialiasing - Transparency MS"),
];

pub fn is_allowed_drs_id(id: u32) -> bool {
    ALLOWED_DRS_SETTINGS.iter().any(|(a, _)| *a == id)
}

pub fn format_drs_value(id: u32, val: u32, is_user: bool) -> String {
    let base = match (id, val) {
        (0x00A8_79CF, 138_504_007) => "Kapalı (Off)".to_string(),
        (0x00A8_79CF, 1_199_655_232) => "Açık (On)".to_string(),
        (0x00A8_79CF, 1_620_202_130) => "3D Uygulama".to_string(),
        (0x00A8_79CF, 411_601_032) => "Fast Sync".to_string(),
        (0x1057_EB71, 0) => "Adaptive".to_string(),
        (0x1057_EB71, 1) => "Max Performance".to_string(),
        (0x1057_EB71, 5) => "Optimal Power".to_string(),
        (0x00CE_2691, 0) => "Quality".to_string(),
        (0x00CE_2691, 10) => "Performance".to_string(),
        (0x00CE_2691, 20) => "High Performance".to_string(),
        (0x00CE_2691, 4_294_967_286) => "High Quality".to_string(),
        (0x20C1_221E, 0) => "Auto".to_string(),
        (0x20C1_221E, 1) => "On".to_string(),
        (0x20C1_221E, 2) => "Off".to_string(),
        (0x1194_F158, 0) => "Off".to_string(),
        (0x1194_F158, 1) => "Fullscreen".to_string(),
        (0x1194_F158, 2) => "Fullscreen + Windowed".to_string(),
        (0x20FD_D1F9, 0) => "Off".to_string(),
        (0x20FD_D1F9, 1) => "On".to_string(),
        (0x1083_5002, 0) => "Off (Limitsiz)".to_string(),
        (0x1083_5002, fps) => format!("{fps} FPS"),
        (0x0098_C1AC, 0) | (0x1074_C972, 0) => "Off".to_string(),
        (0x0098_C1AC, 1) | (0x1074_C972, 1) => "On".to_string(),
        _ => format!("{val}"),
    };
    if is_user {
        base
    } else {
        format!("{base} (Varsayılan)")
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NvdrsBinarySetting {
    value_length: u32,
    value_data: [u8; 4096],
}

#[repr(C)]
#[derive(Copy, Clone)]
union NvdrsSettingValue {
    u32_value: u32,
    binary_value: NvdrsBinarySetting,
    wsz_value: [u16; 2048],
}

#[repr(C)]
struct NvdrsSettingV1 {
    version: u32,
    setting_name: [u16; 2048],
    setting_id: u32,
    setting_type: u32,
    setting_location: u32,
    is_current_predefined: u32,
    is_predefined_valid: u32,
    predefined_value: NvdrsSettingValue,
    current_value: NvdrsSettingValue,
}

impl NvdrsSettingV1 {
    fn new_zeroed() -> Box<Self> {
        let mut boxed: Box<Self> = unsafe { Box::new(std::mem::zeroed()) };
        boxed.version = (std::mem::size_of::<Self>() as u32) | (1 << 16);
        boxed
    }
}

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *const c_void;
type NvInitFn = unsafe extern "C" fn() -> i32;
type DrsCreateSessionFn = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type DrsDestroySessionFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsLoadSettingsFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsSaveSettingsFn = unsafe extern "C" fn(*mut c_void) -> i32;
type DrsGetBaseProfileFn = unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32;
type DrsGetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut NvdrsSettingV1) -> i32;
type DrsSetSettingFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut NvdrsSettingV1) -> i32;
type DrsDeleteProfileSettingFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u32) -> i32;

struct NvApiFuncs {
    drs_create_session: DrsCreateSessionFn,
    drs_destroy_session: DrsDestroySessionFn,
    drs_load_settings: DrsLoadSettingsFn,
    drs_save_settings: DrsSaveSettingsFn,
    drs_get_base_profile: DrsGetBaseProfileFn,
    drs_get_setting: DrsGetSettingFn,
    drs_set_setting: DrsSetSettingFn,
    drs_delete_profile_setting: DrsDeleteProfileSettingFn,
}

static NVAPI: OnceLock<Option<NvApiFuncs>> = OnceLock::new();

fn load_nvapi() -> Option<&'static NvApiFuncs> {
    NVAPI
        .get_or_init(|| unsafe {
            let mut sys_dir = [0u16; 260];
            let len = GetSystemDirectoryW(sys_dir.as_mut_ptr(), sys_dir.len() as u32) as usize;
            if len == 0 || len >= sys_dir.len() {
                return None;
            }
            let mut dll_path: Vec<u16> = sys_dir[..len].to_vec();
            for ch in "\\nvapi64.dll\0".encode_utf16() {
                dll_path.push(ch);
            }

            let module: HMODULE = LoadLibraryExW(
                dll_path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return None;
            }

            let proc = GetProcAddress(module, b"nvapi_QueryInterface\0".as_ptr())?;
            let query: QueryInterfaceFn = std::mem::transmute(proc);

            let init_ptr = query(ID_INITIALIZE);
            if init_ptr.is_null() {
                return None;
            }
            let init_fn: NvInitFn = std::mem::transmute(init_ptr);
            if init_fn() != NVAPI_OK {
                return None;
            }

            macro_rules! req {
                ($id:expr, $ty:ty) => {{
                    let p = query($id);
                    if p.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*const c_void, $ty>(p)
                }};
            }

            Some(NvApiFuncs {
                drs_create_session: req!(ID_DRS_CREATE_SESSION, DrsCreateSessionFn),
                drs_destroy_session: req!(ID_DRS_DESTROY_SESSION, DrsDestroySessionFn),
                drs_load_settings: req!(ID_DRS_LOAD_SETTINGS, DrsLoadSettingsFn),
                drs_save_settings: req!(ID_DRS_SAVE_SETTINGS, DrsSaveSettingsFn),
                drs_get_base_profile: req!(ID_DRS_GET_BASE_PROFILE, DrsGetBaseProfileFn),
                drs_get_setting: req!(ID_DRS_GET_SETTING, DrsGetSettingFn),
                drs_set_setting: req!(ID_DRS_SET_SETTING, DrsSetSettingFn),
                drs_delete_profile_setting: req!(
                    ID_DRS_DELETE_PROFILE_SETTING,
                    DrsDeleteProfileSettingFn
                ),
            })
        })
        .as_ref()
}

struct DrsSession<'a> {
    api: &'a NvApiFuncs,
    handle: *mut c_void,
    base_profile: *mut c_void,
}

impl<'a> DrsSession<'a> {
    fn open(api: &'a NvApiFuncs) -> Result<Self, String> {
        let mut handle: *mut c_void = std::ptr::null_mut();
        let st = unsafe { (api.drs_create_session)(&mut handle) };
        if st != NVAPI_OK || handle.is_null() {
            return Err(format!("NVAPI DRS oturumu açılamadı (kod: {st})"));
        }

        let st = unsafe { (api.drs_load_settings)(handle) };
        if st != NVAPI_OK {
            unsafe { (api.drs_destroy_session)(handle) };
            return Err(format!("NVAPI DRS ayarları yüklenemedi (kod: {st})"));
        }

        let mut base_profile: *mut c_void = std::ptr::null_mut();
        let st = unsafe { (api.drs_get_base_profile)(handle, &mut base_profile) };
        if st != NVAPI_OK || base_profile.is_null() {
            unsafe { (api.drs_destroy_session)(handle) };
            return Err(format!("NVAPI global profil alınamadı (kod: {st})"));
        }

        Ok(Self {
            api,
            handle,
            base_profile,
        })
    }
}

impl Drop for DrsSession<'_> {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.api.drs_destroy_session)(self.handle) };
        }
    }
}

/// Sistemde NVIDIA GPU varsa global DRS ayarlarını okur.
/// NVIDIA GPU yoksa hata vermek yerine `Ok(None)` döner.
pub fn read_nvidia_settings() -> Result<Option<NvidiaSettings>, String> {
    let Some(api) = load_nvapi() else {
        return Ok(None);
    };

    let session = DrsSession::open(api)?;
    let mut drs_entries = Vec::new();

    for &(id, label) in ALLOWED_DRS_SETTINGS {
        let mut setting = NvdrsSettingV1::new_zeroed();
        let st = unsafe {
            (api.drs_get_setting)(session.handle, session.base_profile, id, setting.as_mut())
        };

        if st == NVAPI_OK && setting.setting_type == NVDRS_DWORD_TYPE {
            let val = unsafe { setting.current_value.u32_value };
            let is_user = setting.is_current_predefined == 0
                && setting.setting_location == NVDRS_CURRENT_PROFILE_LOCATION;
            drs_entries.push(NvidiaDrsEntry {
                setting_id: id,
                label: label.to_string(),
                value: val,
                is_user_defined: is_user,
            });
        } else if st == NVAPI_SETTING_NOT_FOUND {
            drs_entries.push(NvidiaDrsEntry {
                setting_id: id,
                label: label.to_string(),
                value: 0,
                is_user_defined: false,
            });
        }
    }

    Ok(Some(NvidiaSettings { drs_entries }))
}

/// Yalnızca allowlist içindeki NVIDIA DRS ayarlarını atomik bir oturumda uygular.
pub fn apply_nvidia_settings(settings: &NvidiaSettings) -> Result<(), String> {
    let Some(api) = load_nvapi() else {
        return Err("Bu sistemde NVIDIA sürücüsü (nvapi64.dll) bulunamadı".into());
    };

    let session = DrsSession::open(api)?;
    let mut changed_any = false;

    for entry in &settings.drs_entries {
        if !is_allowed_drs_id(entry.setting_id) {
            continue;
        }

        if entry.is_user_defined {
            let mut setting = NvdrsSettingV1::new_zeroed();
            setting.setting_id = entry.setting_id;
            setting.setting_type = NVDRS_DWORD_TYPE;
            setting.current_value = NvdrsSettingValue {
                u32_value: entry.value,
            };
            let st = unsafe {
                (api.drs_set_setting)(session.handle, session.base_profile, setting.as_mut())
            };
            if st != NVAPI_OK {
                return Err(format!(
                    "{} uygulanamadı (NVAPI kod: {st}); hiçbir değişiklik kaydedilmedi",
                    entry.label
                ));
            }
            changed_any = true;
        } else {
            let st = unsafe {
                (api.drs_delete_profile_setting)(
                    session.handle,
                    session.base_profile,
                    entry.setting_id,
                )
            };
            if st != NVAPI_OK && st != NVAPI_SETTING_NOT_FOUND {
                return Err(format!(
                    "{} varsayılana döndürülemedi (NVAPI kod: {st})",
                    entry.label
                ));
            }
            if st == NVAPI_OK {
                changed_any = true;
            }
        }
    }

    if changed_any {
        let st = unsafe { (api.drs_save_settings)(session.handle) };
        if st != NVAPI_OK {
            return Err(format!("NVAPI DRS ayarları kaydedilemedi (kod: {st})"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drs_struct_size_matches_nvapi_abi() {
        assert_eq!(std::mem::size_of::<NvdrsSettingV1>(), 12320);
    }

    #[test]
    fn allowlist_blocks_unknown_drs_ids() {
        assert!(is_allowed_drs_id(0x1057_EB71)); // Power Management
        assert!(is_allowed_drs_id(0x00A8_79CF)); // V-Sync
        assert!(!is_allowed_drs_id(0xDEAD_BEEF));
    }

    #[test]
    fn read_nvidia_readonly_on_host() {
        let res = read_nvidia_settings().expect("NVAPI okuma hata vermemeli");
        if let Some(nv) = res {
            assert!(!nv.drs_entries.is_empty());
        }
    }
}
