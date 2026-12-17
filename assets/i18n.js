// Runtime i18n loader — sözlük verisi `assets/i18n.json` içinden `I18N_DICT` olarak enjekte edilir.
const I18N_LANGUAGES = [
  { code: "auto", label: "Auto / Otomatik" },
  { code: "en", label: "English" },
  { code: "tr", label: "Türkçe" },
  { code: "de", label: "Deutsch" },
  { code: "fr", label: "Français" },
  { code: "es", label: "Español" },
  { code: "pt", label: "Português" },
  { code: "it", label: "Italiano" },
  { code: "nl", label: "Nederlands" },
  { code: "ru", label: "Русский" },
  { code: "uk", label: "Українська" },
  { code: "pl", label: "Polski" },
  { code: "cs", label: "Čeština" },
  { code: "ro", label: "Română" },
  { code: "hu", label: "Magyar" },
  { code: "sv", label: "Svenska" },
  { code: "da", label: "Dansk" },
  { code: "fi", label: "Suomi" },
  { code: "no", label: "Norsk" },
  { code: "el", label: "Ελληνικά" },
  { code: "ar", label: "العربية" },
  { code: "zh-cn", label: "简体中文" },
  { code: "zh-tw", label: "繁體中文" },
  { code: "ja", label: "日本語" },
  { code: "ko", label: "한국어" },
  { code: "vi", label: "Tiếng Việt" },
  { code: "th", label: "ไทย" },
];

const BACKEND_MOD_TO_KEY = {
  "Fare": "mod_mouse",
  "Klavye": "mod_keyboard",
  "Ekran": "mod_display",
  "Güç": "mod_power",
  "Gecikme": "mod_gaming_latency",
  "Görsel": "mod_visual_focus",
  "Ses": "mod_audio",
  "Ağ": "mod_network",
  "Servis": "mod_services",
  "Oyun CFG": "mod_game_configs",
  "NVIDIA": "mod_nvidia",
  "Başlangıç": "mod_startup",
};

let activeLang = "en";

function resolveLang(pref) {
  const code = (pref || "auto").toLowerCase();
  if (code !== "auto" && I18N_DICT[code]) return code;

  const sys = (navigator.language || "en").toLowerCase();
  if (I18N_DICT[sys]) return sys;
  if (sys.startsWith("zh-tw") || sys.startsWith("zh-hk") || sys.startsWith("zh-hant")) return "zh-tw";
  if (sys.startsWith("zh")) return "zh-cn";
  if (sys.startsWith("nb") || sys.startsWith("nn")) return "no";
  const base = sys.split("-")[0];
  if (I18N_DICT[base]) return base;
  return "en";
}

function setActiveLang(pref) {
  activeLang = resolveLang(pref);
  document.documentElement.lang = activeLang;
  document.documentElement.dir = activeLang === "ar" ? "rtl" : "ltr";
  applyStaticI18n();
}

function t(key, vars) {
  const dict = I18N_DICT[activeLang] || I18N_DICT.en;
  let str = dict[key] !== undefined ? dict[key] : (I18N_DICT.en[key] || key);
  if (vars) {
    Object.keys(vars).forEach(k => {
      str = str.replaceAll(`{${k}}`, String(vars[k]));
    });
  }
  return str;
}

function translateModuleName(backendLabel) {
  const key = BACKEND_MOD_TO_KEY[backendLabel];
  return key ? t(key) : backendLabel;
}

function translateDiffField(field) {
  if (activeLang === "tr") return field;
  const map = {
    "İşaretçi Hızı (1-20)": "Pointer Speed (1-20)",
    "İvme (EPP)": "Acceleration (EPP)",
    "Tekerlek Satır": "Wheel Scroll Lines",
    "Tuş Takas": "Swap Mouse Buttons",
    "Fare Eğrisi (SmoothMouse)": "Mouse Curve (SmoothMouse)",
    "Tekrar Gecikmesi": "Repeat Delay",
    "Tekrar Hızı": "Repeat Speed",
    "Yapışkan Tuşlar (StickyKeys)": "StickyKeys",
    "Filtre Tuşları (FilterKeys)": "FilterKeys",
    "Çözünürlük": "Resolution",
    "Yenileme Hızı": "Refresh Rate",
    "DPI Ölçek": "DPI Scale",
    "Aktif Güç Planı": "Active Power Plan",
    "Oyun Modu (Game Mode)": "Game Mode",
    "HAGS (GPU Zamanlama)": "HAGS (GPU Scheduling)",
    "Xbox GameDVR / Kayıt": "Xbox GameDVR / Capture",
    "Tam Ekran İyileştirme (FSO)": "Fullscreen Optimizations (FSO)",
    "Saydamlık": "Transparency",
    "Animasyonlar": "Animations",
    "Bildirimler": "Notifications",
    "USB Seçici Askıya Alma (AC)": "USB Selective Suspend (AC)",
    "İletişim Sesi Kısma": "Communications Ducking",
    "Nagle (TCPNoDelay)": "Nagle (TCPNoDelay)",
  };
  return map[field] || field;
}

function translateDiffValue(val) {
  if (activeLang === "tr") return val;
  const map = {
    "Açık": t("toggle_on"),
    "Kapalı": t("toggle_off"),
    "Varsayılan": "Default",
    "Kapalı (Off)": t("toggle_off"),
    "Açık (On)": t("toggle_on"),
    "3D Uygulama": "3D App",
    "Off (Limitsiz)": "Off (Unlimited)",
    "Devre Dışı": "Disabled",
    "Elle": "Manual",
    "Otomatik": "Automatic",
    "Otomatik (Gecikmeli)": "Automatic (Delayed)",
    "Aynı": t("hub_same"),
    "Farklı": "Changed",
  };
  if (map[val]) return map[val];
  return val.replace("(Varsayılan)", "(Default)");
}

function applyStaticI18n() {
  document.querySelectorAll("[data-i18n]").forEach(el => {
    el.textContent = t(el.dataset.i18n);
  });
  document.querySelectorAll("[data-i18n-placeholder]").forEach(el => {
    el.placeholder = t(el.dataset.i18nPlaceholder);
  });
  document.querySelectorAll("[data-i18n-title]").forEach(el => {
    el.title = t(el.dataset.i18nTitle);
  });
}
