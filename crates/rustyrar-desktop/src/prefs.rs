use crate::theme::{DensityMode, ThemeId};
use rustyrar_core::{ArchiveFormat, CompressionLevel, CompressionMethodChoice};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionMode {
    #[default]
    Auto,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionPreset {
    Auto,
    Fast,
    Balanced,
    Maximum,
    Ultra,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CompressionPrefs {
    pub mode: CompressionMode,
    pub format: ArchiveFormat,
    pub method: CompressionMethodChoice,
    pub level: CompressionLevel,
    pub solid: bool,
    pub threads: usize,
}

impl Default for CompressionPrefs {
    fn default() -> Self {
        Self {
            mode: CompressionMode::Auto,
            format: ArchiveFormat::Zip,
            method: CompressionMethodChoice::Auto,
            level: CompressionLevel::Normal,
            solid: false,
            threads: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ResolvedCompression {
    pub format: ArchiveFormat,
    pub method: CompressionMethodChoice,
    pub level: CompressionLevel,
    pub solid: bool,
    pub threads: usize,
}

impl CompressionPrefs {
    pub fn resolve_effective(&self) -> ResolvedCompression {
        if self.mode == CompressionMode::Auto {
            return ResolvedCompression {
                format: ArchiveFormat::Zip,
                method: CompressionMethodChoice::Auto,
                level: CompressionLevel::Normal,
                solid: false,
                threads: 0,
            };
        }
        let allowed = methods_for_format(self.format);
        let method = if allowed.contains(&self.method) {
            self.method
        } else {
            allowed[0]
        };
        ResolvedCompression {
            format: self.format,
            method,
            level: self.level,
            solid: self.format == ArchiveFormat::SevenZ && self.solid,
            threads: self.threads.min(64),
        }
    }
}

pub fn preset_config(preset: CompressionPreset) -> ResolvedCompression {
    match preset {
        CompressionPreset::Auto => ResolvedCompression {
            format: ArchiveFormat::Zip,
            method: CompressionMethodChoice::Auto,
            level: CompressionLevel::Normal,
            solid: false,
            threads: 0,
        },
        CompressionPreset::Fast => ResolvedCompression {
            format: ArchiveFormat::Zip,
            method: CompressionMethodChoice::Zstd,
            level: CompressionLevel::Fast,
            solid: false,
            threads: 0,
        },
        CompressionPreset::Balanced => ResolvedCompression {
            format: ArchiveFormat::Zip,
            method: CompressionMethodChoice::Zstd,
            level: CompressionLevel::Normal,
            solid: false,
            threads: 0,
        },
        CompressionPreset::Maximum => ResolvedCompression {
            format: ArchiveFormat::SevenZ,
            method: CompressionMethodChoice::Lzma2,
            level: CompressionLevel::Maximum,
            solid: true,
            threads: 0,
        },
        CompressionPreset::Ultra => ResolvedCompression {
            format: ArchiveFormat::SevenZ,
            method: CompressionMethodChoice::Lzma2,
            level: CompressionLevel::Ultra,
            solid: true,
            threads: 0,
        },
    }
}

pub fn methods_for_format(format: ArchiveFormat) -> &'static [CompressionMethodChoice] {
    match format {
        ArchiveFormat::Zip => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Deflate,
            CompressionMethodChoice::Zstd,
            CompressionMethodChoice::Bzip2,
            CompressionMethodChoice::Store,
        ],
        ArchiveFormat::SevenZ => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Lzma2,
            CompressionMethodChoice::Lzma,
        ],
        ArchiveFormat::TarGz | ArchiveFormat::Gz => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Deflate,
        ],
        ArchiveFormat::TarBz2 | ArchiveFormat::Bz2 => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Bzip2,
        ],
        ArchiveFormat::TarXz | ArchiveFormat::Xz => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Lzma2,
        ],
        ArchiveFormat::TarZst | ArchiveFormat::Zst => &[
            CompressionMethodChoice::Auto,
            CompressionMethodChoice::Zstd,
        ],
        ArchiveFormat::Tar => &[CompressionMethodChoice::Store],
        _ => &[CompressionMethodChoice::Auto],
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppPrefs {
    pub theme: ThemeId,
    pub density: DensityMode,
    pub language: String,
    pub recent_archives: Vec<String>,
    pub compression: CompressionPrefs,
    pub sidebar_width: f32,
    pub preview_width: f32,
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            theme: ThemeId::Rust,
            density: DensityMode::Standard,
            language: "auto".to_owned(),
            recent_archives: Vec::new(),
            compression: CompressionPrefs::default(),
            sidebar_width: 215.0,
            preview_width: 340.0,
        }
    }
}

