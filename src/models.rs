use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MouseSettings {
    /// Windows fare hızı (1..=20, 10 = standart 6/11)
    pub speed: u32,
    /// İşaretçi hassasiyetini artır (EPP / fare ivmesi)
    pub enhance_pointer_precision: bool,
    /// Tekerlek kaydırma satır sayısı
    pub wheel_scroll_lines: u32,
    /// Sol ve sağ tuşları değiştir
    pub swap_buttons: bool,
    /// Registry SmoothMouseXCurve (opsiyonel)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth_x_curve: Option<Vec<u8>>,
    /// Registry SmoothMouseYCurve (opsiyonel)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth_y_curve: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeyboardSettings {
    /// Tekrar gecikmesi (0 = en kısa, 3 = en uzun)
    pub repeat_delay: u32,
    /// Tekrar hızı (0 = en yavaş, 31 = en hızlı)
    pub repeat_speed: u32,
    /// Yapışkan tuşlar açık mı
    pub sticky_keys_enabled: bool,
    /// Filtre tuşları açık mı
    pub filter_keys_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DisplaySettings {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub bits_per_pixel: u32,
    /// Windows DPI ölçekleme yüzdesi (ör. 100, 125, 150)
    pub dpi_scale_percent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PowerSettings {
    pub active_scheme_guid: String,
    pub active_scheme_name: String,
    pub game_mode_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hags_enabled: Option<bool>,
}

/// Gecikme & Oyun (Input Lag) ayarları
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GamingLatencySettings {
    /// Xbox Game Bar / Arka Plan Kaydı (GameDVR) açık mı
    pub game_dvr_enabled: bool,
    /// Tam Ekran İyileştirmeleri (FSO) devre dışı mı
    pub fso_disabled: bool,
    /// Multi-Plane Overlay (MPO) devre dışı mı (HKLM, Admin gerektirir)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mpo_disabled: Option<bool>,
    /// Fare veri kuyruğu boyutu (HKLM, varsayılan ~100, e-spor 16-64)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_data_queue_size: Option<u32>,
    /// Klavye veri kuyruğu boyutu (HKLM, varsayılan ~100, e-spor 16-64)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard_data_queue_size: Option<u32>,
}

/// Görsel & Odak ayarları
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualFocusSettings {
    /// Windows şeffaflık efektleri açık mı
    pub transparency_enabled: bool,
    /// Pencere animasyonları açık mı
    pub animations_enabled: bool,
    /// Masaüstü bildirimleri (Toast) açık mı
    pub notifications_enabled: bool,
    /// USB seçici askıya alma (AC güçte) açık mı
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_selective_suspend_ac: Option<bool>,
}

/// Ses (Audio) ayarları
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AudioSettings {
    /// İletişim etkinliği algılandığında ses kısma:
    /// 0 = Tüm diğer sesleri kapat, 1 = %80 azalt, 2 = %50 azalt, 3 = Hiçbir şey yapma (e-spor)
    pub communications_ducking: u32,
}

impl AudioSettings {
    pub fn ducking_label(val: u32) -> &'static str {
        match val {
            0 => "Diğer sesleri kapat",
            1 => "%80 azalt",
            2 => "%50 azalt",
            3 => "Hiçbir şey yapma (Önerilen)",
            _ => "Özel",
        }
    }
}

/// Ağ (Network) gecikme ayarları
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NetworkSettings {
    /// NetworkThrottlingIndex (0xFFFFFFFF = kapalı / sınırsız, varsayılan 10)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_throttling_index: Option<u32>,
    /// SystemResponsiveness (0 veya 10 düşük gecikme, varsayılan 20)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_responsiveness: Option<u32>,
    /// Nagle algoritması devre dışı mı (TcpAckFrequency=1 & TCPNoDelay=1)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nagle_disabled: Option<bool>,
}

/// Windows servis başlangıç türü
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ServiceStartType {
    Automatic,
    AutomaticDelayed,
    Manual,
    Disabled,
}

impl ServiceStartType {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Automatic => "Otomatik",
            Self::AutomaticDelayed => "Otomatik (Gecikmeli)",
            Self::Manual => "Elle (Manuel)",
            Self::Disabled => "Devre Dışı",
        }
    }

    pub fn sc_arg(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::AutomaticDelayed => "delayed-auto",
            Self::Manual => "demand",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceEntry {
    pub name: String,
    pub display_name: String,
    pub start_type: ServiceStartType,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServicesSettings {
    pub entries: Vec<ServiceEntry>,
}

/// Tek bir oyun yapılandırma dosyası (yalnızca metin cfg/ini/vcfg/txt)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameConfigFile {
    pub relative_name: String,
    pub content: String,
}

/// Bir oyunun soyutlanmış hedef yolu ve config dosyaları
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameConfigBundle {
    pub game_id: String,
    pub display_name: String,
    /// Gizlilik korumalı soyut yol (ör. "%STEAM_COMMON%/Rust/cfg", "%STEAM_USERDATA%/730/local/cfg")
    pub target_template: String,
    pub files: Vec<GameConfigFile>,
    /// Steam başlatma seçenekleri (salt-okunur yedekleme & kopyalama için; sisteme yazılmaz)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_options: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameConfigsSettings {
    pub games: Vec<GameConfigBundle>,
}

/// Kullanıcının eklediği özel oyun/config kuralı
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomGameRule {
    pub name: String,
    pub path: String,
}

/// Tek bir NVIDIA DRS global profil ayarı
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NvidiaDrsEntry {
    pub setting_id: u32,
    pub label: String,
    pub value: u32,
    /// true = kullanıcı özel değer atamış, false = sürücü varsayılanı
    pub is_user_defined: bool,
}

/// NVIDIA Denetim Masası ayarları (NVAPI DRS)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NvidiaSettings {
    pub drs_entries: Vec<NvidiaDrsEntry>,
}

