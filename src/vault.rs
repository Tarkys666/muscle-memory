use crate::models::{AppConfig, ProfileData};
use chrono::Utc;
use directories::ProjectDirs;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_PROFILES: usize = 9;
pub const MAX_ROLLBACK_SNAPSHOTS: usize = 10;
pub const MAX_PROFILE_HISTORY: usize = 20;

/// Atomik dosya yazımı: önce aynı dizinde `.tmp` dosyasına yazar, ardından hedefle değiştirir.
fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Klasör oluşturulamadı ({}): {e}", parent.display()))?;
    }
    let tmp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, content).map_err(|e| format!("Geçici dosya yazılamadı: {e}"))?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Atomik dosya yazımı başarısız: {e}"));
    }
    Ok(())
}

/// Bir klasördeki `.json` snapshot dosyalarını ad sırasına göre en yeni `max_keep` tanesini tutar.
fn prune_old_json_files(dir: &Path, max_keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                let name = p.file_name()?.to_string_lossy().to_string();
                Some((name, p))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_path) in files.into_iter().skip(max_keep) {
        let _ = fs::remove_file(old_path);
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct RollbackEntry {
    pub id: String,
    pub label: String,
    pub created_at: String,
}

/// 12 modülün her biri için kaynak profil indeksi (`None` = dahil etme).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default)]
pub struct MixSources {
    pub mouse: Option<usize>,
    pub keyboard: Option<usize>,
    pub display: Option<usize>,
    pub power: Option<usize>,
    pub gaming_latency: Option<usize>,
    pub visual_focus: Option<usize>,
    pub audio: Option<usize>,
    pub network: Option<usize>,
    pub services: Option<usize>,
    pub game_configs: Option<usize>,
    pub nvidia: Option<usize>,
    pub startup: Option<usize>,
}

/// Farklı profillerden seçilen modülleri birleştirerek yeni bir karma profil üretir.
#[allow(dead_code)]
pub fn mix_profiles(
    name: &str,
    profiles: &[ProfileData],
    sources: MixSources,
) -> Result<ProfileData, String> {
    let pick_name = |opt: Option<usize>| opt.and_then(|i| profiles.get(i)).map(|p| p.name.clone());
    let mut used_names: Vec<String> = Vec::new();
    for src in [
        sources.mouse,
        sources.keyboard,
        sources.display,
        sources.power,
        sources.gaming_latency,
        sources.visual_focus,
        sources.audio,
        sources.network,
        sources.services,
        sources.game_configs,
        sources.nvidia,
        sources.startup,
    ] {
        if let Some(n) = pick_name(src)
            && !used_names.contains(&n)
        {
            used_names.push(n);
        }
    }

    let mouse = sources.mouse.and_then(|i| profiles.get(i)).and_then(|p| p.mouse.clone());
    let keyboard = sources.keyboard.and_then(|i| profiles.get(i)).and_then(|p| p.keyboard.clone());
    let display = sources.display.and_then(|i| profiles.get(i)).and_then(|p| p.display.clone());
    let power = sources.power.and_then(|i| profiles.get(i)).and_then(|p| p.power.clone());
    let gaming_latency = sources.gaming_latency.and_then(|i| profiles.get(i)).and_then(|p| p.gaming_latency.clone());
    let visual_focus = sources.visual_focus.and_then(|i| profiles.get(i)).and_then(|p| p.visual_focus.clone());
    let audio = sources.audio.and_then(|i| profiles.get(i)).and_then(|p| p.audio.clone());
    let network = sources.network.and_then(|i| profiles.get(i)).and_then(|p| p.network.clone());
    let services = sources.services.and_then(|i| profiles.get(i)).and_then(|p| p.services.clone());
    let game_configs = sources.game_configs.and_then(|i| profiles.get(i)).and_then(|p| p.game_configs.clone());
    let nvidia = sources.nvidia.and_then(|i| profiles.get(i)).and_then(|p| p.nvidia.clone());
    let startup = sources.startup.and_then(|i| profiles.get(i)).and_then(|p| p.startup.clone());

    if mouse.is_none()
        && keyboard.is_none()
        && display.is_none()
        && power.is_none()
        && gaming_latency.is_none()
        && visual_focus.is_none()
        && audio.is_none()
        && network.is_none()
        && services.is_none()
        && game_configs.is_none()
        && nvidia.is_none()
        && startup.is_none()
    {
        return Err("Karıştırmak için en az bir modül seçin.".into());
    }

    let desc = if used_names.is_empty() {
        "Karma profil".to_string()
    } else {
        format!("Karma: {}", used_names.join(" + "))
    };

    Ok(ProfileData {
        name: name.trim().to_string(),
        description: desc,
        updated_at: Utc::now().to_rfc3339(),
        schema_version: ProfileData::current_schema_version(),
        hardware_note: sources
            .mouse
            .and_then(|i| profiles.get(i))
            .and_then(|p| p.hardware_note.clone()),
        hardware_specs: sources
            .mouse
            .and_then(|i| profiles.get(i))
            .and_then(|p| p.hardware_specs.clone()),
        mouse,
        keyboard,
        display,
        power,
        gaming_latency,
        visual_focus,
        audio,
        network,
        services,
        game_configs,
        nvidia,
        startup,
    })
}

pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for ch in name.trim().chars() {
        let lower = match ch {
            'Ç' | 'ç' => 'c',
            'Ğ' | 'ğ' => 'g',
            'İ' | 'I' | 'ı' => 'i',
            'Ö' | 'ö' => 'o',
            'Ş' | 'ş' => 's',
            'Ü' | 'ü' => 'u',
            c => c.to_ascii_lowercase(),
        };
        if lower.is_ascii_alphanumeric() {
            s.push(lower);
        } else if (lower == ' ' || lower == '-' || lower == '_') && !s.ends_with('-') {
            s.push('-');
        }
    }
    let trimmed = s.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "profil".to_string()
    } else {
        trimmed
    }
}

