use crate::github::{self, DeviceCodeResponse, DevicePollStatus};
use crate::logger;
use crate::models::{AppConfig, CustomGameRule, HardwareNote, ModuleSelection, ProfileData};
use crate::updater::{self, UpdateInfo};
use crate::vault::{self, MAX_PROFILES, PendingAdminAction, RollbackEntry, Vault};
use crate::win_settings;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

pub enum AppEvent {
    Ipc(String),
    Bg(BgMessage),
}

pub enum BgMessage {
    Toast(String),
    DeviceStarted(DeviceCodeResponse),
    DevicePolled(DevicePollStatus),
    AuthSuccess {
        username: String,
        repo_private: bool,
        message: String,
    },
    PulledProfiles {
        profiles: Vec<ProfileData>,
        source: String,
    },
    VisibilityUpdated(bool),
    UpdateAvailable(UpdateInfo),
    UpdateReadyToRestart,
}

/// ViewModel -> View Host tek yönlü yan etkiler (WebView / Window bağımlılığı ViewModel'e sızmaz).
pub enum UiEffect {
    PushState,
    Toast(String),
    Progress(&'static str),
    MinimizeWindow,
    DragWindow,
    Exit,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcCmd {
    Ready,
    ShowWelcome,
    ChooseGuest,
    StartDeviceFlow,
    CancelDeviceFlow,
    OpenDeviceUrl,
    LoginPat { token: String },
    LogoutGithub,
    ToggleVisibility,
    CreateProfile {
        name: String,
        dpi: Option<u32>,
        hz: Option<u32>,
    },
    DeleteProfile { name: String },
    ApplyProfile {
        index: usize,
        selection: ModuleSelection,
    },
    Rollback {
        #[serde(default)]
        id: Option<String>,
    },
    RefreshSystem,
    MinimizeWindow,
    CloseWindow,
    DragWindow,
    SetVaultPath { path: String },
    OpenVaultDir,
    OpenLogsDir,
    OpenAppRepo,
    AddCustomGame { name: String, path: String },
    RemoveCustomGame { index: usize },
    OpenGameDir { path: String },
    SetSteamUser { steam_id3: Option<String> },
    SetApplyAllSteamUsers { enabled: bool },
    SetLanguage { language: String },
    InstallUpdate,
}

#[derive(Serialize)]
pub struct UiStateDto {
    pub screen: &'static str,
    pub device_code: Option<String>,
    pub has_token: bool,
    pub github_username: Option<String>,
    pub github_repo_name: String,
    pub github_repo_private: bool,
    pub is_admin: bool,
    pub has_rollback: bool,
    pub rollback_snapshots: Vec<RollbackEntry>,
    pub custom_vault_path: Option<String>,
    pub custom_games: Vec<CustomGameRule>,
    pub steam_users: Vec<win_settings::game_configs::SteamUser>,
    pub preferred_steam_id3: Option<String>,
    pub apply_to_all_steam_users: bool,
    pub language: String,
    pub app_version: &'static str,
    pub available_update: Option<UpdateInfo>,
    pub profiles: Vec<UiProfileDto>,
}

#[derive(Serialize)]
pub struct UiProfileGameDto {
    pub game_id: String,
    pub display_name: String,
    pub target_template: String,
    pub file_count: usize,
    pub file_names: Vec<String>,
    pub diff_files: usize,
    pub resolved_path: Option<String>,
    pub launch_options: Option<String>,
}

#[derive(Serialize)]
pub struct UiProfileDto {
    pub name: String,
    pub description: String,
    pub subtitle: String,
    pub dpi: Option<u32>,
    pub hz: Option<u32>,
    pub diff_count: usize,
    pub available: UiAvailableModulesDto,
    pub games: Vec<UiProfileGameDto>,
    pub diffs: Vec<UiDiffDto>,
}

#[derive(Serialize)]
pub struct UiAvailableModulesDto {
    pub mouse: bool,
    pub keyboard: bool,
    pub display: bool,
    pub power: bool,
    pub gaming_latency: bool,
    pub visual_focus: bool,
    pub audio: bool,
    pub network: bool,
    pub services: bool,
    pub game_configs: bool,
    pub nvidia: bool,
    pub startup: bool,
}

#[derive(Serialize)]
pub struct UiDiffDto {
    pub module: &'static str,
    pub field: String,
    pub current: String,
    pub target: String,
    pub changed: bool,
}

pub struct AppViewModel {
    force_welcome: bool,
    config: AppConfig,
    vault: Vault,
    current_system: ProfileData,
    profiles: Vec<ProfileData>,
    has_token: bool,
    is_admin: bool,
    device_flow: Option<DeviceCodeResponse>,
    poll_cancel: Option<Arc<AtomicBool>>,
    available_update: Option<UpdateInfo>,
    proxy: EventLoopProxy<AppEvent>,
}

impl AppViewModel {
    pub fn new(proxy: EventLoopProxy<AppEvent>) -> Self {
        // Önceki güncellemeden kalan .old yedeği varsa sessizce temizle
        if let Ok(cur) = std::env::current_exe() {
            let mut old = cur.as_os_str().to_os_string();
            old.push(".old");
            let _ = std::fs::remove_file(old);
        }

        let mut config = vault::load_config();
        if config.github_client_id.trim().is_empty() {
            config.github_client_id = github::DEFAULT_GITHUB_CLIENT_ID.to_string();
        }
        let vault = Vault::open(config.custom_vault_path.as_deref())
            .unwrap_or_else(|_| Vault::open(None).expect("Varsayılan vault açılamadı"));
        let profiles = vault.list_profiles().unwrap_or_default();
        let current_system = win_settings::capture_current_system(
            "Mevcut Sistem",
            "",
            ModuleSelection::default(),
            None,
            &config.custom_games,
            &config.disabled_game_ids,
            config.preferred_steam_id3.as_deref(),
        )
        .unwrap_or_else(|_| empty_profile("Mevcut Sistem"));

        let has_token = github::load_token().is_some();
        let is_admin = win_settings::admin::is_elevated();
        let force_welcome = profiles.is_empty() && !has_token && !config.guest_mode_chosen;

        let vm = Self {
            force_welcome,
            config,
            vault,
            current_system,
            profiles,
            has_token,
            is_admin,
            device_flow: None,
            poll_cancel: None,
            available_update: None,
            proxy,
        };

        if vm.has_token && vm.config.github_username.is_some() {
            vm.pull_own_repo();
        }
        vm.check_for_updates();

        vm
    }

    pub fn cancel_polling(&mut self) {
        if let Some(flag) = self.poll_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.device_flow = None;
    }

    pub fn build_dto(&self) -> UiStateDto {
        let screen = if self.force_welcome || self.device_flow.is_some() {
            "welcome"
        } else {
            "main"
        };

        let profiles = self
            .profiles
            .iter()
            .map(|p| {
                let diffs = win_settings::compute_diff(
                    &self.current_system,
                    p,
                    ModuleSelection::default(),
                );
                let diff_count = diffs.iter().filter(|d| d.changed).count();
                let subtitle = p
                    .hardware_note
                    .as_ref()
                    .filter(|h| !h.is_empty())
                    .map(|h| h.summary())
                    .unwrap_or_else(|| p.description.clone());

                let games = p
                    .game_configs
                    .as_ref()
                    .map(|gc| {
                        gc.games
                            .iter()
                            .map(|g| {
                                let cur_game = self
                                    .current_system
                                    .game_configs
                                    .as_ref()
                                    .and_then(|cg| cg.games.iter().find(|x| x.game_id == g.game_id));
                                let mut diff_files = 0usize;
                                for tf in &g.files {
                                    let same = cur_game
                                        .and_then(|cg| {
                                            cg.files.iter().find(|cf| {
                                                cf.relative_name.eq_ignore_ascii_case(&tf.relative_name)
                                            })
                                        })
                                        .map(|cf| cf.content == tf.content)
                                        .unwrap_or(false);
                                    if !same {
                                        diff_files += 1;
                                    }
                                }
                                let resolved = win_settings::game_configs::resolve_template_dir(
                                    &g.target_template,
                                    self.config.preferred_steam_id3.as_deref(),
                                )
                                .filter(|dir| dir.exists())
                                .map(|dir| dir.to_string_lossy().into_owned());
                                UiProfileGameDto {
                                    game_id: g.game_id.clone(),
                                    display_name: g.display_name.clone(),
                                    target_template: g.target_template.clone(),
                                    file_count: g.files.len(),
                                    file_names: g
                                        .files
                                        .iter()
                                        .map(|f| f.relative_name.clone())
                                        .collect(),
                                    diff_files,
                                    resolved_path: resolved,
                                    launch_options: g.launch_options.clone(),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                UiProfileDto {
                    name: p.name.clone(),
                    description: p.description.clone(),
                    subtitle,
                    dpi: p.hardware_note.as_ref().and_then(|h| h.mouse_dpi),
                    hz: p.hardware_note.as_ref().and_then(|h| h.polling_rate_hz),
                    diff_count,
                    available: UiAvailableModulesDto {
                        mouse: p.mouse.is_some(),
                        keyboard: p.keyboard.is_some(),
                        display: p.display.is_some(),
                        power: p.power.is_some(),
                        gaming_latency: p.gaming_latency.is_some(),
                        visual_focus: p.visual_focus.is_some(),
                        audio: p.audio.is_some(),
                        network: p.network.is_some(),
                        services: p.services.is_some(),
                        game_configs: p.game_configs.is_some(),
                        nvidia: p.nvidia.is_some(),
                        startup: p.startup.is_some(),
                    },
                    games,
                    diffs: diffs
                        .into_iter()
                        .map(|d| UiDiffDto {
                            module: d.module,
                            field: d.field,
                            current: d.current,
                            target: d.target,
                            changed: d.changed,
                        })
                        .collect(),
                }
            })
            .collect();

        let rollback_snapshots = self.vault.list_rollback_snapshots();
        UiStateDto {
            screen,
            device_code: self.device_flow.as_ref().map(|d| d.user_code.clone()),
            has_token: self.has_token,
            github_username: self.config.github_username.clone(),
            github_repo_name: self.config.github_repo_name.clone(),
            github_repo_private: self.config.github_repo_private,
            is_admin: self.is_admin,
            has_rollback: !rollback_snapshots.is_empty(),
            rollback_snapshots,
            custom_vault_path: self.config.custom_vault_path.clone(),
            custom_games: self.config.custom_games.clone(),
            steam_users: win_settings::game_configs::list_steam_users(),
            preferred_steam_id3: self.config.preferred_steam_id3.clone(),
            apply_to_all_steam_users: self.config.apply_to_all_steam_users,
            language: self.config.language.clone(),
            app_version: updater::CURRENT_VERSION,
            available_update: self.available_update.clone(),
            profiles,
        }
    }

    pub fn handle_cmd(&mut self, cmd: IpcCmd) -> Vec<UiEffect> {
        let mut fx = Vec::new();
        match cmd {
            IpcCmd::Ready => {
                fx.push(UiEffect::PushState);
                if self.has_token && self.config.github_username.is_some() {
                    fx.push(UiEffect::Progress("loading"));
                }
                if self.is_admin
                    && let Some(pending) = self.vault.take_pending_action()
                {
                    fx.push(UiEffect::Progress("loading"));
                    self.resume_pending_admin_action(pending, &mut fx);
                }
            }
            IpcCmd::ShowWelcome => {
                self.force_welcome = true;
                fx.push(UiEffect::PushState);
            }
            IpcCmd::ChooseGuest => {
                self.force_welcome = false;
                self.config.guest_mode_chosen = true;
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
            }
            IpcCmd::StartDeviceFlow => {
                self.start_device_flow();
                fx.push(UiEffect::PushState);
            }
            IpcCmd::CancelDeviceFlow => {
                self.cancel_polling();
                fx.push(UiEffect::PushState);
            }
            IpcCmd::OpenDeviceUrl => {
                if let Some(ref flow) = self.device_flow {
                    let _ = open::that(&flow.verification_uri);
                }
            }
            IpcCmd::LoginPat { token } => {
                self.finish_login(token);
            }
            IpcCmd::LogoutGithub => {
                let _ = github::clear_token();
                self.has_token = false;
                self.config.github_username = None;
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Toast("GitHub bağlantısı kesildi.".into()));
            }
            IpcCmd::ToggleVisibility => {
                if let (Some(token), Some(owner)) =
                    (github::load_token(), self.config.github_username.clone())
                {
                    let target_priv = !self.config.github_repo_private;
                    let repo = self.config.github_repo_name.clone();
                    let all_profiles = self.profiles.clone();
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        match github::set_repo_visibility(&token, &owner, &repo, target_priv) {
                            Ok(()) => {
                                if !target_priv {
                                    let _ = github::update_vault_readme(
                                        &token,
                                        &owner,
                                        &repo,
                                        &all_profiles,
                                    );
                                }
                                let _ = proxy.send_event(AppEvent::Bg(
                                    BgMessage::VisibilityUpdated(target_priv),
                                ));
                            }
                            Err(e) => {
                                let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                            }
                        }
                    });
                }
            }
            IpcCmd::CreateProfile { name, dpi, hz } => {
                if self.profiles.len() >= MAX_PROFILES {
                    fx.push(UiEffect::Progress("idle"));
                    fx.push(UiEffect::Toast("En fazla 9 profil oluşturulabilir.".into()));
                    return fx;
                }
                let clean = if name.trim().is_empty() {
                    "Varsayılan".to_string()
                } else {
                    name.trim().to_string()
                };
                let hw = HardwareNote {
                    mouse_dpi: dpi,
                    polling_rate_hz: hz,
                    note: String::new(),
                };
                match self.capture_system(&clean, "", Some(hw)) {
                    Ok(prof) => {
                        if let Err(e) = self.vault.save_profile(&prof) {
                            logger::error(&format!("Profil kaydedilemedi ('{}'): {e}", prof.name));
                            fx.push(UiEffect::Progress("idle"));
                            fx.push(UiEffect::Toast(e));
                        } else {
                            logger::info(&format!("Profil oluşturuldu: '{}'", prof.name));
                            self.force_welcome = false;
                            self.reload_profiles();
                            fx.push(UiEffect::PushState);
                            if self.has_token && self.config.github_username.is_some() {
                                fx.push(UiEffect::Toast(format!(
                                    "'{}' oluşturuldu — GitHub'a gönderiliyor...",
                                    prof.name
                                )));
                                self.push_profile(prof);
                            } else {
                                fx.push(UiEffect::Progress("done"));
                                fx.push(UiEffect::Toast(format!("'{}' oluşturuldu.", prof.name)));
                            }
                        }
                    }
                    Err(e) => {
                        logger::error(&format!("Sistem yakalama hatası: {e}"));
                        fx.push(UiEffect::Progress("idle"));
                        fx.push(UiEffect::Toast(e));
                    }
                }
            }
            IpcCmd::DeleteProfile { name } => {
                let _ = self.vault.delete_profile(&name);
                logger::info(&format!("Profil silindi: '{name}'"));
                self.reload_profiles();
                fx.push(UiEffect::PushState);
                if self.has_token && self.config.github_username.is_some() {
                    fx.push(UiEffect::Progress("loading"));
                    fx.push(UiEffect::Toast(format!(
                        "'{name}' silindi, GitHub güncelleniyor..."
                    )));
                    self.delete_remote_profile(name);
                } else {
                    fx.push(UiEffect::Progress("done"));
                    fx.push(UiEffect::Toast(format!("'{name}' silindi.")));
                }
            }
            IpcCmd::ApplyProfile { index, selection } => {
                if let Some(prof) = self.profiles.get(index).cloned() {
                    if !self.is_admin
                        && win_settings::needs_admin_for_apply(
                            &self.current_system,
                            &prof,
                            selection,
                        )
                        && self.request_uac_and_save(PendingAdminAction::Apply {
                            profile_name: prof.name.clone(),
                            selection,
                        })
                    {
                        fx.push(UiEffect::Exit);
                        return fx;
                    }
                    self.execute_apply(&prof, selection, &mut fx);
                }
            }
            IpcCmd::Rollback { id } => {
                let rb = match id.as_deref() {
                    Some(sid) if !sid.trim().is_empty() => self.vault.load_rollback_by_id(sid),
                    _ => self.vault.load_last_rollback(),
                };
                if let Some(rb) = rb {
                    if !self.is_admin
                        && win_settings::needs_admin_for_apply(
                            &self.current_system,
                            &rb,
                            ModuleSelection::default(),
                        )
                        && self.request_uac_and_save(PendingAdminAction::Rollback { id })
                    {
                        fx.push(UiEffect::Exit);
                        return fx;
                    }
                    self.execute_rollback(&rb, &mut fx);
                } else {
                    fx.push(UiEffect::Toast("Geri alma kaydı bulunamadı.".into()));
                }
            }
            IpcCmd::RefreshSystem => {
                self.refresh_system();
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Progress("done"));
                fx.push(UiEffect::Toast("Sistem ayarları yenilendi.".into()));
            }
            IpcCmd::MinimizeWindow => fx.push(UiEffect::MinimizeWindow),
            IpcCmd::CloseWindow => {
                self.cancel_polling();
                fx.push(UiEffect::Exit);
            }
            IpcCmd::DragWindow => fx.push(UiEffect::DragWindow),
            IpcCmd::SetVaultPath { path } => {
                let custom = if path.is_empty() { None } else { Some(path) };
                match Vault::open(custom.as_deref()) {
                    Ok(v) => {
                        self.vault = v;
                        self.config.custom_vault_path = custom;
                        let _ = vault::save_config(&self.config);
                        self.reload_profiles();
                        fx.push(UiEffect::PushState);
                        fx.push(UiEffect::Toast("Depo yolu güncellendi.".into()));
                    }
                    Err(e) => fx.push(UiEffect::Toast(e)),
                }
            }
            IpcCmd::OpenVaultDir => {
                let _ = open::that(self.vault.root_path());
            }
            IpcCmd::OpenLogsDir => {
                if let Some(dir) = logger::log_dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open::that(dir);
                }
            }
            IpcCmd::OpenAppRepo => {
                if let Some(ref owner) = self.config.github_username {
                    let url = format!(
                        "https://github.com/{}/{}",
                        owner, self.config.github_repo_name
                    );
                    let _ = open::that(url);
                }
            }
            IpcCmd::AddCustomGame { name, path } => {
                self.config.custom_games.push(CustomGameRule { name, path });
                let _ = vault::save_config(&self.config);
                self.refresh_system();
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Toast("Özel oyun eklendi.".into()));
            }
            IpcCmd::RemoveCustomGame { index } => {
                if index < self.config.custom_games.len() {
                    self.config.custom_games.remove(index);
                    let _ = vault::save_config(&self.config);
                    self.refresh_system();
                    fx.push(UiEffect::PushState);
                    fx.push(UiEffect::Toast("Özel oyun kaldırıldı.".into()));
                }
            }
            IpcCmd::OpenGameDir { path } => {
                let _ = open::that(&path);
            }
            IpcCmd::SetSteamUser { steam_id3 } => {
                self.config.preferred_steam_id3 = steam_id3
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let _ = vault::save_config(&self.config);
                self.refresh_system();
                fx.push(UiEffect::PushState);
                let label = self
                    .config
                    .preferred_steam_id3
                    .as_deref()
                    .and_then(|id| {
                        win_settings::game_configs::list_steam_users()
                            .into_iter()
                            .find(|u| u.steam_id3 == id)
                            .map(|u| u.persona_name)
                    })
                    .unwrap_or_else(|| "Otomatik (Aktif Hesap)".to_string());
                fx.push(UiEffect::Toast(format!("Steam hesabı: {label}")));
            }
            IpcCmd::SetApplyAllSteamUsers { enabled } => {
                self.config.apply_to_all_steam_users = enabled;
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Toast(
                    if enabled {
                        "CFG tüm Steam hesaplarına uygulanacak."
                    } else {
                        "CFG sadece seçili Steam hesabına uygulanacak."
                    }
                    .into(),
                ));
            }
            IpcCmd::SetLanguage { language } => {
                let norm = language.trim().to_ascii_lowercase();
                self.config.language = if norm.is_empty() { "auto".into() } else { norm };
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
            }
            IpcCmd::InstallUpdate => {
                if let Some(info) = self.available_update.clone() {
                    let proxy = self.proxy.clone();
                    logger::info(&format!(
                        "Güncelleme başlatıldı: v{} -> v{}",
                        info.current_version, info.latest_version
                    ));
                    std::thread::spawn(move || {
                        match updater::download_verify_and_apply(&info) {
                            Ok(()) => {
                                let _ = proxy
                                    .send_event(AppEvent::Bg(BgMessage::UpdateReadyToRestart));
                            }
                            Err(e) => {
                                logger::error(&format!("Güncelleme hatası: {e}"));
                                let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                            }
                        }
                    });
                }
            }
        }
        fx
    }

