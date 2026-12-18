use crate::models::HardwareSpecs;
use std::collections::HashSet;
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

/// Sistemin salt-okunur donanım model adlarını okur (CPU, GPU, RAM, Depolama/NVMe, Monitör, Anakart).
/// Gizlilik: Seri numarası, MAC adresi, disk GUID, PC adı veya kullanıcı adı ASLA okunmaz.
pub fn read_hardware_specs() -> Option<HardwareSpecs> {
    let specs = HardwareSpecs {
        cpu: read_cpu(),
        gpus: read_gpus(),
        ram_gb: read_ram_gb(),
        motherboard: read_motherboard(),
        storage: read_storage(),
        monitors: read_active_monitors(),
    };
    if specs.is_empty() { None } else { Some(specs) }
}

fn read_cpu() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            KEY_READ,
        )
        .ok()?;
    let raw: String = key.get_value("ProcessorNameString").ok()?;
    let cleaned = collapse_spaces(&raw);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn read_gpus() -> Vec<String> {
    let mut gpus = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(class_key) = hklm.open_subkey_with_flags(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
        KEY_READ,
    ) else {
        return gpus;
    };

    for sub_name in class_key.enum_keys().flatten() {
        if sub_name.len() != 4 || !sub_name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(sub) = class_key.open_subkey_with_flags(&sub_name, KEY_READ)
            && let Ok(desc) = sub.get_value::<String, _>("DriverDesc")
        {
            let name = collapse_spaces(&desc);
            let lower = name.to_ascii_lowercase();
            if name.is_empty()
                || lower.contains("microsoft basic")
                || lower.contains("remote display")
                || lower.contains("virtual")
                || lower.contains("parsec")
                || lower.contains("citrix")
            {
                continue;
            }
            if !gpus.iter().any(|g: &String| g.eq_ignore_ascii_case(&name)) {
                gpus.push(name);
            }
        }
    }
    gpus
}

fn read_ram_gb() -> Option<u32> {
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status) == 0 || status.ullTotalPhys == 0 {
            return None;
        }
        let gib = (status.ullTotalPhys as f64) / (1024.0 * 1024.0 * 1024.0);
        let rounded = gib.round().max(1.0) as u32;
        Some(rounded)
    }
}

fn read_motherboard() -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(r"HARDWARE\DESCRIPTION\System\BIOS", KEY_READ)
        .ok()?;
    let mfg = key
        .get_value::<String, _>("BaseBoardManufacturer")
        .ok()
        .map(|s| clean_oem_placeholder(&s))
        .unwrap_or_default();
    let prod = key
        .get_value::<String, _>("BaseBoardProduct")
        .ok()
        .map(|s| clean_oem_placeholder(&s))
        .unwrap_or_default();

    let combined = match (mfg.is_empty(), prod.is_empty()) {
        (true, true) => return None,
        (false, true) => mfg,
        (true, false) => prod,
        (false, false) => {
            if prod.to_ascii_lowercase().starts_with(&mfg.to_ascii_lowercase()) {
                prod
            } else {
                // Uzun "Gigabyte Technology Co., Ltd." / "ASUSTeK COMPUTER INC." öneklerini kısalt
                let short_mfg = shorten_vendor(&mfg);
                format!("{short_mfg} {prod}")
            }
        }
    };
    Some(combined)
}

fn read_storage() -> Vec<String> {
    let mut disks = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(enum_key) =
        hklm.open_subkey_with_flags(r"SYSTEM\CurrentControlSet\Services\disk\Enum", KEY_READ)
    else {
        return disks;
    };

    let count: u32 = enum_key.get_value("Count").unwrap_or(0);
    for i in 0..count.min(16) {
        let Ok(dev_path) = enum_key.get_value::<String, _>(i.to_string()) else {
            continue;
        };
        let upper = dev_path.to_ascii_uppercase();
        // Yalnızca dahili NVMe / SATA / SCSI diskleri al, USB flash / sanal diskleri atla
        if upper.starts_with("USBSTOR\\") || upper.contains("VIRTUAL") || upper.contains("MSFT_XVDD") {
            continue;
        }
        let full_reg = format!(r"SYSTEM\CurrentControlSet\Enum\{dev_path}");
        if let Ok(dev_key) = hklm.open_subkey_with_flags(&full_reg, KEY_READ)
            && let Ok(friendly) = dev_key.get_value::<String, _>("FriendlyName")
        {
            let name = collapse_spaces(&friendly);
            if !name.is_empty() && !disks.iter().any(|d: &String| d.eq_ignore_ascii_case(&name)) {
                disks.push(name);
            }
        }
    }
    disks
}