fn prefs_path() -> PathBuf {
    let base = dirs::config_local_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("RustRAR").join("settings.json")
}

impl AppPrefs {
    pub fn load() -> Self {
        let p = prefs_path();
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(mut parsed) = serde_json::from_str::<Self>(&raw) {
                parsed.sidebar_width = parsed.sidebar_width.clamp(150.0, 380.0);
                parsed.preview_width = parsed.preview_width.clamp(220.0, 620.0);
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let p = prefs_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&p, json);
        }
    }

    pub fn record_recent(&mut self, path: &str) {
        self.recent_archives.retain(|p| p != path);
        self.recent_archives.insert(0, path.to_owned());
        self.recent_archives.truncate(12);
        self.save();
    }

    pub fn remove_recent(&mut self, path: &str) {
        self.recent_archives.retain(|p| p != path);
        self.save();
    }

    pub fn clear_recents(&mut self) {
        self.recent_archives.clear();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{match_locale_tag, I18n, LANGUAGES};
    use crate::theme::THEMES;

    #[test]
    fn default_theme_is_rust_and_all_11_themes_exist() {
        assert_eq!(AppPrefs::default().theme, ThemeId::Rust);
        assert_eq!(THEMES.len(), 11);
        assert!(THEMES[0].is_featured);
        assert_eq!(THEMES[0].id, ThemeId::Rust);
    }

    #[test]
    fn embedded_locales_cover_31_languages_and_turkish_utf8() {
        assert_eq!(LANGUAGES.len(), 31);
        let tr = I18n::new("tr");
        assert_eq!(tr.active, "tr");
        assert_eq!(tr.t("smartExtract"), "Akıllı çıkar");
        assert_eq!(tr.t("levelUltra"), "Ultra (en küçük boyut)");
        assert_eq!(tr.t("clearAll"), "Tümünü temizle");
        assert_eq!(match_locale_tag("tr-TR"), Some("tr"));
        assert_eq!(match_locale_tag("zh-Hant-TW"), Some("zh-TW"));
        assert_eq!(match_locale_tag("nb-NO"), Some("no"));
    }

    #[test]
    fn compression_auto_and_custom_ultra_solid_resolve_cleanly() {
        let auto_p = CompressionPrefs::default();
        let eff_auto = auto_p.resolve_effective();
        assert_eq!(eff_auto.format, ArchiveFormat::Zip);
        assert_eq!(eff_auto.level, CompressionLevel::Normal);
        assert!(!eff_auto.solid);

        let custom_p = CompressionPrefs {
            mode: CompressionMode::Custom,
            format: ArchiveFormat::SevenZ,
            method: CompressionMethodChoice::Lzma2,
            level: CompressionLevel::Ultra,
            solid: true,
            threads: 999,
        };
        let eff = custom_p.resolve_effective();
        assert_eq!(eff.format, ArchiveFormat::SevenZ);
        assert_eq!(eff.method, CompressionMethodChoice::Lzma2);
        assert_eq!(eff.level, CompressionLevel::Ultra);
        assert!(eff.solid);
        assert_eq!(eff.threads, 64);
    }
}