    pub fn handle_bg(&mut self, msg: BgMessage) -> Vec<UiEffect> {
        let mut fx = Vec::new();
        match msg {
            BgMessage::Toast(s) => {
                logger::info(&format!("Arka plan bildirimi: {s}"));
                fx.push(UiEffect::Progress("done"));
                fx.push(UiEffect::Toast(s));
            }
            BgMessage::DeviceStarted(resp) => {
                let _ = open::that(&resp.verification_uri);
                self.device_flow = Some(resp.clone());
                self.begin_polling(resp);
                fx.push(UiEffect::Progress("loading"));
                fx.push(UiEffect::PushState);
            }
            BgMessage::DevicePolled(status) => match status {
                DevicePollStatus::Pending | DevicePollStatus::SlowDown => {}
                DevicePollStatus::Authorized(token) => {
                    self.cancel_polling();
                    self.finish_login(token);
                }
                DevicePollStatus::Expired => {
                    self.cancel_polling();
                    fx.push(UiEffect::PushState);
                    fx.push(UiEffect::Toast("Cihaz kodu süresi doldu.".into()));
                }
                DevicePollStatus::Denied => {
                    self.cancel_polling();
                    fx.push(UiEffect::PushState);
                    fx.push(UiEffect::Toast("GitHub yetkilendirmesi reddedildi.".into()));
                }
                DevicePollStatus::Error(e) => {
                    self.cancel_polling();
                    fx.push(UiEffect::PushState);
                    fx.push(UiEffect::Toast(e));
                }
            },
            BgMessage::AuthSuccess {
                username,
                repo_private,
                message,
            } => {
                logger::info(&format!("GitHub girişi başarılı: @{username}"));
                self.has_token = true;
                self.force_welcome = false;
                self.config.github_username = Some(username);
                self.config.github_repo_private = repo_private;
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Toast(message));
                self.pull_own_repo();
            }
            BgMessage::PulledProfiles { profiles, source } => {
                let mut downloaded = 0usize;
                for prof in profiles.iter().take(MAX_PROFILES) {
                    let local = self
                        .profiles
                        .iter()
                        .find(|p| vault::slugify(&p.name) == vault::slugify(&prof.name));
                    let should_save = match local {
                        None => self.profiles.len() + downloaded < MAX_PROFILES,
                        Some(loc) => prof.updated_at > loc.updated_at && *loc != *prof,
                    };
                    if should_save && self.vault.save_profile(prof).is_ok() {
                        downloaded += 1;
                    }
                }
                self.force_welcome = false;
                self.reload_profiles();

                // Yerelde olup GitHub'da eksik veya daha yeni olan profilleri otomatik gönder
                let unsynced = find_unsynced_local_profiles(&self.profiles, &profiles);
                let pushed_cnt = unsynced.len();
                for local_prof in unsynced {
                    logger::info(&format!(
                        "Senkronize edilmemiş yerel profil otomatik gönderiliyor: '{}'",
                        local_prof.name
                    ));
                    self.push_profile(local_prof);
                }

                // Mevcut profillerle vault README tablolarını güncel tut (değişmediyse API PUT atmaz)
                if pushed_cnt == 0 && !self.profiles.is_empty() {
                    self.sync_vault_readme();
                }

                fx.push(UiEffect::PushState);
                if downloaded > 0 {
                    logger::info(&format!("{source}: {downloaded} yeni profil indirildi."));
                    fx.push(UiEffect::Progress("done"));
                    fx.push(UiEffect::Toast(format!(
                        "{source}: {downloaded} yeni profil indirildi."
                    )));
                } else if pushed_cnt > 0 {
                    fx.push(UiEffect::Progress("loading"));
                } else {
                    fx.push(UiEffect::Progress("idle"));
                }
            }
            BgMessage::VisibilityUpdated(is_private) => {
                self.config.github_repo_private = is_private;
                let _ = vault::save_config(&self.config);
                fx.push(UiEffect::PushState);
                fx.push(UiEffect::Progress("done"));
                let lbl = if is_private { "Private" } else { "Public" };
                fx.push(UiEffect::Toast(format!("Depo görünürlüğü: {lbl}")));
            }
            BgMessage::UpdateAvailable(info) => {
                logger::info(&format!(
                    "Yeni sürüm bulundu: v{} (mevcut v{})",
                    info.latest_version, info.current_version
                ));
                self.available_update = Some(info);
                fx.push(UiEffect::PushState);
            }
            BgMessage::UpdateReadyToRestart => {
                logger::info("Güncelleme doğrulandı, yeniden başlatılıyor...");
                self.cancel_polling();
                fx.push(UiEffect::Exit);
            }
        }
        fx
    }

    fn capture_system(
        &self,
        name: &str,
        description: &str,
        hw: Option<HardwareNote>,
    ) -> Result<ProfileData, String> {
        win_settings::capture_current_system(
            name,
            description,
            ModuleSelection::default(),
            hw,
            &self.config.custom_games,
            &self.config.disabled_game_ids,
            self.config.preferred_steam_id3.as_deref(),
        )
    }

    fn refresh_system(&mut self) {
        if let Ok(sys) = self.capture_system("Mevcut Sistem", "", None) {
            self.current_system = sys;
        }
    }

    fn reload_profiles(&mut self) {
        if let Ok(list) = self.vault.list_profiles() {
            self.profiles = list;
        }
    }

    fn request_uac_and_save(&mut self, action: PendingAdminAction) -> bool {
        logger::info("Yönetici izni (UAC) isteniyor.");
        let _ = self.vault.save_pending_action(&action);
        if win_settings::admin::relaunch_as_admin_with_args(Some("--resume-admin")).is_ok() {
            self.cancel_polling();
            true
        } else {
            logger::warn("Kullanıcı UAC yükseltmesini reddetti.");
            let _ = self.vault.take_pending_action();
            false
        }
    }

    fn execute_apply(
        &mut self,
        prof: &ProfileData,
        selection: ModuleSelection,
        fx: &mut Vec<UiEffect>,
    ) {
        logger::info(&format!(
            "Profil uygulanıyor: '{}' (admin={}, all_steam={})",
            prof.name, self.is_admin, self.config.apply_to_all_steam_users
        ));
        let pre_apply_label = format!("Before '{}'", prof.name);
        match self.capture_system("pre-apply", &pre_apply_label, None) {
            Ok(cur) => {
                if let Err(e) = self.vault.save_pre_apply_rollback(&cur) {
                    logger::error(&format!(
                        "Rollback yedeği diske yazılamadı, uygulama iptal edildi: {e}"
                    ));
                    fx.push(UiEffect::Progress("idle"));
                    fx.push(UiEffect::Toast(format!(
                        "Güvenlik yedeği alınamadığı için uygulama iptal edildi: {e}"
                    )));
                    return;
                }
            }
            Err(e) => {
                logger::error(&format!(
                    "Rollback için mevcut sistem yakalanamadı, uygulama iptal edildi: {e}"
                ));
                fx.push(UiEffect::Progress("idle"));
                fx.push(UiEffect::Toast(format!(
                    "Güvenlik yedeği alınamadığı için uygulama iptal edildi: {e}"
                )));
                return;
            }
        }
        let errs = win_settings::apply_profile(
            prof,
            selection,
            self.config.preferred_steam_id3.as_deref(),
            self.config.apply_to_all_steam_users,
        );

        // Uygulama sonrası canlı geri okuma (readback) ile gerçek doğrulama
        self.refresh_system();
        let unverified: Vec<_> = win_settings::compute_diff(&self.current_system, prof, selection)
            .into_iter()
            .filter(|d| d.changed)
            .collect();

        fx.push(UiEffect::PushState);
        fx.push(UiEffect::Progress("done"));

        if errs.is_empty() && unverified.is_empty() {
            logger::info(&format!("Profil uygulandı ve doğrulandı: '{}'", prof.name));
            fx.push(UiEffect::Toast(format!(
                "'{}' uygulandı ve doğrulandı (Geri Al hazır).",
                prof.name
            )));
        } else if !errs.is_empty() {
            for e in &errs {
                logger::warn(&format!("Uygulama uyarısı ('{}'): {e}", prof.name));
            }
            for d in &unverified {
                logger::warn(&format!(
                    "Doğrulanamadı ('{}'): {} / {} (beklenen={}, gözlenen={})",
                    prof.name, d.module, d.field, d.target, d.current
                ));
            }
            fx.push(UiEffect::Toast(format!("Kısmi uyarı: {}", errs[0])));
        } else {
            for d in &unverified {
                logger::warn(&format!(
                    "Doğrulanamadı ('{}'): {} / {} (beklenen={}, gözlenen={})",
                    prof.name, d.module, d.field, d.target, d.current
                ));
            }
            fx.push(UiEffect::Toast(format!(
                "'{}' uygulandı ancak {} ayar doğrulanamadı (Farklar sekmesine bak).",
                prof.name,
                unverified.len()
            )));
        }
    }

    fn execute_rollback(&mut self, rb: &ProfileData, fx: &mut Vec<UiEffect>) {
        logger::info(&format!("Geri alma başlatıldı (admin={})", self.is_admin));
        let errs = win_settings::apply_profile(
            rb,
            ModuleSelection::default(),
            self.config.preferred_steam_id3.as_deref(),
            self.config.apply_to_all_steam_users,
        );
        self.refresh_system();
        let unverified: Vec<_> =
            win_settings::compute_diff(&self.current_system, rb, ModuleSelection::default())
                .into_iter()
                .filter(|d| d.changed)
                .collect();

        fx.push(UiEffect::PushState);
        fx.push(UiEffect::Progress("done"));
        if errs.is_empty() && unverified.is_empty() {
            logger::info("Geri alma tamamlandı ve doğrulandı.");
            fx.push(UiEffect::Toast(
                "Önceki sistem ayarlarına geri dönüldü ve doğrulandı.".into(),
            ));
        } else if !errs.is_empty() {
            for e in &errs {
                logger::warn(&format!("Geri alma uyarısı: {e}"));
            }
            fx.push(UiEffect::Toast(format!("Kısmi geri alma: {}", errs[0])));
        } else {
            for d in &unverified {
                logger::warn(&format!(
                    "Geri alma doğrulanamadı: {} / {} (beklenen={}, gözlenen={})",
                    d.module, d.field, d.target, d.current
                ));
            }
            fx.push(UiEffect::Toast(format!(
                "Geri alındı ancak {} ayar doğrulanamadı.",
                unverified.len()
            )));
        }
    }

    fn resume_pending_admin_action(&mut self, pending: PendingAdminAction, fx: &mut Vec<UiEffect>) {
        match pending {
            PendingAdminAction::Apply {
                profile_name,
                selection,
            } => {
                if let Some(prof) = self
                    .profiles
                    .iter()
                    .find(|p| p.name == profile_name)
                    .cloned()
                {
                    self.execute_apply(&prof, selection, fx);
                }
            }
            PendingAdminAction::Rollback { id } => {
                let rb = match id.as_deref() {
                    Some(sid) if !sid.trim().is_empty() => self.vault.load_rollback_by_id(sid),
                    _ => self.vault.load_last_rollback(),
                };
                if let Some(rb) = rb {
                    self.execute_rollback(&rb, fx);
                }
            }
        }
    }

    fn start_device_flow(&mut self) {
        self.cancel_polling();
        self.force_welcome = true;
        if self.config.github_client_id.trim().is_empty() {
            self.config.github_client_id = github::DEFAULT_GITHUB_CLIENT_ID.to_string();
        }
        let _ = vault::save_config(&self.config);
        let cid = self.config.github_client_id.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || match github::start_device_flow(&cid) {
            Ok(resp) => {
                let _ = proxy.send_event(AppEvent::Bg(BgMessage::DeviceStarted(resp)));
            }
            Err(e) => {
                let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
            }
        });
    }

    fn begin_polling(&mut self, resp: DeviceCodeResponse) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.poll_cancel = Some(cancel.clone());
        let cid = self.config.github_client_id.clone();
        let code = resp.device_code.clone();
        let interval = resp.interval.max(5);
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_secs(interval));
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let status = github::poll_device_token(&cid, &code);
                let done =
                    !matches!(status, DevicePollStatus::Pending | DevicePollStatus::SlowDown);
                let _ = proxy.send_event(AppEvent::Bg(BgMessage::DevicePolled(status)));
                if done {
                    break;
                }
            }
        });
    }

    fn finish_login(&mut self, token: String) {
        let repo_name = self.config.github_repo_name.clone();
        let is_private = self.config.github_repo_private;
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            if let Err(e) = github::save_token(&token) {
                let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                return;
            }
            match github::get_authenticated_user(&token) {
                Ok(username) => match github::ensure_repo(&token, &username, &repo_name, is_private)
                {
                    Ok(actual_priv) => {
                        let _ = proxy.send_event(AppEvent::Bg(BgMessage::AuthSuccess {
                            username: username.clone(),
                            repo_private: actual_priv,
                            message: format!("GitHub bağlandı: @{username}"),
                        }));
                    }
                    Err(e) => {
                        let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                    }
                },
                Err(e) => {
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                }
            }
        });
    }

    fn sync_vault_readme(&self) {
        let Some(token) = github::load_token() else {
            return;
        };
        let Some(owner) = self.config.github_username.clone() else {
            return;
        };
        let repo = self.config.github_repo_name.clone();
        let all_profiles = self.profiles.clone();

        std::thread::spawn(move || {
            let _ = github::update_vault_readme(&token, &owner, &repo, &all_profiles);
        });
    }

    fn delete_remote_profile(&self, profile_name: String) {
        let Some(token) = github::load_token() else {
            return;
        };
        let Some(owner) = self.config.github_username.clone() else {
            return;
        };
        let repo = self.config.github_repo_name.clone();
        let all_profiles = self.profiles.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            match github::delete_profile(&token, &owner, &repo, &profile_name) {
                Ok(()) => {
                    let _ = github::update_vault_readme(&token, &owner, &repo, &all_profiles);
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(format!(
                        "'{profile_name}' GitHub'dan da silindi."
                    ))));
                }
                Err(e) => {
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                }
            }
        });
    }

    fn push_profile(&self, profile: ProfileData) {
        let Some(token) = github::load_token() else {
            return;
        };
        let Some(owner) = self.config.github_username.clone() else {
            return;
        };
        let repo = self.config.github_repo_name.clone();
        let all_profiles = self.profiles.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            let msg = format!("Profil: {}", profile.name);
            match github::push_profile(&token, &owner, &repo, &profile, &msg) {
                Ok(()) => {
                    let _ = github::update_vault_readme(&token, &owner, &repo, &all_profiles);
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(format!(
                        "'{}' GitHub'a gönderildi.",
                        profile.name
                    ))));
                }
                Err(e) => {
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                }
            }
        });
    }

    fn check_for_updates(&self) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            if let Ok(Some(info)) = updater::check_latest_release() {
                let _ = proxy.send_event(AppEvent::Bg(BgMessage::UpdateAvailable(info)));
            }
        });
    }

    fn pull_own_repo(&self) {
        let Some(token) = github::load_token() else {
            return;
        };
        let Some(owner) = self.config.github_username.clone() else {
            return;
        };
        let repo = self.config.github_repo_name.clone();
        let proxy = self.proxy.clone();

        std::thread::spawn(move || {
            match github::pull_all_profiles(Some(&token), &owner, &repo) {
                Ok(profiles) => {
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::PulledProfiles {
                        profiles,
                        source: format!("{owner}/{repo}"),
                    }));
                }
                Err(e) => {
                    let _ = proxy.send_event(AppEvent::Bg(BgMessage::Toast(e)));
                }
            }
        });
    }
}