pub fn app_config_path() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "kashafizasi", "kas-hafizasi") {
        proj.config_dir().join("config.json")
    } else {
        PathBuf::from("config.json")
    }
}

pub fn default_vault_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "kashafizasi", "kas-hafizasi") {
        proj.data_dir().join("vault")
    } else {
        PathBuf::from("vault")
    }
}

pub fn load_config() -> AppConfig {
    let path = app_config_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|txt| serde_json::from_str(&txt).ok())
        .unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = app_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Ayar klasörü oluşturulamadı: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(cfg).map_err(|e| format!("Ayar serileştirilemedi: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Ayar dosyası yazılamadı: {e}"))
}

#[derive(Debug, Clone)]
pub struct Vault {
    pub root: PathBuf,
}

impl Vault {
    pub fn open(custom_path: Option<&str>) -> Result<Self, String> {
        let root = match custom_path {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p.trim()),
            _ => default_vault_dir(),
        };
        fs::create_dir_all(root.join("profiles"))
            .map_err(|e| format!("Vault profiles klasörü oluşturulamadı: {e}"))?;
        fs::create_dir_all(root.join("history"))
            .map_err(|e| format!("Vault history klasörü oluşturulamadı: {e}"))?;
        fs::create_dir_all(root.join("rollback").join("history"))
            .map_err(|e| format!("Vault rollback klasörü oluşturulamadı: {e}"))?;
        Ok(Self { root })
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    pub fn profile_path(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(format!("{}.json", slugify(name)))
    }

