#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod github;
mod logger;
mod models;
#[cfg(test)]
mod stress_tests;
mod ui;
mod updater;
mod vault;
mod viewmodel;
mod win_settings;

fn main() {
    logger::info("Muscle Memory başlatıldı.");
    if let Err(e) = ui::run() {
        logger::error(&format!("Başlatma hatası: {e}"));
        eprintln!("Muscle Memory başlatılamadı: {e}");
    }
}

#[cfg(test)]
mod e2e_tests {
    use crate::github;
    use crate::models::{CustomGameRule, ModuleSelection};
    use crate::vault::{self, Vault};
    use crate::win_settings;
    use std::fs;

    /// Gerçek Windows + Oyun CFG + Vault Rollback + Canlı GitHub Push/Pull/Temizlik doğrulaması.
    /// Çalıştırmak için: `cargo test e2e_sync_restore_full -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn e2e_sync_restore_full() {
        println!("\n=== [1/5] GERÇEK SİSTEM YAKALAMA & GİZLİLİK DENETİMİ ===");
        let orig = win_settings::capture_current_system(
            "__e2e-sync-verify",
            "Otomatik E2E doğrulama",
            ModuleSelection::default(),
            None,
            &[],
            &[],
            None,
        )
        .expect("Sistem yakalanabilmeli");

        let json = serde_json::to_string(&orig).unwrap();
        let json_lower = json.to_lowercase();
        if let Ok(user) = std::env::var("USERNAME")
            && user.len() >= 4
        {
            assert!(
                !json_lower.contains(&format!("users\\{}", user.to_lowercase())),
                "Export JSON içinde Windows kullanıcı yolu sızıntısı!"
            );
        }
        if let Ok(pc) = std::env::var("COMPUTERNAME")
            && pc.len() >= 4
        {
            assert!(
                !json_lower.contains(&pc.to_lowercase()),
                "Export JSON içinde PC adı sızıntısı!"
            );
        }
        for u in win_settings::game_configs::list_steam_users() {
            if u.steam_id3.len() >= 6 {
                assert!(
                    !json.contains(&u.steam_id3),
                    "Export JSON içinde ham SteamID3 sızıntısı!"
                );
            }
        }
        println!("OK: 12 modül yakalandı, gizlilik denetimi temiz.");

        println!("\n=== [2/5] DEĞİŞMEMİŞ PROFİL UYGULAMA (SIFIR HATA / SAHTE ADMIN UYARISI YOK) ===");
        let same_errs = win_settings::apply_profile(&orig, ModuleSelection::default(), None, false);
        assert!(
            same_errs.is_empty(),
            "Değişmemiş profilde uyarı çıkmamalıydı: {same_errs:?}"
        );
        println!("OK: Değişmemiş profil 0 uyarıyla uygulandı.");

        println!("\n=== [3/5] GERÇEK WINDOWS AYAR DEĞİŞTİRME -> DIFF -> ROLLBACK GERİ YÜKLEME ===");
        let orig_wheel = orig.mouse.as_ref().unwrap().wheel_scroll_lines;
        let orig_duck = orig.audio.as_ref().unwrap().communications_ducking;
        let test_wheel = if orig_wheel == 3 { 5 } else { 3 };
        let test_duck = if orig_duck == 3 { 2 } else { 3 };

        let mut modified = orig.clone();
        modified.mouse.as_mut().unwrap().wheel_scroll_lines = test_wheel;
        modified.audio.as_mut().unwrap().communications_ducking = test_duck;

        let only_mouse_audio = ModuleSelection {
            mouse: true,
            audio: true,
            keyboard: false,
            display: false,
            power: false,
            gaming_latency: false,
            visual_focus: false,
            network: false,
            services: false,
            game_configs: false,
            nvidia: false,
            startup: false,
        };

        // Önce değiştirilmiş profili uygula
        let apply_errs = win_settings::apply_profile(&modified, only_mouse_audio, None, false);
        assert!(apply_errs.is_empty(), "HKCU uygulama hatası: {apply_errs:?}");

        // Gerçek Windows'tan tekrar oku ve değiştiğini doğrula
        let after_mod_mouse = win_settings::mouse::read_mouse_settings().unwrap();
        let after_mod_audio = win_settings::audio::read_audio_settings().unwrap();
        assert_eq!(after_mod_mouse.wheel_scroll_lines, test_wheel);
        assert_eq!(after_mod_audio.communications_ducking, test_duck);

