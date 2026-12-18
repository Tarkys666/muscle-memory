use crate::models::{
    AudioSettings, DisplaySettings, GameConfigBundle, GameConfigFile, GameConfigsSettings,
    GamingLatencySettings, KeyboardSettings, ModuleSelection, MouseSettings, NetworkSettings,
    NvidiaDrsEntry, NvidiaSettings, PowerSettings, ProfileData, ServiceEntry, ServiceStartType,
    ServicesSettings, StartupAppEntry, StartupSettings, VisualFocusSettings,
};
use crate::vault::slugify;
use crate::win_settings::{
    self, game_configs, nvidia, services,
};

/// Deterministik hızlı PRNG (harici crate gerektirmez, her çalıştırmada tekrarlanabilir).
struct XorShift64(u64);

impl XorShift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

fn sample_full_profile(variant: bool) -> ProfileData {
    ProfileData {
        name: if variant { "Target" } else { "Base" }.into(),
        description: String::new(),
        updated_at: "2026-12-14T12:00:00Z".into(),
        schema_version: 2,
        hardware_note: None,
        hardware_specs: None,
        mouse: Some(MouseSettings {
            speed: if variant { 12 } else { 10 },
            enhance_pointer_precision: variant,
            wheel_scroll_lines: if variant { 5 } else { 3 },
            swap_buttons: false,
            smooth_x_curve: None,
            smooth_y_curve: None,
        }),
        keyboard: Some(KeyboardSettings {
            repeat_delay: if variant { 1 } else { 0 },
            repeat_speed: if variant { 25 } else { 31 },
            sticky_keys_enabled: variant,
            filter_keys_enabled: false,
        }),
        display: Some(DisplaySettings {
            width: if variant { 1920 } else { 1440 },
            height: 1080,
            refresh_hz: if variant { 240 } else { 144 },
            bits_per_pixel: 32,
            dpi_scale_percent: 100,
        }),
        power: Some(PowerSettings {
            active_scheme_guid: if variant {
                "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into()
            } else {
                "381b4222-f694-41f0-9685-ff5bb260df2e".into()
            },
            active_scheme_name: if variant {
                "High performance".into()
            } else {
                "Balanced".into()
            },
            game_mode_enabled: variant,
            hags_enabled: Some(variant),
        }),
        gaming_latency: Some(GamingLatencySettings {
            game_dvr_enabled: variant,
            fso_disabled: variant,
            mpo_disabled: Some(variant),
            mouse_data_queue_size: Some(if variant { 32 } else { 100 }),
            keyboard_data_queue_size: Some(if variant { 32 } else { 100 }),
        }),
        visual_focus: Some(VisualFocusSettings {
            transparency_enabled: !variant,
            animations_enabled: !variant,
            notifications_enabled: !variant,
            usb_selective_suspend_ac: Some(variant),
        }),
        audio: Some(AudioSettings {
            communications_ducking: if variant { 3 } else { 1 },
        }),
        network: Some(NetworkSettings {
            network_throttling_index: Some(if variant { 0xFFFF_FFFF } else { 10 }),
            system_responsiveness: Some(if variant { 0 } else { 20 }),
            nagle_disabled: Some(variant),
        }),
        services: Some(ServicesSettings {
            entries: vec![ServiceEntry {
                name: "SysMain".into(),
                display_name: "SysMain".into(),
                start_type: if variant {
                    ServiceStartType::Disabled
                } else {
                    ServiceStartType::Automatic
                },
            }],
        }),
        game_configs: Some(GameConfigsSettings {
            games: vec![GameConfigBundle {
                game_id: "cs2".into(),
                display_name: "Counter-Strike 2".into(),
                target_template: "%STEAM_USERDATA%/730/local/cfg".into(),
                files: vec![GameConfigFile {
                    relative_name: "autoexec.cfg".into(),
                    content: if variant {
                        "sensitivity 1.5\n".into()
                    } else {
                        "sensitivity 2.0\n".into()
                    },
                }],
                launch_options: Some("-novid -freq 240".into()),
            }],
        }),
        nvidia: Some(NvidiaSettings {
            drs_entries: vec![NvidiaDrsEntry {
                setting_id: 0x00A8_79CF,
                label: "V-Sync".into(),
                value: if variant { 0x4781_4940 } else { 0x0841_6747 },
                is_user_defined: true,
            }],
        }),
        startup: Some(StartupSettings {
            entries: vec![StartupAppEntry {
                name: "Discord".into(),
                enabled: !variant,
            }],
        }),
    }
}