/// Başlangıç uygulaması (sadece isim ve açık/kapalı — dosya yolu gizlilik için tutulmaz)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartupAppEntry {
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StartupSettings {
    pub entries: Vec<StartupAppEntry>,
}

/// Oyuncunun donanım hatırlatma etiketi (farklı PC'de kontrol için)
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct HardwareNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_dpi: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polling_rate_hz: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl HardwareNote {
    pub fn is_empty(&self) -> bool {
        self.mouse_dpi.is_none() && self.polling_rate_hz.is_none() && self.note.trim().is_empty()
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(dpi) = self.mouse_dpi {
            parts.push(format!("{dpi} DPI"));
        }
        if let Some(hz) = self.polling_rate_hz {
            parts.push(format!("{hz} Hz Polling"));
        }
        if !self.note.trim().is_empty() {
            parts.push(self.note.trim().to_string());
        }
        parts.join(" • ")
    }
}

/// Salt-okunur PC donanım özeti (yalnızca model adları — seri no / MAC / hostname içermez).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct HardwareSpecs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gpus: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ram_gb: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motherboard: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storage: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitors: Vec<String>,
}

impl HardwareSpecs {
    pub fn is_empty(&self) -> bool {
        self.cpu.is_none()
            && self.gpus.is_empty()
            && self.ram_gb.is_none()
            && self.motherboard.is_none()
            && self.storage.is_empty()
            && self.monitors.is_empty()
    }
}

/// Bir profilin içerdiği tüm Windows kas hafızası ayarları.
/// Gizlilik gereği PC adı, Windows kullanıcı adı veya yerel yol tutulmaz.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProfileData {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub updated_at: String,
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware_note: Option<HardwareNote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware_specs: Option<HardwareSpecs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse: Option<MouseSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard: Option<KeyboardSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<DisplaySettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<PowerSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaming_latency: Option<GamingLatencySettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_focus: Option<VisualFocusSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<AudioSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<ServicesSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_configs: Option<GameConfigsSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nvidia: Option<NvidiaSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup: Option<StartupSettings>,
}