        // Diff motorunun bu 2 farkı yakaladığını doğrula
        let after_mod_sys = win_settings::capture_current_system(
            "AfterMod",
            "",
            only_mouse_audio,
            None,
            &[],
            &[],
            None,
        )
        .unwrap();
        let diffs = win_settings::compute_diff(&after_mod_sys, &orig, only_mouse_audio);
        let changed_count = diffs.iter().filter(|d| d.changed).count();
        assert!(
            changed_count >= 2,
            "En az 2 fark bekleniyordu, bulunan: {changed_count}"
        );

        // Orijinal yedeği geri yükle (Restore / Rollback)
        let restore_errs = win_settings::apply_profile(&orig, only_mouse_audio, None, false);
        assert!(
            restore_errs.is_empty(),
            "Geri yükleme hatası: {restore_errs:?}"
        );

        // Orijinal değerlere birebir döndüğünü doğrula
        let restored_mouse = win_settings::mouse::read_mouse_settings().unwrap();
        let restored_audio = win_settings::audio::read_audio_settings().unwrap();
        assert_eq!(restored_mouse.wheel_scroll_lines, orig_wheel);
        assert_eq!(restored_audio.communications_ducking, orig_duck);
        println!(
            "OK: Fare tekerlek ({orig_wheel} -> {test_wheel} -> {orig_wheel}) ve Ses Ducking ({orig_duck:?} -> {test_duck:?} -> {orig_duck:?}) birebir geri yüklendi."
        );