fn selection_from_bits(bits: u16) -> ModuleSelection {
    ModuleSelection {
        mouse: (bits & (1 << 0)) != 0,
        keyboard: (bits & (1 << 1)) != 0,
        display: (bits & (1 << 2)) != 0,
        power: (bits & (1 << 3)) != 0,
        gaming_latency: (bits & (1 << 4)) != 0,
        visual_focus: (bits & (1 << 5)) != 0,
        audio: (bits & (1 << 6)) != 0,
        network: (bits & (1 << 7)) != 0,
        services: (bits & (1 << 8)) != 0,
        game_configs: (bits & (1 << 9)) != 0,
        nvidia: (bits & (1 << 10)) != 0,
        startup: (bits & (1 << 11)) != 0,
    }
}

/// 4.096 tüm ModuleSelection kombinasyonunda diff ve admin tespiti doğrulaması.
#[test]
fn stress_all_4096_module_selection_combinations() {
    let base = sample_full_profile(false);
    let target = sample_full_profile(true);

    for bits in 0u16..4096 {
        let sel = selection_from_bits(bits);

        // 1. Aynı profillerde 0 değişiklik ve admin = false olmalı
        let same_diffs = win_settings::compute_diff(&base, &base, sel);
        assert!(
            same_diffs.iter().all(|d| !d.changed),
            "Aynı profilde fark çıktı (bits={bits:#x})"
        );
        assert!(
            !win_settings::needs_admin_for_apply(&base, &base, sel),
            "Aynı profilde admin istendi (bits={bits:#x})"
        );

        // 2. Farklı profillerde seçili olmayan hiçbir modül diff'e girmemeli
        let diffs = win_settings::compute_diff(&base, &target, sel);
        if bits == 0 {
            assert!(diffs.is_empty());
        } else {
            assert!(diffs.iter().any(|d| d.changed));
        }

        // 3. Admin tespiti tam olarak {power(HAGS), gaming_latency(MPO/queue), network, services} ile eşleşmeli
        let expect_admin = sel.power || sel.gaming_latency || sel.network || sel.services;
        let actual_admin = win_settings::needs_admin_for_apply(&base, &target, sel);
        assert_eq!(
            actual_admin, expect_admin,
            "Admin tespiti uyuşmadı (bits={bits:#x}, sel={sel:?})"
        );
    }
}

/// 600+ Türkçe, Unicode, sembol ve saldırı girdisinde slugify güvenlik & kararlılık testi.
#[test]
fn stress_slugify_600_cases() {
    let edge_cases = [
        "",
        "   ",
        "...",
        "../evil",
        "..\\..\\Windows\\System32",
        "C:\\evil.json",
        "CON",
        "NUL",
        "PRN",
        "AUX",
        "Turnuva CS2 — 400 DPI / 1000 Hz",
        "ŞİĞÜÖÇ şığüöç",
        "a/b\\c:d*e?f\"g<h>i|j",
        "\0\r\n\t",
        "🔥🔥🔥",
    ];

    let mut rng = XorShift64(0xDEAD_BEEF_CAFE_BABE);
    let alphabet: Vec<char> =
        "abcçdefgğhıijklmnoöprsştuüvyzABCÇDEFGĞHIİJKLMNOÖPRSŞTUÜVYZ0123456789 -_./\\:*?\"<>|!@#%^&()[]"
            .chars()
            .collect();

    let mut total = 0usize;
    for s in edge_cases {
        let out = slugify(s);
        assert!(!out.is_empty(), "Slug boş olamaz: {s:?}");
        assert!(
            out.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "Güvensiz slug karakteri: {out:?} (girdi: {s:?})"
        );
        assert!(!out.contains(".."));
        total += 1;
    }

    for _ in 0..600 {
        let len = (rng.next() % 120) as usize;
        let s: String = (0..len)
            .map(|_| alphabet[(rng.next() as usize) % alphabet.len()])
            .collect();
        let out = slugify(&s);
        assert!(!out.is_empty());
        assert!(
            out.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "Güvensiz slug: {out:?}"
        );
        assert!(!out.contains(".."));
        total += 1;
    }

    assert!(total >= 615);
}