/// Yerelde olup uzak GitHub deposunda eksik veya daha güncel olan profilleri belirler.
fn find_unsynced_local_profiles(
    local: &[ProfileData],
    remote: &[ProfileData],
) -> Vec<ProfileData> {
    local
        .iter()
        .filter(|lp| {
            let rem = remote
                .iter()
                .find(|rp| vault::slugify(&rp.name) == vault::slugify(&lp.name));
            match rem {
                None => true,
                Some(rp) => lp.updated_at > rp.updated_at && *lp != rp,
            }
        })
        .cloned()
        .collect()
}

fn empty_profile(name: &str) -> ProfileData {
    ProfileData {
        name: name.into(),
        description: String::new(),
        updated_at: String::new(),
        schema_version: ProfileData::current_schema_version(),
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_command_json_contract_deserializes_all_ui_commands() {
        let payloads = [
            r#"{"cmd":"ready"}"#,
            r#"{"cmd":"show_welcome"}"#,
            r#"{"cmd":"choose_guest"}"#,
            r#"{"cmd":"start_device_flow"}"#,
            r#"{"cmd":"cancel_device_flow"}"#,
            r#"{"cmd":"open_device_url"}"#,
            r#"{"cmd":"login_pat","token":"ghp_test"}"#,
            r#"{"cmd":"logout_github"}"#,
            r#"{"cmd":"toggle_visibility"}"#,
            r#"{"cmd":"create_profile","name":"CS2","dpi":400,"hz":1000}"#,
            r#"{"cmd":"delete_profile","name":"CS2"}"#,
            r#"{"cmd":"apply_profile","index":0,"selection":{"mouse":true,"keyboard":false,"display":false,"power":false,"gaming_latency":false,"visual_focus":false,"audio":false,"network":false,"services":false,"game_configs":false,"nvidia":false,"startup":false}}"#,
            r#"{"cmd":"rollback"}"#,
            r#"{"cmd":"refresh_system"}"#,
            r#"{"cmd":"minimize_window"}"#,
            r#"{"cmd":"close_window"}"#,
            r#"{"cmd":"drag_window"}"#,
            r#"{"cmd":"set_vault_path","path":"E:\\Vault"}"#,
            r#"{"cmd":"open_vault_dir"}"#,
            r#"{"cmd":"open_logs_dir"}"#,
            r#"{"cmd":"open_app_repo"}"#,
            r#"{"cmd":"add_custom_game","name":"Test","path":"C:\\Games\\Test"}"#,
            r#"{"cmd":"remove_custom_game","index":0}"#,
            r#"{"cmd":"open_game_dir","path":"C:\\Games\\CS2"}"#,
            r#"{"cmd":"set_steam_user","steam_id3":"123456"}"#,
            r#"{"cmd":"set_steam_user","steam_id3":null}"#,
            r#"{"cmd":"set_apply_all_steam_users","enabled":true}"#,
            r#"{"cmd":"set_language","language":"en"}"#,
            r#"{"cmd":"install_update"}"#,
        ];

        for raw in payloads {
            let parsed: Result<IpcCmd, _> = serde_json::from_str(raw);
            assert!(parsed.is_ok(), "IPC komutu çözümlenemedi: {raw}");
        }
    }

    #[test]
    fn unsynced_local_profiles_detects_missing_and_newer() {
        let mut p_same = empty_profile("Same");
        p_same.updated_at = "2026-12-14T10:00:00Z".into();

        let mut p_offline = empty_profile("OfflineOnly");
        p_offline.updated_at = "2026-12-14T11:00:00Z".into();

        let mut p_newer_local = empty_profile("NewerLocal");
        p_newer_local.updated_at = "2026-12-14T12:00:00Z".into();
        p_newer_local.description = "güncel".into();

        let mut p_older_remote = empty_profile("NewerLocal");
        p_older_remote.updated_at = "2026-12-14T09:00:00Z".into();

        let local = vec![p_same.clone(), p_offline.clone(), p_newer_local.clone()];
        let remote = vec![p_same, p_older_remote];

        let unsynced = find_unsynced_local_profiles(&local, &remote);
        assert_eq!(unsynced.len(), 2);
        assert!(unsynced.iter().any(|p| p.name == "OfflineOnly"));
        assert!(unsynced.iter().any(|p| p.name == "NewerLocal"));
    }
}
