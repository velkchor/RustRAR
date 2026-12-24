use crate::context_menu::ContextMenuLabels;
use crate::win32;
use std::collections::HashMap;
use std::sync::OnceLock;

const LOCALES_JSON: &str = include_str!("../assets/locales.json");

#[derive(Debug, Clone, Copy)]
pub struct LanguageMeta {
    pub code: &'static str,
    pub native_name: &'static str,
    pub english_name: &'static str,
}

pub const LANGUAGES: &[LanguageMeta] = &[
    LanguageMeta { code: "en", native_name: "English", english_name: "English" },
    LanguageMeta { code: "tr", native_name: "Türkçe", english_name: "Turkish" },
    LanguageMeta { code: "az", native_name: "Azərbaycanca", english_name: "Azerbaijani" },
    LanguageMeta { code: "de", native_name: "Deutsch", english_name: "German" },
    LanguageMeta { code: "fr", native_name: "Français", english_name: "French" },
    LanguageMeta { code: "es", native_name: "Español", english_name: "Spanish" },
    LanguageMeta { code: "it", native_name: "Italiano", english_name: "Italian" },
    LanguageMeta { code: "pt", native_name: "Português", english_name: "Portuguese" },
    LanguageMeta { code: "ru", native_name: "Русский", english_name: "Russian" },
    LanguageMeta { code: "uk", native_name: "Українська", english_name: "Ukrainian" },
    LanguageMeta { code: "pl", native_name: "Polski", english_name: "Polish" },
    LanguageMeta { code: "nl", native_name: "Nederlands", english_name: "Dutch" },
    LanguageMeta { code: "sv", native_name: "Svenska", english_name: "Swedish" },
    LanguageMeta { code: "no", native_name: "Norsk", english_name: "Norwegian" },
    LanguageMeta { code: "da", native_name: "Dansk", english_name: "Danish" },
    LanguageMeta { code: "fi", native_name: "Suomi", english_name: "Finnish" },
    LanguageMeta { code: "cs", native_name: "Čeština", english_name: "Czech" },
    LanguageMeta { code: "hu", native_name: "Magyar", english_name: "Hungarian" },
    LanguageMeta { code: "ro", native_name: "Română", english_name: "Romanian" },
    LanguageMeta { code: "el", native_name: "Ελληνικά", english_name: "Greek" },
    LanguageMeta { code: "ar", native_name: "العربية", english_name: "Arabic" },
    LanguageMeta { code: "fa", native_name: "فارسی", english_name: "Persian" },
    LanguageMeta { code: "he", native_name: "עברית", english_name: "Hebrew" },
    LanguageMeta { code: "hi", native_name: "हिन्दी", english_name: "Hindi" },
    LanguageMeta { code: "id", native_name: "Bahasa Indonesia", english_name: "Indonesian" },
    LanguageMeta { code: "vi", native_name: "Tiếng Việt", english_name: "Vietnamese" },
    LanguageMeta { code: "th", native_name: "ไทย", english_name: "Thai" },
    LanguageMeta { code: "ja", native_name: "日本語", english_name: "Japanese" },
    LanguageMeta { code: "ko", native_name: "한국어", english_name: "Korean" },
    LanguageMeta { code: "zh-CN", native_name: "简体中文", english_name: "Chinese (Simplified)" },
    LanguageMeta { code: "zh-TW", native_name: "繁體中文", english_name: "Chinese (Traditional)" },
];

type AllLocales = HashMap<String, HashMap<String, String>>;

fn dicts() -> &'static AllLocales {
    static CACHE: OnceLock<AllLocales> = OnceLock::new();
    CACHE.get_or_init(|| serde_json::from_str(LOCALES_JSON).unwrap_or_default())
}

pub fn match_locale_tag(raw: &str) -> Option<&'static str> {
    let norm = raw.trim().replace('_', "-");
    if norm.is_empty() {
        return None;
    }
    let lower = norm.to_ascii_lowercase();
    if lower.starts_with("zh") {
        if lower.contains("-hant")
            || lower.contains("-tw")
            || lower.contains("-hk")
            || lower.contains("-mo")
        {
            return Some("zh-TW");
        }
        return Some("zh-CN");
    }
    let base = lower.split('-').next().unwrap_or("");
    let mapped = match base {
        "nb" | "nn" | "no" => "no",
        "iw" => "he",
        "in" => "id",
        other => other,
    };
    LANGUAGES
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(&norm) || l.code.eq_ignore_ascii_case(mapped))
        .map(|l| l.code)
}

pub fn detect_system_language() -> &'static str {
    for tag in win32::get_system_locales() {
        if let Some(code) = match_locale_tag(&tag) {
            return code;
        }
    }
    "en"
}

pub fn language_meta(code: &str) -> LanguageMeta {
    LANGUAGES
        .iter()
        .copied()
        .find(|l| l.code == code)
        .unwrap_or(LANGUAGES[0])
}

#[derive(Debug, Clone)]
pub struct I18n {
    pub setting: String,
    pub system_lang: &'static str,
    pub active: &'static str,
}

impl I18n {
    pub fn new(setting: &str) -> Self {
        let system_lang = detect_system_language();
        let active = resolve_active(setting, system_lang);
        Self {
            setting: setting.to_owned(),
            system_lang,
            active,
        }
    }

    pub fn set_setting(&mut self, setting: &str) {
        self.setting = setting.to_owned();
        self.active = resolve_active(setting, self.system_lang);
    }

    pub fn t<'a>(&self, key: &'a str) -> &'a str
    where
        'static: 'a,
    {
        let all = dicts();
        if let Some(val) = all.get(self.active).and_then(|m| m.get(key)) {
            return val.as_str();
        }
        if let Some(val) = all.get("en").and_then(|m| m.get(key)) {
            return val.as_str();
        }
        key
    }

    pub fn tf(&self, key: &str, args: &[(&str, String)]) -> String {
        let mut s = self.t(key).to_owned();
        for (k, v) in args {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }

    pub fn context_menu_labels(&self) -> ContextMenuLabels {
        ContextMenuLabels {
            open: self.t("ctxOpenWith").to_owned(),
            smart_extract: self.t("ctxSmartExtract").to_owned(),
            extract_here: self.t("ctxExtractHere").to_owned(),
            extract_folder: self.t("ctxExtractFolder").to_owned(),
            compress: self.t("ctxCompress").to_owned(),
        }
    }
}

fn resolve_active(setting: &str, system_lang: &'static str) -> &'static str {
    if setting == "auto" {
        return system_lang;
    }
    LANGUAGES
        .iter()
        .find(|l| l.code == setting)
        .map(|l| l.code)
        .unwrap_or(system_lang)
}