    pub fn list_profiles(&self) -> Result<Vec<ProfileData>, String> {
        let dir = self.profiles_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut profiles = Vec::new();
        let entries = fs::read_dir(&dir).map_err(|e| format!("Profiller okunamadı: {e}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(text) = fs::read_to_string(&path)
                && let Ok(prof) = serde_json::from_str::<ProfileData>(&text)
            {
                profiles.push(prof);
            }
        }
        profiles.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(profiles)
    }

    /// Profili kaydeder ve eski sürüm varsa history/ altına otomatik snapshot alır.
    pub fn save_profile(&self, profile: &ProfileData) -> Result<PathBuf, String> {
        let slug = slugify(&profile.name);
        let path = self.profiles_dir().join(format!("{slug}.json"));

        // Önceki sürüm varsa yerel geçmişe kopyala (en fazla MAX_PROFILE_HISTORY adet)
        if path.exists() {
            let hist_dir = self.root.join("history").join(&slug);
            let _ = fs::create_dir_all(&hist_dir);
            let ts = Utc::now().format("%Y%m%d-%H%M%S-%3f");
            let hist_file = hist_dir.join(format!("{ts}.json"));
            let _ = fs::copy(&path, &hist_file);
            prune_old_json_files(&hist_dir, MAX_PROFILE_HISTORY);
        }

        let json = serde_json::to_string_pretty(profile)
            .map_err(|e| format!("Profil JSON hatası: {e}"))?;
        write_atomic(&path, &json)?;
        Ok(path)
    }

    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        let path = self.profile_path(name);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("Profil silinemedi: {e}"))?;
        }
        Ok(())
    }

    /// Uygulamadan hemen önce mevcut Windows ayarlarını atomik olarak hem son rollback
    /// slotuna hem de çoklu tarihli rollback geçmişine (son 10 işlem) kaydeder.
    pub fn save_pre_apply_rollback(&self, current: &ProfileData) -> Result<PathBuf, String> {
        let json = serde_json::to_string_pretty(current)
            .map_err(|e| format!("Rollback JSON hatası: {e}"))?;

        let last_path = self.rollback_path();
        write_atomic(&last_path, &json)?;

        let hist_dir = self.rollback_history_dir();
        let _ = fs::create_dir_all(&hist_dir);
        let ts = Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let slug = slugify(&current.description);
        let hist_path = hist_dir.join(format!("{ts}-{slug}.json"));
        write_atomic(&hist_path, &json)?;
        prune_old_json_files(&hist_dir, MAX_ROLLBACK_SNAPSHOTS);

        Ok(last_path)
    }

    pub fn load_last_rollback(&self) -> Option<ProfileData> {
        let path = self.rollback_path();
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn rollback_history_dir(&self) -> PathBuf {
        self.root.join("rollback").join("history")
    }

    /// Kayıtlı rollback noktalarını en yeniden en eskiye sıralı döndürür.
    pub fn list_rollback_snapshots(&self) -> Vec<RollbackEntry> {
        #[derive(serde::Deserialize)]
        struct RollbackMeta {
            #[serde(default)]
            description: String,
            #[serde(default)]
            updated_at: String,
        }

        let mut list = Vec::new();
        let hist_dir = self.rollback_history_dir();
        if let Ok(entries) = fs::read_dir(&hist_dir) {
            let mut files: Vec<(String, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if p.extension().and_then(|s| s.to_str()) == Some("json") {
                        let id = p.file_name()?.to_string_lossy().to_string();
                        Some((id, p))
                    } else {
                        None
                    }
                })
                .collect();
            files.sort_by(|a, b| b.0.cmp(&a.0));
            for (id, p) in files {
                if let Ok(txt) = fs::read_to_string(&p)
                    && let Ok(meta) = serde_json::from_str::<RollbackMeta>(&txt)
                {
                    list.push(RollbackEntry {
                        id,
                        label: if meta.description.trim().is_empty() {
                            "Pre-apply".to_string()
                        } else {
                            meta.description
                        },
                        created_at: meta.updated_at,
                    });
                }
            }
        }

        if list.is_empty()
            && let Ok(txt) = fs::read_to_string(self.rollback_path())
            && let Ok(meta) = serde_json::from_str::<RollbackMeta>(&txt)
        {
            list.push(RollbackEntry {
                id: "last_before_apply.json".to_string(),
                label: if meta.description.trim().is_empty() {
                    "Pre-apply".to_string()
                } else {
                    meta.description
                },
                created_at: meta.updated_at,
            });
        }

        list
    }

    /// Belirli bir rollback snapshot'ını path-traversal korumalı olarak yükler.
    pub fn load_rollback_by_id(&self, id: &str) -> Option<ProfileData> {
        if id.is_empty()
            || !id.ends_with(".json")
            || id.contains('/')
            || id.contains('\\')
            || id.contains("..")
        {
            return None;
        }
        let path = if id == "last_before_apply.json" {
            self.rollback_path()
        } else {
            self.rollback_history_dir().join(id)
        };
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn rollback_path(&self) -> PathBuf {
        self.root.join("rollback").join("last_before_apply.json")
    }

    pub fn pending_action_path(&self) -> PathBuf {
        self.root.join("rollback").join("pending_admin_action.json")
    }

    pub fn save_pending_action(&self, action: &PendingAdminAction) -> Result<(), String> {
        let json = serde_json::to_string_pretty(action)
            .map_err(|e| format!("Bekleyen işlem JSON hatası: {e}"))?;
        fs::write(self.pending_action_path(), json)
            .map_err(|e| format!("Bekleyen işlem yazılamadı: {e}"))
    }

    pub fn take_pending_action(&self) -> Option<PendingAdminAction> {
        let path = self.pending_action_path();
        let text = fs::read_to_string(&path).ok()?;
        let _ = fs::remove_file(&path);
        serde_json::from_str(&text).ok()
    }

    pub fn root_path(&self) -> &Path {
        &self.root
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PendingAdminAction {
    Apply {
        profile_name: String,
        selection: crate::models::ModuleSelection,
    },
    Rollback {
        #[serde(default)]
        id: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::MouseSettings;

    #[test]
    fn slugify_turkish_and_spaces() {
        assert_eq!(slugify("Turnuva CS2 Ayarları"), "turnuva-cs2-ayarlari");
        assert_eq!(slugify("  Şampiyon_1  "), "sampiyon-1");
    }

    #[test]
    fn vault_save_list_rollback_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "kas_hafizasi_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let vault = Vault::open(Some(tmp.to_str().unwrap())).unwrap();

        let prof = ProfileData {
            name: "Turnuva".into(),
            description: "LAN ayarları".into(),
            updated_at: Utc::now().to_rfc3339(),
            schema_version: 2,
            hardware_note: None,
            hardware_specs: None,
            mouse: Some(MouseSettings {
                speed: 10,
                enhance_pointer_precision: false,
                wheel_scroll_lines: 3,
                swap_buttons: false,
                smooth_x_curve: None,
                smooth_y_curve: None,
            }),
            keyboard: None,
            display: None,
            power: None,
            gaming_latency: None,
            visual_focus: None,
            audio: None,
            network: None,
            services: None,
            game_configs: None,
            nvidia: None,
            startup: None,
        };

        vault.save_profile(&prof).unwrap();
        let list = vault.list_profiles().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Turnuva");

        vault.save_pre_apply_rollback(&prof).unwrap();
        let rb = vault.load_last_rollback().unwrap();
        assert_eq!(rb.mouse.unwrap().speed, 10);

        // Pending admin action tek seferlik okunup silinmeli
        let pending = PendingAdminAction::Rollback { id: None };
        vault.save_pending_action(&pending).unwrap();
        assert!(vault.take_pending_action().is_some());
        assert!(vault.take_pending_action().is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn mix_profiles_combines_selected_modules() {
        let mut p1 = ProfileData {
            name: "CS2".into(),
            description: String::new(),
            updated_at: Utc::now().to_rfc3339(),
            schema_version: 2,
            hardware_note: None,
            hardware_specs: None,
            mouse: Some(MouseSettings {
                speed: 10,
                enhance_pointer_precision: false,
                wheel_scroll_lines: 3,
                swap_buttons: false,
                smooth_x_curve: None,
                smooth_y_curve: None,
            }),
            keyboard: None,
            display: None,
            power: None,
            gaming_latency: None,
            visual_focus: None,
            audio: None,
            network: None,
            services: None,
            game_configs: None,
            nvidia: None,
            startup: None,
        };
        let mut p2 = p1.clone();
        p2.name = "Desktop".into();
        p2.mouse.as_mut().unwrap().speed = 12;
        p1.audio = Some(crate::models::AudioSettings {
            communications_ducking: 3,
        });

        let mixed = mix_profiles(
            "Karma",
            &[p1, p2],
            MixSources {
                mouse: Some(1),
                audio: Some(0),
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(mixed.name, "Karma");
        assert_eq!(mixed.mouse.unwrap().speed, 12);
        assert_eq!(mixed.audio.unwrap().communications_ducking, 3);
        assert!(mixed.description.contains("Desktop"));
        assert!(mixed.description.contains("CS2"));
    }

    #[test]
    fn vault_overwrite_creates_history_and_delete_works() {
        let tmp = std::env::temp_dir().join(format!(
            "mm_vault_hist_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let vault = Vault::open(Some(&tmp.to_string_lossy())).unwrap();

        let mut prof = ProfileData {
            name: "Turnuva".into(),
            description: "v1".into(),
            updated_at: Utc::now().to_rfc3339(),
            schema_version: 2,
            hardware_note: None,
            hardware_specs: None,
            mouse: None,
            keyboard: None,
            display: None,
            power: None,
            gaming_latency: None,
            visual_focus: None,
            audio: None,
            network: None,
            services: None,
            game_configs: None,
            nvidia: None,
            startup: None,
        };

        vault.save_profile(&prof).unwrap();
        prof.description = "v2".into();
        vault.save_profile(&prof).unwrap();

        // Üzerine yazma otomatik geçmiş snapshot'ı oluşturmalı
        let hist_count = fs::read_dir(vault.root_path().join("history"))
            .unwrap()
            .flatten()
            .count();
        assert!(hist_count >= 1, "Geçmiş klasöründe en az 1 snapshot olmalı");

        // Silme profili listeden kaldırmalı
        vault.delete_profile("Turnuva").unwrap();
        assert!(vault.list_profiles().unwrap().is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn vault_skips_corrupted_json_without_crashing() {
        let tmp = std::env::temp_dir().join(format!(
            "mm_vault_corrupt_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let vault = Vault::open(Some(&tmp.to_string_lossy())).unwrap();

        let valid = ProfileData {
            name: "Saglam".into(),
            description: String::new(),
            updated_at: Utc::now().to_rfc3339(),
            schema_version: 2,
            hardware_note: None,
            hardware_specs: None,
            mouse: None,
            keyboard: None,
            display: None,
            power: None,
            gaming_latency: None,
            visual_focus: None,
            audio: None,
            network: None,
            services: None,
            game_configs: None,
            nvidia: None,
            startup: None,
        };
        vault.save_profile(&valid).unwrap();

        // Bozuk/yarım JSON profil dosyası ekle
        fs::write(
            vault.root_path().join("profiles").join("bozuk.json"),
            "{ \"name\": \"Bozuk\", invalid json",
        )
        .unwrap();

        // Sağlam profil okunmaya devam etmeli, bozuk dosya çökertmemeli
        let list = vault.list_profiles().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Saglam");

        // Bozuk rollback dosyası None dönmeli, panic atmamalı
        fs::write(
            vault.root_path().join("rollback").join("last_before_apply.json"),
            "not-json",
        )
        .unwrap();
        assert!(vault.load_last_rollback().is_none());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn multi_rollback_history_prunes_and_blocks_traversal() {
        let tmp = std::env::temp_dir().join(format!(
            "kas_hafizasi_rb_multi_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let vault = Vault::open(Some(&tmp.to_string_lossy())).unwrap();

        for i in 0..14u32 {
            let mut snap = ProfileData {
                name: "pre-apply".into(),
                description: format!("Before 'Profile {i}'"),
                updated_at: Utc::now().to_rfc3339(),
                schema_version: 2,
                hardware_note: None,
            hardware_specs: None,
                mouse: Some(MouseSettings {
                    speed: 1 + (i % 20),
                    enhance_pointer_precision: false,
                    wheel_scroll_lines: 3,
                    swap_buttons: false,
                    smooth_x_curve: None,
                    smooth_y_curve: None,
                }),
                keyboard: None,
                display: None,
                power: None,
                gaming_latency: None,
                visual_focus: None,
                audio: None,
                network: None,
                services: None,
                game_configs: None,
                nvidia: None,
                startup: None,
            };
            snap.updated_at = Utc::now().to_rfc3339();
            vault.save_pre_apply_rollback(&snap).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        let snaps = vault.list_rollback_snapshots();
        assert_eq!(snaps.len(), MAX_ROLLBACK_SNAPSHOTS);
        assert_eq!(snaps[0].label, "Before 'Profile 13'");
        assert_eq!(snaps[MAX_ROLLBACK_SNAPSHOTS - 1].label, "Before 'Profile 4'");

        let oldest_kept = vault
            .load_rollback_by_id(&snaps[MAX_ROLLBACK_SNAPSHOTS - 1].id)
            .expect("oldest kept snapshot should load");
        assert_eq!(oldest_kept.mouse.as_ref().unwrap().speed, 5);

        // Path traversal / geçersiz kimlik koruması
        assert!(vault.load_rollback_by_id("").is_none());
        assert!(vault.load_rollback_by_id("../last_before_apply.json").is_none());
        assert!(vault.load_rollback_by_id("a/b.json").is_none());
        assert!(vault.load_rollback_by_id("a\\b.json").is_none());
        assert!(vault.load_rollback_by_id("not-json.txt").is_none());

        // Geçici .tmp dosyası kalmamış olmalı
        for entry in fs::read_dir(vault.rollback_history_dir()).unwrap().flatten() {
            assert!(!entry.file_name().to_string_lossy().ends_with(".tmp"));
        }

        let _ = fs::remove_dir_all(&tmp);
    }
}
