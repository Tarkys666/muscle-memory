pub mod admin;
pub mod audio;
pub mod display;
pub mod game_configs;
pub mod gaming_latency;
pub mod hardware;
pub mod keyboard;
pub mod mouse;
pub mod network;
pub mod nvidia;
pub mod power;
pub mod services;
pub mod startup;
pub mod visual_focus;

use crate::models::{
    AudioSettings, CustomGameRule, DiffItem, HardwareNote, ModuleSelection, ProfileData,
};
use chrono::Utc;

/// Mevcut Windows sisteminden seçili modülleri okur.
pub fn capture_current_system(
    name: &str,
    description: &str,
    selection: ModuleSelection,
    hardware_note: Option<HardwareNote>,
    custom_games: &[CustomGameRule],
    disabled_game_ids: &[String],
    preferred_steam_id3: Option<&str>,
) -> Result<ProfileData, String> {
    let mouse = if selection.mouse {
        Some(mouse::read_mouse_settings()?)
    } else {
        None
    };

    let keyboard = if selection.keyboard {
        Some(keyboard::read_keyboard_settings()?)
    } else {
        None
    };

    let display = if selection.display {
        Some(display::read_display_settings()?)
    } else {
        None
    };

    let power = if selection.power {
        Some(power::read_power_settings()?)
    } else {
        None
    };

    let gaming_latency = if selection.gaming_latency {
        Some(gaming_latency::read_gaming_latency_settings()?)
    } else {
        None
    };

    let visual_focus = if selection.visual_focus {
        Some(visual_focus::read_visual_focus_settings()?)
    } else {
        None
    };

    let audio = if selection.audio {
        Some(audio::read_audio_settings()?)
    } else {
        None
    };

    let network = if selection.network {
        Some(network::read_network_settings()?)
    } else {
        None
    };

    let services = if selection.services {
        Some(services::read_services_settings()?)
    } else {
        None
    };

    let game_configs = if selection.game_configs {
        Some(game_configs::read_game_configs(
            custom_games,
            disabled_game_ids,
            preferred_steam_id3,
        )?)
    } else {
        None
    };

    let nvidia = if selection.nvidia {
        nvidia::read_nvidia_settings()?
    } else {
        None
    };

    let startup = if selection.startup {
        Some(startup::read_startup_settings()?)
    } else {
        None
    };

    let hw = hardware_note.filter(|h| !h.is_empty());
    let hardware_specs = hardware::read_hardware_specs();

    Ok(ProfileData {
        name: name.to_string(),
        description: description.to_string(),
        updated_at: Utc::now().to_rfc3339(),
        schema_version: ProfileData::current_schema_version(),
        hardware_note: hw,
        hardware_specs,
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

/// Seçili modülleri Windows sistemine uygular. Hata/uyarı listesi döner.
pub fn apply_profile(
    profile: &ProfileData,
    selection: ModuleSelection,
    preferred_steam_id3: Option<&str>,
    apply_to_all_steam_users: bool,
) -> Vec<String> {
    let mut errors = Vec::new();

    if selection.mouse
        && let Some(ref m) = profile.mouse
        && let Err(e) = mouse::apply_mouse_settings(m)
    {
        errors.push(format!("Fare: {e}"));
    }

    if selection.keyboard
        && let Some(ref k) = profile.keyboard
        && let Err(e) = keyboard::apply_keyboard_settings(k)
    {
        errors.push(format!("Klavye: {e}"));
    }

    if selection.display
        && let Some(ref d) = profile.display
        && let Err(e) = display::apply_display_settings(d)
    {
        errors.push(format!("Ekran: {e}"));
    }

    if selection.power
        && let Some(ref p) = profile.power
        && let Err(e) = power::apply_power_settings(p)
    {
        errors.push(format!("Güç: {e}"));
    }

    if selection.gaming_latency
        && let Some(ref g) = profile.gaming_latency
        && let Err(e) = gaming_latency::apply_gaming_latency_settings(g)
    {
        errors.push(format!("Gecikme/Oyun: {e}"));
    }

    if selection.visual_focus
        && let Some(ref v) = profile.visual_focus
        && let Err(e) = visual_focus::apply_visual_focus_settings(v)
    {
        errors.push(format!("Görsel/Odak: {e}"));
    }

    if selection.audio
        && let Some(ref a) = profile.audio
        && let Err(e) = audio::apply_audio_settings(a)
    {
        errors.push(format!("Ses: {e}"));
    }

    if selection.network
        && let Some(ref n) = profile.network
        && let Err(e) = network::apply_network_settings(n)
    {
        errors.push(format!("Ağ: {e}"));
    }

    if selection.services
        && let Some(ref s) = profile.services
        && let Err(e) = services::apply_services_settings(s)
    {
        errors.push(format!("Servisler: {e}"));
    }

    if selection.game_configs
        && let Some(ref gc) = profile.game_configs
        && let Err(e) = game_configs::apply_game_configs(
            gc,
            preferred_steam_id3,
            apply_to_all_steam_users,
        )
    {
        errors.push(format!("Oyun CFG: {e}"));
    }

    if selection.nvidia
        && let Some(ref nv) = profile.nvidia
        && let Err(e) = nvidia::apply_nvidia_settings(nv)
    {
        errors.push(format!("NVIDIA: {e}"));
    }

    if selection.startup
        && let Some(ref st) = profile.startup
        && let Err(e) = startup::apply_startup_settings(st)
    {
        errors.push(format!("Başlangıç: {e}"));
    }

    errors
}

fn push_diff(
    rows: &mut Vec<DiffItem>,
    module: &'static str,
    field: impl Into<String>,
    current: String,
    target: String,
    changed: bool,
) {
    rows.push(DiffItem {
        module,
        field: field.into(),
        current,
        target,
        changed,
    });
}

/// Seçili modüllerde gerçek sistemle farklı olan ve Yönetici (Admin) izni gerektiren
/// bir değişiklik (Servis, Ağ/Nagle, MPO/Kuyruk, HAGS) var mı kontrol eder.
pub fn needs_admin_for_apply(
    current: &ProfileData,
    target: &ProfileData,
    selection: ModuleSelection,
) -> bool {
    let diffs = compute_diff(current, target, selection);
    diffs.iter().any(|d| {
        if !d.changed {
            return false;
        }
        matches!(d.module, "Servis" | "Ağ")
            || (d.module == "Gecikme"
                && (d.field.contains("MPO") || d.field.contains("QueueSize")))
            || (d.module == "Güç" && d.field == "HAGS")
    })
}

/// Mevcut sistem ile hedef profil arasındaki farkları (diff) çıkarır.
pub fn compute_diff(
    current: &ProfileData,
    target: &ProfileData,
    selection: ModuleSelection,
) -> Vec<DiffItem> {
    let mut rows = Vec::new();

    if selection.mouse
        && let (Some(c), Some(t)) = (&current.mouse, &target.mouse)
    {
        push_diff(
            &mut rows,
            "Fare",
            "İşaretçi Hızı (1-20)",
            format!("{}/20", c.speed),
            format!("{}/20", t.speed),
            c.speed != t.speed,
        );
        push_diff(
            &mut rows,
            "Fare",
            "İvme (EPP)",
            bool_tr(c.enhance_pointer_precision),
            bool_tr(t.enhance_pointer_precision),
            c.enhance_pointer_precision != t.enhance_pointer_precision,
        );
        push_diff(
            &mut rows,
            "Fare",
            "Tekerlek Satır",
            c.wheel_scroll_lines.to_string(),
            t.wheel_scroll_lines.to_string(),
            c.wheel_scroll_lines != t.wheel_scroll_lines,
        );
        push_diff(
            &mut rows,
            "Fare",
            "Sol/Sağ Tuş Takas",
            bool_tr(c.swap_buttons),
            bool_tr(t.swap_buttons),
            c.swap_buttons != t.swap_buttons,
        );
    }

    if selection.keyboard
        && let (Some(c), Some(t)) = (&current.keyboard, &target.keyboard)
    {
        push_diff(
            &mut rows,
            "Klavye",
            "Tekrar Gecikmesi (0-3)",
            c.repeat_delay.to_string(),
            t.repeat_delay.to_string(),
            c.repeat_delay != t.repeat_delay,
        );
        push_diff(
            &mut rows,
            "Klavye",
            "Tekrar Hızı (0-31)",
            c.repeat_speed.to_string(),
            t.repeat_speed.to_string(),
            c.repeat_speed != t.repeat_speed,
        );
        push_diff(
            &mut rows,
            "Klavye",
            "Yapışkan Tuşlar",
            bool_tr(c.sticky_keys_enabled),
            bool_tr(t.sticky_keys_enabled),
            c.sticky_keys_enabled != t.sticky_keys_enabled,
        );
        push_diff(
            &mut rows,
            "Klavye",
            "Filtre Tuşları",
            bool_tr(c.filter_keys_enabled),
            bool_tr(t.filter_keys_enabled),
            c.filter_keys_enabled != t.filter_keys_enabled,
        );
    }

    if selection.display
        && let (Some(c), Some(t)) = (&current.display, &target.display)
    {
        push_diff(
            &mut rows,
            "Ekran",
            "Çözünürlük",
            format!("{}x{}", c.width, c.height),
            format!("{}x{}", t.width, t.height),
            c.width != t.width || c.height != t.height,
        );
        push_diff(
            &mut rows,
            "Ekran",
            "Yenileme Hızı",
            format!("{} Hz", c.refresh_hz),
            format!("{} Hz", t.refresh_hz),
            c.refresh_hz != t.refresh_hz,
        );
        push_diff(
            &mut rows,
            "Ekran",
            "DPI Ölçekleme",
            format!("{}%", c.dpi_scale_percent),
            format!("{}%", t.dpi_scale_percent),
            c.dpi_scale_percent != t.dpi_scale_percent,
        );
    }

    if selection.power
        && let (Some(c), Some(t)) = (&current.power, &target.power)
    {
        push_diff(
            &mut rows,
            "Güç",
            "Güç Planı",
            c.active_scheme_name.clone(),
            t.active_scheme_name.clone(),
            c.active_scheme_guid != t.active_scheme_guid,
        );
        push_diff(
            &mut rows,
            "Güç",
            "Oyun Modu",
            bool_tr(c.game_mode_enabled),
            bool_tr(t.game_mode_enabled),
            c.game_mode_enabled != t.game_mode_enabled,
        );
        if let (Some(ch), Some(th)) = (c.hags_enabled, t.hags_enabled) {
            push_diff(&mut rows, "Güç", "HAGS", bool_tr(ch), bool_tr(th), ch != th);
        }
    }

    if selection.gaming_latency
        && let (Some(c), Some(t)) = (&current.gaming_latency, &target.gaming_latency)
    {
        push_diff(
            &mut rows,
            "Gecikme",
            "Xbox GameDVR / Kayıt",
            bool_tr(c.game_dvr_enabled),
            bool_tr(t.game_dvr_enabled),
            c.game_dvr_enabled != t.game_dvr_enabled,
        );
        push_diff(
            &mut rows,
            "Gecikme",
            "Tam Ekran İyileştirme (FSO)",
            bool_tr(!c.fso_disabled),
            bool_tr(!t.fso_disabled),
            c.fso_disabled != t.fso_disabled,
        );
        if let (Some(cm), Some(tm)) = (c.mpo_disabled, t.mpo_disabled) {
            push_diff(
                &mut rows,
                "Gecikme",
                "MPO (Multi-Plane Overlay)",
                bool_tr(!cm),
                bool_tr(!tm),
                cm != tm,
            );
        }
        if t.mouse_data_queue_size.is_some() || c.mouse_data_queue_size.is_some() {
            push_diff(
                &mut rows,
                "Gecikme",
                "MouseDataQueueSize",
                opt_u32_tr(c.mouse_data_queue_size),
                opt_u32_tr(t.mouse_data_queue_size),
                c.mouse_data_queue_size != t.mouse_data_queue_size,
            );
        }
        if t.keyboard_data_queue_size.is_some() || c.keyboard_data_queue_size.is_some() {
            push_diff(
                &mut rows,
                "Gecikme",
                "KeyboardDataQueueSize",
                opt_u32_tr(c.keyboard_data_queue_size),
                opt_u32_tr(t.keyboard_data_queue_size),
                c.keyboard_data_queue_size != t.keyboard_data_queue_size,
            );
        }
    }

    if selection.visual_focus
        && let (Some(c), Some(t)) = (&current.visual_focus, &target.visual_focus)
    {
        push_diff(
            &mut rows,
            "Görsel",
            "Şeffaflık Efektleri",
            bool_tr(c.transparency_enabled),
            bool_tr(t.transparency_enabled),
            c.transparency_enabled != t.transparency_enabled,
        );
        push_diff(
            &mut rows,
            "Görsel",
            "Pencere Animasyonları",
            bool_tr(c.animations_enabled),
            bool_tr(t.animations_enabled),
            c.animations_enabled != t.animations_enabled,
        );
        push_diff(
            &mut rows,
            "Görsel",
            "Bildirimler (Toast)",
            bool_tr(c.notifications_enabled),
            bool_tr(t.notifications_enabled),
            c.notifications_enabled != t.notifications_enabled,
        );
        if let (Some(cu), Some(tu)) = (c.usb_selective_suspend_ac, t.usb_selective_suspend_ac) {
            push_diff(
                &mut rows,
                "Görsel",
                "USB Seçici Askıya Alma (AC)",
                bool_tr(cu),
                bool_tr(tu),
                cu != tu,
            );
        }
    }

    if selection.audio
        && let (Some(c), Some(t)) = (&current.audio, &target.audio)
    {
        push_diff(
            &mut rows,
            "Ses",
            "İletişim Sesi Kısma",
            AudioSettings::ducking_label(c.communications_ducking).into(),
            AudioSettings::ducking_label(t.communications_ducking).into(),
            c.communications_ducking != t.communications_ducking,
        );
    }

    if selection.network
        && let (Some(c), Some(t)) = (&current.network, &target.network)
    {
        if c.network_throttling_index.is_some() || t.network_throttling_index.is_some() {
            push_diff(
                &mut rows,
                "Ağ",
                "NetworkThrottlingIndex",
                format_nti(c.network_throttling_index),
                format_nti(t.network_throttling_index),
                c.network_throttling_index != t.network_throttling_index,
            );
        }
        if c.system_responsiveness.is_some() || t.system_responsiveness.is_some() {
            push_diff(
                &mut rows,
                "Ağ",
                "SystemResponsiveness",
                opt_u32_tr(c.system_responsiveness),
                opt_u32_tr(t.system_responsiveness),
                c.system_responsiveness != t.system_responsiveness,
            );
        }
        if let (Some(cn), Some(tn)) = (c.nagle_disabled, t.nagle_disabled) {
            push_diff(
                &mut rows,
                "Ağ",
                "Nagle Algoritması",
                bool_tr(!cn),
                bool_tr(!tn),
                cn != tn,
            );
        }
    }

    if selection.services
        && let (Some(c), Some(t)) = (&current.services, &target.services)
    {
        for target_svc in &t.entries {
            if !services::is_allowed_service(&target_svc.name) {
                continue;
            }
            let cur_svc = c
                .entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(&target_svc.name));
            let cur_label = cur_svc
                .map(|e| e.start_type.label_tr().to_string())
                .unwrap_or_else(|| "Yok".into());
            let changed = cur_svc
                .map(|e| e.start_type != target_svc.start_type)
                .unwrap_or(false);

            push_diff(
                &mut rows,
                "Servis",
                target_svc.display_name.clone(),
                cur_label,
                target_svc.start_type.label_tr().to_string(),
                changed,
            );
        }
    }

    if selection.game_configs
        && let Some(ref t_games) = target.game_configs
    {
        for t_game in &t_games.games {
            let c_game = current
                .game_configs
                .as_ref()
                .and_then(|cg| cg.games.iter().find(|g| g.game_id == t_game.game_id));

            let mut diff_files = 0usize;
            for tf in &t_game.files {
                let same = c_game
                    .and_then(|cg| {
                        cg.files
                            .iter()
                            .find(|cf| cf.relative_name.eq_ignore_ascii_case(&tf.relative_name))
                    })
                    .map(|cf| cf.content == tf.content)
                    .unwrap_or(false);
                if !same {
                    diff_files += 1;
                }
            }

            let cur_summary = match c_game {
                Some(cg) => format!("{} dosya", cg.files.len()),
                None => "Kurulu / Yok".into(),
            };
            let target_summary = if diff_files == 0 {
                format!("{} dosya", t_game.files.len())
            } else {
                format!("{} dosya ({} farklı)", t_game.files.len(), diff_files)
            };

            push_diff(
                &mut rows,
                "Oyun CFG",
                t_game.display_name.clone(),
                cur_summary,
                target_summary,
                diff_files > 0,
            );
        }
    }

    if selection.nvidia
        && let (Some(c_nv), Some(t_nv)) = (&current.nvidia, &target.nvidia)
    {
        const CORE_NV_IDS: &[u32] = &[
            0x00A8_79CF, // V-Sync
            0x1057_EB71, // Power Management
            0x00CE_2691, // Texture Quality
            0x20C1_221E, // Threaded Optimization
            0x1194_F158, // Global G-SYNC
            0x1083_5002, // Max FPS
        ];

        for t_entry in &t_nv.drs_entries {
            if !nvidia::is_allowed_drs_id(t_entry.setting_id) {
                continue;
            }
            let c_entry = c_nv
                .drs_entries
                .iter()
                .find(|e| e.setting_id == t_entry.setting_id);

            let (cur_val, cur_user) = c_entry
                .map(|e| (e.value, e.is_user_defined))
                .unwrap_or((0, false));
            let changed = cur_user != t_entry.is_user_defined
                || (t_entry.is_user_defined && cur_val != t_entry.value);

            let is_core = CORE_NV_IDS.contains(&t_entry.setting_id);
            if is_core || changed || t_entry.is_user_defined || cur_user {
                push_diff(
                    &mut rows,
                    "NVIDIA",
                    t_entry.label.clone(),
                    nvidia::format_drs_value(t_entry.setting_id, cur_val, cur_user),
                    nvidia::format_drs_value(
                        t_entry.setting_id,
                        t_entry.value,
                        t_entry.is_user_defined,
                    ),
                    changed,
                );
            }
        }
    }

    if selection.startup
        && let (Some(c_st), Some(t_st)) = (&current.startup, &target.startup)
    {
        for t_app in &t_st.entries {
            let cur_app = c_st
                .entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(&t_app.name));
            if let Some(cur) = cur_app {
                push_diff(
                    &mut rows,
                    "Başlangıç",
                    t_app.name.clone(),
                    bool_tr(cur.enabled),
                    bool_tr(t_app.enabled),
                    cur.enabled != t_app.enabled,
                );
            }
        }
    }

    rows
}

fn bool_tr(b: bool) -> String {
    if b {
        "Açık".into()
    } else {
        "Kapalı".into()
    }
}

fn opt_u32_tr(v: Option<u32>) -> String {
    match v {
        Some(n) => n.to_string(),
        None => "Varsayılan".into(),
    }
}

fn format_nti(v: Option<u32>) -> String {
    match v {
        Some(0xFFFF_FFFF) => "Kapalı (0xFFFFFFFF)".into(),
        Some(n) => n.to_string(),
        None => "Varsayılan".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_and_diff_readonly() {
        let sys = capture_current_system(
            "Test",
            "",
            ModuleSelection::default(),
            None,
            &[],
            &[],
            None,
        )
        .expect("Windows ayarları okunabilmeli");
        assert!(sys.mouse.is_some());
        assert!(sys.keyboard.is_some());
        assert!(sys.display.is_some());
        assert!(sys.power.is_some());
        assert!(sys.gaming_latency.is_some());
        assert!(sys.visual_focus.is_some());
        assert!(sys.audio.is_some());
        assert!(sys.network.is_some());
        assert!(sys.services.is_some());
        assert!(sys.game_configs.is_some());
        assert!(sys.startup.is_some());

        // Gerçek sistem okuma özeti (cargo test -- --nocapture ile görünür)
        let m = sys.mouse.as_ref().unwrap();
        let d = sys.display.as_ref().unwrap();
        let p = sys.power.as_ref().unwrap();
        let svc_cnt = sys.services.as_ref().unwrap().entries.len();
        let game_names: Vec<&str> = sys
            .game_configs
            .as_ref()
            .unwrap()
            .games
            .iter()
            .map(|g| g.display_name.as_str())
            .collect();
        let nv_cnt = sys.nvidia.as_ref().map(|n| n.drs_entries.len()).unwrap_or(0);
        let st_cnt = sys.startup.as_ref().unwrap().entries.len();
        println!(
            "[E2E OKUMA] Fare={}/20 EPP={} | Ekran={}x{}@{}Hz | Güç={} | Servis={} | Oyunlar={:?} | NVIDIA={} | Startup={}",
            m.speed, m.enhance_pointer_precision, d.width, d.height, d.refresh_hz,
            p.active_scheme_name, svc_cnt, game_names, nv_cnt, st_cnt
        );

        // Gizlilik kontrolü: export JSON içinde Windows kullanıcı adı veya PC adı sızmamalı
        let json = serde_json::to_string(&sys).unwrap();
        if let Ok(user) = std::env::var("USERNAME")
            && user.len() >= 4
        {
            assert!(
                !json.to_lowercase().contains(&format!("users\\{}", user.to_lowercase())),
                "Export JSON içinde kişisel kullanıcı yolu sızıntısı!"
            );
        }

        let diffs = compute_diff(&sys, &sys, ModuleSelection::default());
        assert!(diffs.len() >= 20);
        assert!(diffs.iter().all(|d| !d.changed));
    }

    #[test]
    fn needs_admin_detection_works() {
        let base = capture_current_system(
            "Base",
            "",
            ModuleSelection::default(),
            None,
            &[],
            &[],
            None,
        )
        .expect("okunabilmeli");

        // Sadece fare hızı değişirse admin gerekmez
        let mut only_mouse = base.clone();
        if let Some(ref mut m) = only_mouse.mouse {
            m.speed = if m.speed == 10 { 11 } else { 10 };
        }
        assert!(!needs_admin_for_apply(
            &base,
            &only_mouse,
            ModuleSelection::default()
        ));

        // Bir servis başlangıç türü değişirse admin gerekir
        let mut with_service = base.clone();
        if let Some(ref mut s) = with_service.services
            && let Some(first) = s.entries.first_mut()
        {
            first.start_type = match first.start_type {
                crate::models::ServiceStartType::Disabled => {
                    crate::models::ServiceStartType::Manual
                }
                _ => crate::models::ServiceStartType::Disabled,
            };
        }
        assert!(needs_admin_for_apply(
            &base,
            &with_service,
            ModuleSelection::default()
        ));

        // Ağ Nagle değişirse admin gerekir (ama network seçili değilse gerekmez)
        let mut with_nagle = base.clone();
        if let Some(ref mut n) = with_nagle.network {
            n.nagle_disabled = Some(!n.nagle_disabled.unwrap_or(false));
        }
        assert!(needs_admin_for_apply(
            &base,
            &with_nagle,
            ModuleSelection::default()
        ));
        let mut no_net = ModuleSelection::default();
        no_net.network = false;
        assert!(!needs_admin_for_apply(&base, &with_nagle, no_net));
    }

    #[test]
    fn compute_diff_respects_selective_module_filter() {
        let base = capture_current_system(
            "Base",
            "",
            ModuleSelection::default(),
            None,
            &[],
            &[],
            None,
        )
        .expect("okunabilmeli");

        let mut target = base.clone();
        if let Some(ref mut m) = target.mouse {
            m.speed = if m.speed == 10 { 12 } else { 10 };
        }
        if let Some(ref mut a) = target.audio {
            a.communications_ducking = if a.communications_ducking == 3 { 2 } else { 3 };
        }

        let only_mouse = ModuleSelection {
            mouse: true,
            keyboard: false,
            display: false,
            power: false,
            gaming_latency: false,
            visual_focus: false,
            audio: false,
            network: false,
            services: false,
            game_configs: false,
            nvidia: false,
            startup: false,
        };

        let diffs = compute_diff(&base, &target, only_mouse);
        assert!(!diffs.is_empty());
        assert!(diffs.iter().all(|d| d.module == "Fare"));
        assert!(diffs.iter().any(|d| d.changed));
    }

    #[test]
    fn individual_windows_modules_return_valid_ranges() {
        let m = mouse::read_mouse_settings().expect("Fare okunabilmeli");
        assert!((1..=20).contains(&m.speed));
        assert!(m.wheel_scroll_lines >= 1);

        let k = keyboard::read_keyboard_settings().expect("Klavye okunabilmeli");
        assert!(k.repeat_delay <= 3);
        assert!(k.repeat_speed <= 31);

        let d = display::read_display_settings().expect("Ekran okunabilmeli");
        assert!(d.width > 0 && d.height > 0);
        assert!(d.refresh_hz > 0);
        assert!(d.dpi_scale_percent >= 100);

        let p = power::read_power_settings().expect("Güç okunabilmeli");
        assert!(!p.active_scheme_guid.is_empty());

        let a = audio::read_audio_settings().expect("Ses okunabilmeli");
        assert!(a.communications_ducking <= 3);

        let _gl = gaming_latency::read_gaming_latency_settings().expect("Gecikme okunabilmeli");
        let _vf = visual_focus::read_visual_focus_settings().expect("Görsel okunabilmeli");
        let _net = network::read_network_settings().expect("Ağ okunabilmeli");
    }
}