/// Şu an bağlı/aktif monitörlerin EDID `0xFC` (Monitor Name) model adlarını okur.
fn read_active_monitors() -> Vec<String> {
    let mut active_pnp_ids: Vec<String> = Vec::new();

    unsafe {
        let mut adapter_idx: u32 = 0;
        loop {
            let mut adapter: DISPLAY_DEVICEW = std::mem::zeroed();
            adapter.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), adapter_idx, &mut adapter, 0) == 0 {
                break;
            }
            adapter_idx += 1;
            if (adapter.StateFlags & DISPLAY_DEVICE_ACTIVE) == 0 {
                continue;
            }

            let mut mon_idx: u32 = 0;
            loop {
                let mut mon: DISPLAY_DEVICEW = std::mem::zeroed();
                mon.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
                if EnumDisplayDevicesW(adapter.DeviceName.as_ptr(), mon_idx, &mut mon, 0) == 0 {
                    break;
                }
                mon_idx += 1;
                if (mon.StateFlags & DISPLAY_DEVICE_ACTIVE) == 0 {
                    continue;
                }
                let dev_id = utf16_z_to_string(&mon.DeviceID);
                // Örn. "MONITOR\ACR0626\{4d36e96e-...}\0001" -> "ACR0626"
                if let Some(pnp) = dev_id.split('\\').nth(1)
                    && !pnp.is_empty()
                    && !active_pnp_ids.iter().any(|p| p.eq_ignore_ascii_case(pnp))
                {
                    active_pnp_ids.push(pnp.to_string());
                }
            }
        }
    }

    let mut monitors = Vec::new();
    let mut seen = HashSet::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(display_root) =
        hklm.open_subkey_with_flags(r"SYSTEM\CurrentControlSet\Enum\DISPLAY", KEY_READ)
    else {
        return monitors;
    };

    for pnp in &active_pnp_ids {
        let Ok(pnp_key) = display_root.open_subkey_with_flags(pnp, KEY_READ) else {
            continue;
        };
        for inst in pnp_key.enum_keys().flatten() {
            let dp_path = format!(r"{inst}\Device Parameters");
            if let Ok(dp) = pnp_key.open_subkey_with_flags(&dp_path, KEY_READ)
                && let Ok(val) = dp.get_raw_value("EDID")
                && let Some(name) = parse_edid_monitor_name(&val.bytes)
            {
                let key_lower = name.to_ascii_lowercase();
                if seen.insert(key_lower) {
                    monitors.push(name);
                }
                break;
            }
        }
    }

    monitors
}

/// 128-byte EDID bloğundaki `0xFC` (Display Product Name) descriptor'ından monitör adını çıkarır.
pub fn parse_edid_monitor_name(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 {
        return None;
    }
    for offset in [54usize, 72, 90, 108] {
        if edid[offset] == 0
            && edid[offset + 1] == 0
            && edid[offset + 2] == 0
            && edid[offset + 3] == 0xFC
        {
            let raw = &edid[offset + 5..offset + 18];
            let s: String = raw
                .iter()
                .take_while(|&&b| b != 0x0A && b != 0x00)
                .filter(|&&b| (0x20..=0x7E).contains(&b))
                .map(|&b| b as char)
                .collect();
            let cleaned = collapse_spaces(&s);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

fn utf16_z_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_oem_placeholder(s: &str) -> String {
    let c = collapse_spaces(s);
    let lower = c.to_ascii_lowercase();
    if lower.is_empty()
        || lower.contains("to be filled by")
        || lower == "default string"
        || lower == "none"
        || lower == "system manufacturer"
        || lower == "system product name"
    {
        String::new()
    } else {
        c
    }
}

fn shorten_vendor(mfg: &str) -> String {
    let lower = mfg.to_ascii_lowercase();
    if lower.starts_with("gigabyte") {
        "Gigabyte".to_string()
    } else if lower.starts_with("asustek") || lower.starts_with("asus") {
        "ASUS".to_string()
    } else if lower.starts_with("micro-star") || lower.starts_with("msi") {
        "MSI".to_string()
    } else if lower.starts_with("asrock") {
        "ASRock".to_string()
    } else if lower.starts_with("biostar") {
        "BIOSTAR".to_string()
    } else {
        mfg.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_edid_monitor_name_extracts_model() {
        let mut edid = vec![0u8; 128];
        // Descriptor 2 at offset 72: 00 00 00 FC 00 + "ZOWIE XL2546K\n"
        edid[72] = 0;
        edid[73] = 0;
        edid[74] = 0;
        edid[75] = 0xFC;
        edid[76] = 0;
        let name = b"ZOWIE XL2546K";
        edid[77..77 + name.len()].copy_from_slice(name);
        assert_eq!(
            parse_edid_monitor_name(&edid).as_deref(),
            Some("ZOWIE XL2546K")
        );
        assert!(parse_edid_monitor_name(&[0u8; 64]).is_none());
    }

    #[test]
    fn read_hardware_specs_on_host_returns_cpu_and_ram() {
        let specs = read_hardware_specs().expect("host should report hardware specs");
        assert!(specs.cpu.is_some());
        assert!(specs.ram_gb.unwrap_or(0) >= 1);
    }
}