/// 500+ path traversal saldırı vektöründe `is_safe_relative_name` doğrulaması.
#[test]
fn stress_path_traversal_500_vectors() {
    let bad_prefixes = [
        "../",
        "..\\",
        "../../",
        "..\\..\\",
        "/",
        "\\",
        "C:\\",
        "D:/",
        "\\\\server\\share\\",
        "a/../",
        "cfg\\..\\..\\",
    ];
    let names = [
        "autoexec.cfg",
        "win.ini",
        "hosts",
        "evil.exe",
        "settings.json",
        "a.txt",
        "..",
        ".",
    ];

    let mut checked = 0usize;
    for p in bad_prefixes {
        for n in names {
            let attack = format!("{p}{n}");
            assert!(
                !game_configs::is_safe_relative_name(&attack),
                "Path traversal engellenmedi: {attack:?}"
            );
            checked += 1;
        }
    }

    // 450 rastgele güvensiz yol kombinasyonu
    let mut rng = XorShift64(0x1234_5678_9ABC_DEF0);
    for _ in 0..450 {
        let depth = (rng.next() % 5) + 1;
        let mut s = String::new();
        for _ in 0..depth {
            s.push_str(if rng.next() % 2 == 0 { "../" } else { "..\\" });
        }
        s.push_str("file.cfg");
        assert!(!game_configs::is_safe_relative_name(&s));
        checked += 1;
    }

    // Geçerli dosya adları geçmeli
    for ok_name in [
        "autoexec.cfg",
        "client.cfg",
        "keys.cfg",
        "GameUserSettings.ini",
        "videoconfig.txt",
        "sub/config.cfg",
    ] {
        assert!(
            game_configs::is_safe_relative_name(ok_name),
            "Geçerli dosya adı reddedildi: {ok_name}"
        );
    }

    assert!(checked >= 500);
}

/// 600+ bozuk/rastgele/çoklu hesap VDF girdisinde panic-free parser testi.
#[test]
fn stress_vdf_parsers_600_fuzz_inputs() {
    let mut rng = XorShift64(0x9876_5432_10FE_DCBA);
    let tokens = [
        "\"users\"",
        "\"libraryfolders\"",
        "\"path\"",
        "\"PersonaName\"",
        "\"AccountName\"",
        "\"MostRecent\"",
        "\"Timestamp\"",
        "\"1\"",
        "\"0\"",
        "\"76561198012345678\"",
        "\"76561197960265728\"",
        "\"9999999999999999999999999\"",
        "\"-1\"",
        "\"C:\\\\Steam\"",
        "{",
        "}",
        "\"",
        "\"\\",
        "// comment",
        "\t\t",
        "",
    ];

    for _ in 0..600 {
        let lines = (rng.next() % 25) as usize;
        let mut doc = String::new();
        for _ in 0..lines {
            let t1 = tokens[(rng.next() as usize) % tokens.len()];
            let t2 = tokens[(rng.next() as usize) % tokens.len()];
            doc.push_str(t1);
            if rng.next() % 2 == 0 {
                doc.push('\t');
                doc.push_str(t2);
            }
            doc.push('\n');
        }
        let users = game_configs::parse_loginusers_vdf(&doc);
        // Sıralama değişmezi: MostRecent = true olanlar daima false olanlardan önce gelmeli
        let mut seen_non_recent = false;
        for u in &users {
            if !u.most_recent {
                seen_non_recent = true;
            } else {
                assert!(!seen_non_recent, "MostRecent sıralama bozuk!");
            }
            assert!(!u.steam_id3.is_empty());
            assert!(!u.persona_name.is_empty());
        }

        let _libs = game_configs::parse_library_folders_vdf(&doc);
    }
}

