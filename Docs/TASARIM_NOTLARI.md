# Tasarım Notları — Muscle Memory (E-Spor Kas Hafızası Yedekleme Aracı)

## 1. Amaç
E-spor oyuncuları ve rekabetçi oyuncular için **kas hafızasını** ve gecikme tutarlılığını etkileyen tüm sistem, servis, NVIDIA ve oyun ayarlarını GitHub mantığıyla (çoklu profil, canlı diff, seçmeli uygulama, otomatik rollback) yedekleyen ve farklı bilgisayarlarda / format sonrası tek tıkla geri yükleyen hafif, **açık kaynak** masaüstü aracı.

## 2. Temel Kararlar
- **Dil:** Rust
- **Arayüz:** Saf Rust `tao` + `wry` (Windows yerleşik WebView2) + gömülü monokrom HTML/CSS + `bg_linden.png` (`include_bytes!`, tek `.exe`, Node.js/npm gerektirmez, sabit `900×560`, TARS Monochrome stili, 3×3 dinamik profil gridi max 9 profil).
- **Dağıtım:** GitHub'da açık kaynak (`https://github.com/Tarkys666/muscle-memory`)
- **Depolama:**
  1. **Yerel Vault / USB:** Çevrimdışı çalışma, yerel profil, `history/` sürüm kaydı ve otomatik `pre-apply` rollback.
  2. **GitHub Repo Sync (Private / Public):** Kullanıcının kendi GitHub hesabında özel veya herkese açık repo üzerinden tek tıkla Push / Pull ve tek tıkla Private ↔ Public geçişi.
  3. **Girişsiz Public Profil Çekme:** Başka oyuncuların public depolarından giriş yapmadan profil çekme.

## 3. GitHub Auth ve Tek Tıkla Sync Mimarisi
- **Kimlik Doğrulama:** **GitHub OAuth Device Flow** (Varsayılan Public Client ID: `Ov23linR9Tl3tAlwTe4P`) + opsiyonel Personal Access Token girişi.
- **Token Saklama:** Windows Credential Manager (`keyring`).
- **Veri Aktarımı:** Doğrudan GitHub REST API (`reqwest`, `git` kurulumu gerektirmez).
  - **Otomatik Sync:** GitHub bağlıysa yeni profil oluşturulduğunda/güncellendiğinde doğrudan GitHub'a otomatik Push edilir; uygulama açıldığında ve GitHub'a ilk bağlanıldığında hesaptaki mevcut profiller otomatik Pull edilir.
- **Gizlilik Koruması:** Export dosyalarında PC adı, Windows kullanıcı adı veya kişisel dosya yolları tutulmaz (oyun yolları `%STEAM_USERDATA%` gibi soyutlanır).

## 4. Kapsam ve Geliştirme Fazları

### Faz 1 — Genişletilmiş Windows Ayarları (Gecikme, Görsel, Ses, Ağ, Donanım Etiketi)
- **Fare & Klavye (Mevcut):** Hız (1–20 / 6/11), EPP/ivme, eğriler, tekerlek, tuş takas, tekrar gecikme/hız, yapışkan/filtre tuşları.
- **Ekran & Güç (Mevcut):** Çözünürlük, Hz, DPI ölçekleme, aktif güç planı, Oyun Modu, HAGS.
- **Gecikme & Oyun (Input Lag):** Xbox Game Bar & Arka Plan Kaydı (GameDVR), Tam Ekran İyileştirmeleri (FSO), MPO (Multi-Plane Overlay), `MouseDataQueueSize` / `KeyboardDataQueueSize`.
- **Görsel & Odak:** Windows animasyonları/şeffaflık, Bildirimler & Odak Yardımı, Gece Işığı (kapalı), USB seçici askıya alma.
- **Ses (Audio):** İletişim sesi kısma (`Do Nothing` / `%0` ducking).
- **Ağ (Network):** `NetworkThrottlingIndex`, Nagle (`TcpAckFrequency` / `TCPNoDelay`).
- **Donanım Etiketi (Hardware Note):** Profilde DPI / Polling Rate / Monitör Hz hatırlatma etiketi.
- **Yönetici İzni Desteği:** HKLM ve servis yazma işlemleri için tek tıkla "Yönetici olarak yeniden başlat" yardımcısı.

### Faz 2 — Windows Servisleri (Güvenli Allowlist + Rollback)
- Yalnızca e-sporcuların güvenli şekilde yönettiği bilinen servisler (Başlangıç türü: Otomatik / Manuel / Devre Dışı):
  - `SysMain`, `DiagTrack`, `WSearch`, `Spooler`, `XboxGipSvc`, `XblAuthManager`, `XblGameSave`, `WerSvc`, `MapsBroker`, `bthserv`.
- Her değişiklik öncesi mevcut servis durumları otomatik rollback yedeğine alınır.

### Faz 3 — Oyun CFG'leri (Otomatik Tespit + Özel Oyun)
- Hazır şablonlar: CS2, Rust, Valorant, Apex Legends, Escape from Tarkov.
- Özel oyun/dosya ekleme desteği.
- Kişisel yol/SteamID soyutlama (`%STEAM_USERDATA%`, `%LOCALAPPDATA%` vb.).

### Faz 4 — NVIDIA Ayarları (Doğrudan `nvapi64.dll` / NVAPI DRS)
- Dış SDK indirmeden sistemdeki `nvapi64.dll` (`nvapi_QueryInterface`) dinamik yüklenir; NVIDIA olmayan PC'de zarifçe pasif kalır.
- Global + oyun bazlı DRS profilleri: Low Latency Mode (Reflex / Ultra), Power Management Mode, V-Sync / G-Sync, Max Frame Rate, Texture Filtering Quality, Threaded Optimization, Digital Vibrance.

### Faz 5 — Başlangıç Uygulamaları (Startup) & Modern UI Tasarımı
- Başlangıç uygulamaları açık/kapalı profili.
- Tüm modüller tamamlandıktan sonra `egui` yerine saf Rust `tao` + `wry` (WebView2) ile TARS-Setup monokrom stilinde (`#111111`/`#EEEEEE`, `900×560` sabit çerçevesiz Win11 yuvarlatılmış pencere, `bg_linden.png`) arayüze geçildi.
- **Çoklu Steam Hesabı (`loginusers.vdf`):** `Steam/config/loginusers.vdf` okunarak hesaplar gerçek `PersonaName` adlarıyla listelenir. Varsayılan `MostRecent = 1` (aktif hesap) kullanılır; Ayarlar penceresinden belirli bir Steam hesabı seçilebilir veya "Tüm Steam hesaplarına yaz" (main + smurf) açılabilir. SteamID bilgisi yalnızca yerel `config.json` içinde tutulur, profil JSON'larında `%STEAM_USERDATA%` soyut olarak kalır.
- **MVVM Katman Ayrımı:**
  - **Model:** `src/models.rs`, `src/vault.rs`, `src/github.rs`, `src/win_settings/*` (UI'dan tamamen bağımsız).
  - **ViewModel:** `src/viewmodel.rs` (`AppViewModel`, `UiStateDto`, `IpcCmd`, `UiEffect` — WebView/Window bağımlılığı içermez).
  - **View Host & View:** `src/ui.rs` (yalnızca `tao`/`wry` pencere + IPC köprüsü) ve `assets/index.html`, `assets/styles.css`, `assets/app.js`.
