use crate::models::NetworkSettings;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};

const SYSTEM_PROFILE_KEY: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile";
const TCPIP_INTERFACES_KEY: &str =
    "SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters\\Interfaces";

pub fn read_network_settings() -> Result<NetworkSettings, String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    let (network_throttling_index, system_responsiveness) =
        match hklm.open_subkey_with_flags(SYSTEM_PROFILE_KEY, KEY_READ) {
            Ok(key) => (
                key.get_value::<u32, _>("NetworkThrottlingIndex").ok(),
                key.get_value::<u32, _>("SystemResponsiveness").ok(),
            ),
            Err(_) => (None, None),
        };

    let nagle_disabled = read_nagle_disabled(&hklm);

    Ok(NetworkSettings {
        network_throttling_index,
        system_responsiveness,
        nagle_disabled,
    })
}

fn read_nagle_disabled(hklm: &RegKey) -> Option<bool> {
    let interfaces = hklm
        .open_subkey_with_flags(TCPIP_INTERFACES_KEY, KEY_READ)
        .ok()?;
    let mut found_active = false;
    let mut all_disabled = true;

    for name in interfaces.enum_keys().flatten() {
        let Ok(sub) = interfaces.open_subkey_with_flags(&name, KEY_READ) else {
            continue;
        };
        // Aktif IP adresi olan ağ arayüzlerini kontrol et
        let has_ip = sub
            .get_value::<String, _>("DhcpIPAddress")
            .ok()
            .filter(|ip| !ip.is_empty() && ip != "0.0.0.0")
            .is_some()
            || sub
                .get_value::<Vec<String>, _>("IPAddress")
                .ok()
                .map(|ips| ips.iter().any(|ip| !ip.is_empty() && ip != "0.0.0.0"))
                .unwrap_or(false);

        if !has_ip {
            continue;
        }
        found_active = true;
        let ack = sub.get_value::<u32, _>("TcpAckFrequency").ok();
        let nodelay = sub.get_value::<u32, _>("TCPNoDelay").ok();
        if ack != Some(1) || nodelay != Some(1) {
            all_disabled = false;
        }
    }

    if found_active {
        Some(all_disabled)
    } else {
        None
    }
}

pub fn apply_network_settings(settings: &NetworkSettings) -> Result<(), String> {
    let current = read_network_settings().ok();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut needs_admin = false;

    let nti_changed = settings.network_throttling_index.is_some()
        && current.as_ref().and_then(|c| c.network_throttling_index)
            != settings.network_throttling_index;
    let sr_changed = settings.system_responsiveness.is_some()
        && current.as_ref().and_then(|c| c.system_responsiveness)
            != settings.system_responsiveness;

    if nti_changed || sr_changed {
        match hklm.open_subkey_with_flags(SYSTEM_PROFILE_KEY, KEY_WRITE) {
            Ok(key) => {
                if nti_changed
                    && let Some(nti) = settings.network_throttling_index
                {
                    let _ = key.set_value("NetworkThrottlingIndex", &nti);
                }
                if sr_changed
                    && let Some(sr) = settings.system_responsiveness
                {
                    let _ = key.set_value("SystemResponsiveness", &sr.min(100));
                }
            }
            Err(_) => needs_admin = true,
        }
    }

    let nagle_changed = settings.nagle_disabled.is_some()
        && current.as_ref().and_then(|c| c.nagle_disabled) != settings.nagle_disabled;

    if nagle_changed
        && let Some(disable_nagle) = settings.nagle_disabled
    {
        match hklm.open_subkey_with_flags(TCPIP_INTERFACES_KEY, KEY_READ) {
            Ok(interfaces) => {
                for name in interfaces.enum_keys().flatten() {
                    let Ok(sub_r) = interfaces.open_subkey_with_flags(&name, KEY_READ) else {
                        continue;
                    };
                    let has_ip = sub_r
                        .get_value::<String, _>("DhcpIPAddress")
                        .ok()
                        .filter(|ip| !ip.is_empty() && ip != "0.0.0.0")
                        .is_some()
                        || sub_r
                            .get_value::<Vec<String>, _>("IPAddress")
                            .ok()
                            .map(|ips| ips.iter().any(|ip| !ip.is_empty() && ip != "0.0.0.0"))
                            .unwrap_or(false);

                    if !has_ip {
                        continue;
                    }

                    match interfaces.open_subkey_with_flags(&name, KEY_WRITE) {
                        Ok(sub_w) => {
                            if disable_nagle {
                                let _ = sub_w.set_value("TcpAckFrequency", &1u32);
                                let _ = sub_w.set_value("TCPNoDelay", &1u32);
                            } else {
                                let _ = sub_w.delete_value("TcpAckFrequency");
                                let _ = sub_w.delete_value("TCPNoDelay");
                            }
                        }
                        Err(_) => needs_admin = true,
                    }
                }
            }
            Err(_) => needs_admin = true,
        }
    }

    if needs_admin {
        Err("Ağ gecikme ayarları (Nagle / Throttling) için Yönetici yetkisi gerekli".into())
    } else {
        Ok(())
    }
}