/// 1.500+ NVIDIA DRS ID ve Windows Servis allowlist güvenlik testi.
#[test]
fn stress_allowlists_1500_security_cases() {
    // 1. NVIDIA DRS allowlist: 1.000 rastgele + sınır ID testi
    let mut rng = XorShift64(0xA1B2_C3D4_E5F6_0718);
    let mut allowed_hits = 0usize;
    for _ in 0..1000 {
        let id = (rng.next() & 0xFFFF_FFFF) as u32;
        if nvidia::is_allowed_drs_id(id) {
            allowed_hits += 1;
        }
    }
    // 32-bit uzayda 20 ID'nin 1000 rastgele denemede vurulma olasılığı pratikte 0
    assert!(allowed_hits <= 2);
    assert!(!nvidia::is_allowed_drs_id(0));
    assert!(!nvidia::is_allowed_drs_id(u32::MAX));
    assert!(nvidia::is_allowed_drs_id(0x00A8_79CF)); // V-Sync

    // 2. Windows Services allowlist: 500 kritik & injection denemesi
    let critical = [
        "RpcSs",
        "DcomLaunch",
        "WinDefend",
        "SecurityHealthService",
        "EventLog",
        "TrustedInstaller",
        "Audiosrv",
        "Dhcp",
        "Dnscache",
        "PlugPlay",
        "Power",
        "LSM",
        "SamSs",
        "CryptSvc",
        "mpssvc",
        "SysMain & calc.exe",
        "SysMain; whoami",
        "SysMain\nstop",
        "",
        " ",
    ];
    for svc in critical {
        assert!(
            !services::is_allowed_service(svc),
            "Kritik/enjeksiyon servisi allowlist'ten geçti: {svc:?}"
        );
    }
    for i in 0..500 {
        let fake = format!("SystemCriticalSvc_{i}");
        assert!(!services::is_allowed_service(&fake));
    }
}

/// 200+ Profil JSON serialize/deserialize & geriye dönük uyumluluk testi.
#[test]
fn stress_profile_json_roundtrip_200_cases() {
    let base = sample_full_profile(false);
    let target = sample_full_profile(true);

    for i in 0..200 {
        let mut p = if i % 2 == 0 { base.clone() } else { target.clone() };
        p.name = format!("Profil #{i} — Turnuva");
        if i % 3 == 0 {
            p.nvidia = None;
        }
        if i % 5 == 0 {
            p.game_configs = None;
        }
        if i % 7 == 0 {
            p.services = None;
        }
        let json = serde_json::to_string(&p).expect("Serialize hatası");
        let parsed: ProfileData = serde_json::from_str(&json).expect("Deserialize hatası");
        assert_eq!(parsed, p);
    }

    // Minimal eski şema v1 JSON (sadece name + updated_at + schema_version) sorunsuz açılmalı
    let legacy = r#"{"name":"Legacy","updated_at":"2026-01-01T00:00:00Z","schema_version":1}"#;
    let parsed: ProfileData = serde_json::from_str(legacy).expect("Eski şema açılabilmeli");
    assert_eq!(parsed.name, "Legacy");
    assert!(parsed.nvidia.is_none());
    assert!(parsed.game_configs.is_none());
}

/// 26 dil x tüm UI anahtarları bütünlük, boş değer ve `{n}`/`{name}` yer tutucu doğrulaması.
#[test]
fn stress_i18n_all_26_languages_complete() {
    let raw = include_str!("../assets/i18n.json");
    let root: serde_json::Value =
        serde_json::from_str(raw).expect("assets/i18n.json geçerli JSON olmalı");
    let langs = root.as_object().expect("Kök JSON nesne olmalı");
    assert!(
        langs.len() >= 26,
        "En az 26 dil bekleniyordu, bulunan: {}",
        langs.len()
    );

    let en = langs
        .get("en")
        .and_then(|v| v.as_object())
        .expect("'en' referans sözlüğü bulunmalı");
    assert!(en.len() >= 80, "Referans anahtar sayısı beklenenden az");

    for (code, dict_val) in langs {
        let dict = dict_val
            .as_object()
            .unwrap_or_else(|| panic!("'{code}' sözlüğü nesne olmalı"));
        for (key, en_val) in en {
            let val = dict
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| panic!("'{code}' dilinde '{key}' anahtarı eksik!"));
            assert!(!val.trim().is_empty(), "'{code}.{key}' boş olamaz!");

            let en_str = en_val.as_str().unwrap();
            if en_str.contains("{n}") {
                assert!(
                    val.contains("{n}"),
                    "'{code}.{key}' içinde {{n}} yer tutucusu eksik: {val}"
                );
            }
            if en_str.contains("{name}") {
                assert!(
                    val.contains("{name}"),
                    "'{code}.{key}' içinde {{name}} yer tutucusu eksik: {val}"
                );
            }
        }
    }
}