impl ProfileData {
    pub fn current_schema_version() -> u32 {
        2
    }
}

/// Hangi modüllerin yedekleneceğini veya uygulanacağını belirleyen tik seçimleri.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModuleSelection {
    pub mouse: bool,
    pub keyboard: bool,
    pub display: bool,
    pub power: bool,
    #[serde(default = "default_true")]
    pub gaming_latency: bool,
    #[serde(default = "default_true")]
    pub visual_focus: bool,
    #[serde(default = "default_true")]
    pub audio: bool,
    #[serde(default = "default_true")]
    pub network: bool,
    #[serde(default = "default_true")]
    pub services: bool,
    #[serde(default = "default_true")]
    pub game_configs: bool,
    #[serde(default = "default_true")]
    pub nvidia: bool,
    #[serde(default = "default_true")]
    pub startup: bool,
}

impl Default for ModuleSelection {
    fn default() -> Self {
        Self {
            mouse: true,
            keyboard: true,
            display: true,
            power: true,
            gaming_latency: true,
            visual_focus: true,
            audio: true,
            network: true,
            services: true,
            game_configs: true,
            nvidia: true,
            startup: true,
        }
    }
}

impl ModuleSelection {
    #[allow(dead_code)]
    pub fn any(&self) -> bool {
        self.mouse
            || self.keyboard
            || self.display
            || self.power
            || self.gaming_latency
            || self.visual_focus
            || self.audio
            || self.network
            || self.services
            || self.game_configs
            || self.nvidia
            || self.startup
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffItem {
    pub module: &'static str,
    pub field: String,
    pub current: String,
    pub target: String,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Yerel vault klasörü (boşsa varsayılan %APPDATA% kullanılır)
    #[serde(default)]
    pub custom_vault_path: Option<String>,
    /// GitHub OAuth App Client ID (Device Flow - public, secret gerekmez)
    #[serde(default)]
    pub github_client_id: String,
    /// Bağlı GitHub kullanıcı adı
    #[serde(default)]
    pub github_username: Option<String>,
    /// Senkronize edilen repo adı (ör. "muscle-memory-vault")
    #[serde(default = "default_repo_name")]
    pub github_repo_name: String,
    /// Repo gizli mi
    #[serde(default = "default_true")]
    pub github_repo_private: bool,
    /// Kullanıcının eklediği özel oyun CFG yolları
    #[serde(default)]
    pub custom_games: Vec<CustomGameRule>,
    /// Yedeklemeden hariç tutulan oyun ID'leri (ör. "tarkov")
    #[serde(default)]
    pub disabled_game_ids: Vec<String>,
    /// Kullanıcı ilk girişte Misafir modunu seçti mi
    #[serde(default)]
    pub guest_mode_chosen: bool,
    /// Tercih edilen Steam hesabı (SteamID3). None = Otomatik (MostRecent / en son kullanılan).
    #[serde(default)]
    pub preferred_steam_id3: Option<String>,
    /// Oyun CFG uygulanırken bu PC'deki tüm Steam hesaplarına da yazılsın mı (main + smurf).
    #[serde(default)]
    pub apply_to_all_steam_users: bool,
    /// Arayüz dili ("auto", "tr", "en", ...).
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_repo_name() -> String {
    "muscle-memory-vault".to_string()
}

fn default_language() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            custom_vault_path: None,
            github_client_id: crate::github::DEFAULT_GITHUB_CLIENT_ID.to_string(),
            github_username: None,
            github_repo_name: default_repo_name(),
            github_repo_private: true,
            custom_games: Vec::new(),
            disabled_game_ids: Vec::new(),
            guest_mode_chosen: false,
            preferred_steam_id3: None,
            apply_to_all_steam_users: false,
            language: default_language(),
        }
    }
}