        println!("\n=== [4/5] OYUN CFG & YEREL VAULT ROLLBACK DOĞRULAMASI ===");
        let tmp_root = std::env::temp_dir().join(format!(
            "mm_e2e_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let game_dir = tmp_root.join("fake_game_cfg");
        let vault_dir = tmp_root.join("vault");
        fs::create_dir_all(&game_dir).unwrap();
        let cfg_file = game_dir.join("autoexec.cfg");
        let original_cfg = "sensitivity \"1.55\"\nzoom_sensitivity_ratio \"1.0\"\n";
        fs::write(&cfg_file, original_cfg).unwrap();

        let custom_rules = vec![CustomGameRule {
            name: "E2E Test Game".into(),
            path: game_dir.to_string_lossy().into_owned(),
        }];

        let gc_snap =
            win_settings::game_configs::read_game_configs(&custom_rules, &[], None).unwrap();
        assert!(
            gc_snap.games.iter().any(|g| g.display_name == "E2E Test Game"),
            "Özel oyun CFG yakalanamadı"
        );

        // Dosyayı boz
        fs::write(&cfg_file, "sensitivity \"99.0\"\n").unwrap();
        assert_ne!(fs::read_to_string(&cfg_file).unwrap(), original_cfg);

        // Vault'a kaydet -> geri oku -> uygula
        let v = Vault::open(Some(&vault_dir.to_string_lossy())).unwrap();
        let mut cfg_prof = orig.clone();
        cfg_prof.game_configs = Some(gc_snap);
        v.save_pre_apply_rollback(&cfg_prof).unwrap();
        let loaded_rb = v.load_last_rollback().expect("Rollback okunmalı");
        win_settings::game_configs::apply_game_configs(
            loaded_rb.game_configs.as_ref().unwrap(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&cfg_file).unwrap(), original_cfg);
        let _ = fs::remove_dir_all(&tmp_root);
        println!("OK: Oyun CFG + Vault Rollback byte-for-byte geri yüklendi.");

        println!("\n=== [5/5] CANLI GITHUB SYNC (PUSH -> PULL -> EŞLEŞME -> TEMİZLİK) ===");
        let cfg = vault::load_config();
        match (github::load_token(), cfg.github_username.as_deref()) {
            (Some(token), Some(owner)) => {
                let repo = &cfg.github_repo_name;
                github::push_profile(&token, owner, repo, &orig, "E2E sync doğrulama")
                    .expect("GitHub push başarılı olmalı");

                let pulled = github::pull_all_profiles(Some(&token), owner, repo)
                    .expect("GitHub pull başarılı olmalı");
                let found = pulled
                    .iter()
                    .find(|p| p.name == orig.name)
                    .expect("Push edilen E2E profili GitHub'dan geri çekilebilmeli");
                assert_eq!(found, &orig, "Çekilen profil gönderilenle birebir aynı olmalı!");

                github::delete_remote_profile(&token, owner, repo, &orig.name)
                    .expect("Geçici E2E test dosyası GitHub'dan temizlenmeli");
                println!(
                    "OK: {owner}/{repo} üzerine Push -> Pull -> Birebir Eşleşme -> Temizlik tamamlandı."
                );
            }
            _ => {
                println!("ATLANDI: Bağlı GitHub oturumu bulunamadı (yerel testlerin tamamı geçti).");
            }
        }

        println!("\n>>> TÜM UÇTAN UCA SYNC & RESTORE DOĞRULAMALARI BAŞARILI <<<\n");
    }

    /// Resmi Windows 11 Ayarları (UI Automation) + Canlı NVIDIA NVAPI DRS yazma/geri okuma doğrulaması.
    /// Çalıştırmak için: `cargo test e2e_uia_and_nvidia_verify -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn e2e_uia_and_nvidia_verify() {
        use std::process::Command;

        fn read_uia_value(uri: &str, automation_id: &str) -> String {
            let ps = format!(
                r#"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Start-Process '{uri}'
Start-Sleep -Milliseconds 1800
$root = [System.Windows.Automation.AutomationElement]::RootElement
$wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
foreach ($w in $wins) {{
    try {{
        if ($w.Current.Name -like '*Ayarlar*' -or $w.Current.Name -like '*Settings*') {{
            $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, '{automation_id}')
            $el = $w.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
            if ($el) {{
                $pat = $null
                if ($el.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern, [ref]$pat)) {{
                    Write-Output $pat.Current.ToggleState
                    break
                }} elseif ($el.TryGetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern, [ref]$pat)) {{
                    Write-Output ([int]$pat.Current.Value)
                    break
                }}
            }}
        }}
    }} catch {{}}
}}
Get-Process -Name 'SystemSettings' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
"#
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
                .output()
                .expect("PowerShell UIA çalıştırılamadı");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }

        println!("\n=== [1/2] RESMİ WINDOWS 11 AYARLARI UIA ÇAPRAZ DOĞRULAMA ===");
        let orig = win_settings::capture_current_system(
            "UIA-Orig",
            "",
            ModuleSelection::default(),
            None,
            &[],
            &[],
            None,
        )
        .expect("Sistem yakalanabilmeli");

        let orig_wheel = orig.mouse.as_ref().unwrap().wheel_scroll_lines;
        let orig_gm = orig.power.as_ref().unwrap().game_mode_enabled;

        // 1. Önce resmi Windows Ayarları UIA değerlerini oku ve bizimkiyle eşleştir
        let ui_wheel_before = read_uia_value(
            "ms-settings:mousetouchpad",
            "SystemSettings_Input_Mouse_SetScrollLines_Slider",
        );
        let ui_gm_before = read_uia_value(
            "ms-settings:gaming-gamemode",
            "SystemSettings_Gaming_GameMode_Toggle_ToggleSwitch",
        );
        assert_eq!(ui_wheel_before, orig_wheel.to_string(), "Önceki Fare Tekerlek UIA uyuşmadı");
        assert_eq!(
            ui_gm_before,
            if orig_gm { "On" } else { "Off" },
            "Önceki Oyun Modu UIA uyuşmadı"
        );
        println!("OK [ÖNCE]: Resmi Windows UI -> Tekerlek={ui_wheel_before}, Oyun Modu={ui_gm_before}");

        // 2. Muscle Memory ile değiştir
        let test_wheel = if orig_wheel == 3 { 5 } else { 3 };
        let test_gm = !orig_gm;
        let mut modified = orig.clone();
        modified.mouse.as_mut().unwrap().wheel_scroll_lines = test_wheel;
        modified.power.as_mut().unwrap().game_mode_enabled = test_gm;

        let only_mouse_power = ModuleSelection {
            mouse: true,
            power: true,
            keyboard: false,
            display: false,
            gaming_latency: false,
            visual_focus: false,
            audio: false,
            network: false,
            services: false,
            game_configs: false,
            nvidia: false,
            startup: false,
        };
        let errs = win_settings::apply_profile(&modified, only_mouse_power, None, false);
        assert!(errs.is_empty(), "Uygulama hatası: {errs:?}");

        // 3. Resmi Windows Ayarları'nda UIA ile değiştiğini kanıtla
        let ui_wheel_after = read_uia_value(
            "ms-settings:mousetouchpad",
            "SystemSettings_Input_Mouse_SetScrollLines_Slider",
        );
        let ui_gm_after = read_uia_value(
            "ms-settings:gaming-gamemode",
            "SystemSettings_Gaming_GameMode_Toggle_ToggleSwitch",
        );
        assert_eq!(ui_wheel_after, test_wheel.to_string(), "Değiştirilen Fare Tekerlek resmi UI'da görünmedi");
        assert_eq!(
            ui_gm_after,
            if test_gm { "On" } else { "Off" },
            "Değiştirilen Oyun Modu resmi UI'da görünmedi"
        );
        println!("OK [DEĞİŞTİRİLDİ]: Resmi Windows UI -> Tekerlek={ui_wheel_after}, Oyun Modu={ui_gm_after}");

        // 4. Orijinal yedeği geri yükle ve resmi UI'da eski haline döndüğünü kanıtla
        let restore_errs = win_settings::apply_profile(&orig, only_mouse_power, None, false);
        assert!(restore_errs.is_empty(), "Geri yükleme hatası: {restore_errs:?}");

        let ui_wheel_restored = read_uia_value(
            "ms-settings:mousetouchpad",
            "SystemSettings_Input_Mouse_SetScrollLines_Slider",
        );
        let ui_gm_restored = read_uia_value(
            "ms-settings:gaming-gamemode",
            "SystemSettings_Gaming_GameMode_Toggle_ToggleSwitch",
        );
        assert_eq!(ui_wheel_restored, orig_wheel.to_string());
        assert_eq!(ui_gm_restored, if orig_gm { "On" } else { "Off" });
        println!("OK [GERİ YÜKLENDİ]: Resmi Windows UI -> Tekerlek={ui_wheel_restored}, Oyun Modu={ui_gm_restored}");

        println!("\n=== [2/2] CANLI NVIDIA NVAPI DRS YAZMA -> GERİ OKUMA -> GERİ YÜKLEME ===");
        if let Some(orig_nv) = orig.nvidia.clone() {
            const THREADED_OPT_ID: u32 = 0x20C1_221E;
            let orig_entry = orig_nv
                .drs_entries
                .iter()
                .find(|e| e.setting_id == THREADED_OPT_ID)
                .cloned()
                .expect("Threaded Optimization girişi bulunmalı");

            let test_val: u32 = if orig_entry.is_user_defined && orig_entry.value == 1 {
                2
            } else {
                1
            };

            let mut mod_nv = orig_nv.clone();
            if let Some(e) = mod_nv
                .drs_entries
                .iter_mut()
                .find(|e| e.setting_id == THREADED_OPT_ID)
            {
                e.value = test_val;
                e.is_user_defined = true;
            }

            // NVIDIA DRS veritabanına yaz
            win_settings::nvidia::apply_nvidia_settings(&mod_nv)
                .expect("NVIDIA DRS yazma başarılı olmalı");

            // Yepyeni bir NVAPI oturumuyla geri oku ve sürücüde gerçekten değiştiğini kanıtla
            let after_nv = win_settings::nvidia::read_nvidia_settings()
                .expect("NVAPI okuma")
                .expect("NVIDIA GPU bulunmalı");
            let after_entry = after_nv
                .drs_entries
                .iter()
                .find(|e| e.setting_id == THREADED_OPT_ID)
                .unwrap();
            assert!(after_entry.is_user_defined, "NVAPI DRS user-defined olarak kaydedilmemiş!");
            assert_eq!(after_entry.value, test_val, "NVAPI DRS değeri sürücüde değişmemiş!");
            println!(
                "OK [NVIDIA DEĞİŞTİRİLDİ]: Threaded Optimization {:?} (user={}) -> {} (user=true)",
                orig_entry.value, orig_entry.is_user_defined, after_entry.value
            );

            // Orijinal NVIDIA DRS durumunu geri yükle ve doğrula
            win_settings::nvidia::apply_nvidia_settings(&orig_nv)
                .expect("NVIDIA DRS geri yükleme başarılı olmalı");
            let restored_nv = win_settings::nvidia::read_nvidia_settings()
                .expect("NVAPI okuma")
                .expect("NVIDIA GPU bulunmalı");
            let restored_entry = restored_nv
                .drs_entries
                .iter()
                .find(|e| e.setting_id == THREADED_OPT_ID)
                .unwrap();
            assert_eq!(restored_entry.is_user_defined, orig_entry.is_user_defined);
            if orig_entry.is_user_defined {
                assert_eq!(restored_entry.value, orig_entry.value);
            }
            println!(
                "OK [NVIDIA GERİ YÜKLENDİ]: Threaded Optimization eski durumuna döndü (val={}, user={})",
                restored_entry.value, restored_entry.is_user_defined
            );
        } else {
            println!("ATLANDI: Bu sistemde NVIDIA GPU algılanmadı.");
        }

        println!("\n>>> RESMİ WINDOWS UIA + CANLI NVIDIA NVAPI DRS DOĞRULAMASI BAŞARILI <<<\n");
    }

    /// Yönetici (UAC) yetkisiyle canlı Windows Servis (`MapsBroker`) değiştirme -> `sc qc` doğrulama -> geri yükleme testi.
    /// Çalıştırmak için (Admin): `cargo test e2e_admin_service_verify -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn e2e_admin_service_verify() {
        use crate::models::ServiceStartType;
        use std::process::Command;

        assert!(
            win_settings::admin::is_elevated(),
            "Bu test Yönetici (UAC) yetkisiyle çalıştırılmalıdır."
        );

        let orig = win_settings::services::read_services_settings().expect("Servisler okunabilmeli");
        let orig_maps = orig
            .entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case("MapsBroker"))
            .cloned()
            .expect("MapsBroker servisi bulunmalı");

        let test_type = if orig_maps.start_type == ServiceStartType::Disabled {
            ServiceStartType::Manual
        } else {
            ServiceStartType::Disabled
        };

        let mut modified = orig.clone();
        if let Some(e) = modified
            .entries
            .iter_mut()
            .find(|e| e.name.eq_ignore_ascii_case("MapsBroker"))
        {
            e.start_type = test_type;
        }

        // 1. Değiştir
        win_settings::services::apply_services_settings(&modified)
            .expect("MapsBroker değiştirilebilmeli");

        // 2. Hem bizim okuyucudan hem resmi `sc qc` çıktısından doğrula
        let after = win_settings::services::read_services_settings().unwrap();
        let after_maps = after
            .entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case("MapsBroker"))
            .unwrap();
        assert_eq!(after_maps.start_type, test_type);

        let sc_after = Command::new("sc").args(["qc", "MapsBroker"]).output().unwrap();
        let sc_after_txt = String::from_utf8_lossy(&sc_after.stdout);
        let expected_sc_token = match test_type {
            ServiceStartType::Disabled => "DISABLED",
            ServiceStartType::Manual => "DEMAND_START",
            ServiceStartType::Automatic | ServiceStartType::AutomaticDelayed => "AUTO_START",
        };
        assert!(
            sc_after_txt.contains(expected_sc_token),
            "sc qc beklenen durumu göstermedi ({expected_sc_token}): {sc_after_txt}"
        );
        println!(
            "OK [DEĞİŞTİRİLDİ]: MapsBroker {:?} -> {:?} (sc qc: {expected_sc_token})",
            orig_maps.start_type, after_maps.start_type
        );

        // 3. Orijinal durumuna geri yükle ve doğrula
        win_settings::services::apply_services_settings(&orig)
            .expect("MapsBroker eski haline dönebilmeli");
        let restored = win_settings::services::read_services_settings().unwrap();
        let restored_maps = restored
            .entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case("MapsBroker"))
            .unwrap();
        assert_eq!(restored_maps.start_type, orig_maps.start_type);
        println!(
            "OK [GERİ YÜKLENDİ]: MapsBroker eski durumuna döndü ({:?})",
            restored_maps.start_type
        );
    }
}
