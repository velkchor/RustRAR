use egui::{Color32, CornerRadius, Stroke, Style, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeId {
    #[default]
    Rust,
    Obsidian,
    Porcelain,
    Nord,
    Tokyo,
    Catppuccin,
    Gruvbox,
    Dracula,
    Emerald,
    Solarized,
    Rosepine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DensityMode {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl DensityMode {
    pub fn row_height(self) -> f32 {
        match self {
            Self::Compact => 22.0,
            Self::Standard => 26.0,
            Self::Comfortable => 32.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub id: ThemeId,
    pub name: &'static str,
    pub is_light: bool,
    pub is_featured: bool,
    pub frame: Color32,
    pub rail: Color32,
    pub paper: Color32,
    pub surface: Color32,
    pub overlay: Color32,
    pub field_bg: Color32,
    pub row_alt: Color32,
    pub hover: Color32,
    pub selected: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_subtle: Color32,
    pub signal: Color32,
    pub signal_hover: Color32,
    pub on_signal: Color32,
    pub synced: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(r, g, b, a)
}

pub const THEMES: &[ThemePalette] = &[
    // 1. SPECIAL RUST THEME (DEFAULT)
    ThemePalette {
        id: ThemeId::Rust,
        name: "Rust Forge",
        is_light: false,
        is_featured: true,
        frame: rgb(16, 12, 10),
        rail: rgb(22, 16, 13),
        paper: rgb(26, 19, 16),
        surface: rgb(33, 24, 20),
        overlay: rgb(39, 29, 24),
        field_bg: rgb(19, 14, 12),
        row_alt: rgb(30, 22, 18),
        hover: rgb(47, 34, 27),
        selected: rgb(74, 41, 22),
        line: rgb(62, 45, 36),
        line_strong: rgb(92, 65, 50),
        text: rgb(247, 239, 232),
        text_muted: rgb(184, 163, 150),
        text_subtle: rgb(134, 113, 100),
        signal: rgb(249, 115, 22),
        signal_hover: rgb(251, 146, 60),
        on_signal: rgb(24, 10, 2),
        synced: rgb(74, 222, 128),
        warn: rgb(251, 191, 36),
        danger: rgb(248, 113, 113),
    },
    // 2. OBSIDIAN
    ThemePalette {
        id: ThemeId::Obsidian,
        name: "Obsidian",
        is_light: false,
        is_featured: false,
        frame: rgb(11, 15, 22),
        rail: rgb(15, 20, 29),
        paper: rgb(19, 24, 34),
        surface: rgb(25, 32, 45),
        overlay: rgb(30, 38, 54),
        field_bg: rgb(14, 19, 28),
        row_alt: rgb(22, 28, 40),
        hover: rgb(34, 44, 62),
        selected: rgb(19, 64, 78),
        line: rgb(42, 52, 70),
        line_strong: rgb(64, 79, 104),
        text: rgb(241, 245, 249),
        text_muted: rgb(148, 163, 184),
        text_subtle: rgb(100, 116, 139),
        signal: rgb(34, 211, 238),
        signal_hover: rgb(103, 232, 249),
        on_signal: rgb(4, 32, 41),
        synced: rgb(74, 222, 128),
        warn: rgb(251, 191, 36),
        danger: rgb(248, 113, 113),
    },
    // 3. PORCELAIN LIGHT
    ThemePalette {
        id: ThemeId::Porcelain,
        name: "Porcelain Light",
        is_light: true,
        is_featured: false,
        frame: rgb(235, 239, 245),
        rail: rgb(243, 246, 250),
        paper: rgb(255, 255, 255),
        surface: rgb(247, 249, 252),
        overlay: rgb(255, 255, 255),
        field_bg: rgb(255, 255, 255),
        row_alt: rgb(248, 250, 252),
        hover: rgb(233, 239, 247),
        selected: rgb(219, 234, 254),
        line: rgb(216, 222, 232),
        line_strong: rgb(184, 194, 208),
        text: rgb(15, 23, 42),
        text_muted: rgb(71, 85, 105),
        text_subtle: rgb(120, 134, 154),
        signal: rgb(37, 99, 235),
        signal_hover: rgb(59, 130, 246),
        on_signal: rgb(255, 255, 255),
        synced: rgb(22, 163, 74),
        warn: rgb(217, 119, 6),
        danger: rgb(220, 38, 38),
    },
    // 4. NORD FROST
    ThemePalette {
        id: ThemeId::Nord,
        name: "Nord Frost",
        is_light: false,
        is_featured: false,
        frame: rgb(36, 41, 51),
        rail: rgb(42, 48, 60),
        paper: rgb(46, 52, 64),
        surface: rgb(54, 61, 75),
        overlay: rgb(59, 66, 82),
        field_bg: rgb(39, 45, 56),
        row_alt: rgb(50, 56, 69),
        hover: rgb(65, 74, 92),
        selected: rgb(64, 91, 107),
        line: rgb(67, 76, 94),
        line_strong: rgb(88, 99, 122),
        text: rgb(236, 239, 244),
        text_muted: rgb(184, 194, 210),
        text_subtle: rgb(135, 147, 168),
        signal: rgb(136, 192, 208),
        signal_hover: rgb(158, 211, 224),
        on_signal: rgb(30, 36, 44),
        synced: rgb(163, 190, 140),
        warn: rgb(235, 203, 139),
        danger: rgb(191, 97, 106),
    },
    // 5. TOKYO NIGHT
    ThemePalette {
        id: ThemeId::Tokyo,
        name: "Tokyo Night",
        is_light: false,
        is_featured: false,
        frame: rgb(19, 20, 31),
        rail: rgb(22, 24, 36),
        paper: rgb(26, 27, 38),
        surface: rgb(32, 34, 49),
        overlay: rgb(36, 40, 59),
        field_bg: rgb(20, 22, 33),
        row_alt: rgb(29, 31, 44),
        hover: rgb(42, 46, 68),
        selected: rgb(46, 60, 100),
        line: rgb(52, 57, 82),
        line_strong: rgb(74, 82, 116),
        text: rgb(192, 202, 245),
        text_muted: rgb(144, 155, 196),
        text_subtle: rgb(100, 110, 150),
        signal: rgb(122, 162, 247),
        signal_hover: rgb(150, 184, 255),
        on_signal: rgb(17, 22, 38),
        synced: rgb(158, 206, 106),
        warn: rgb(224, 175, 104),
        danger: rgb(247, 118, 142),
    },
    // 6. CATPPUCCIN MOCHA
    ThemePalette {
        id: ThemeId::Catppuccin,
        name: "Catppuccin Mocha",
        is_light: false,
        is_featured: false,
        frame: rgb(24, 24, 37),
        rail: rgb(28, 28, 43),
        paper: rgb(30, 30, 46),
        surface: rgb(38, 38, 56),
        overlay: rgb(44, 44, 65),
        field_bg: rgb(24, 24, 38),
        row_alt: rgb(34, 34, 52),
        hover: rgb(52, 52, 74),
        selected: rgb(72, 56, 98),
        line: rgb(62, 63, 86),
        line_strong: rgb(88, 91, 118),
        text: rgb(205, 214, 244),
        text_muted: rgb(166, 173, 200),
        text_subtle: rgb(127, 132, 156),
        signal: rgb(203, 166, 247),
        signal_hover: rgb(220, 190, 255),
        on_signal: rgb(24, 20, 36),
        synced: rgb(166, 227, 161),
        warn: rgb(249, 226, 175),
        danger: rgb(243, 139, 168),
    },
    // 7. GRUVBOX
    ThemePalette {
        id: ThemeId::Gruvbox,
        name: "Gruvbox",
        is_light: false,
        is_featured: false,
        frame: rgb(29, 32, 33),
        rail: rgb(35, 37, 38),
        paper: rgb(40, 40, 40),
        surface: rgb(50, 48, 47),
        overlay: rgb(60, 56, 54),
        field_bg: rgb(32, 32, 32),
        row_alt: rgb(45, 44, 43),
        hover: rgb(68, 63, 59),
        selected: rgb(88, 72, 42),
        line: rgb(76, 70, 64),
        line_strong: rgb(104, 96, 86),
        text: rgb(235, 219, 178),
        text_muted: rgb(189, 174, 147),
        text_subtle: rgb(146, 131, 116),
        signal: rgb(250, 189, 47),
        signal_hover: rgb(255, 206, 84),
        on_signal: rgb(34, 28, 12),
        synced: rgb(184, 187, 38),
        warn: rgb(254, 128, 25),
        danger: rgb(251, 73, 52),
    },
    // 8. DRACULA
    ThemePalette {
        id: ThemeId::Dracula,
        name: "Dracula",
        is_light: false,
        is_featured: false,
        frame: rgb(33, 34, 44),
        rail: rgb(36, 38, 49),
        paper: rgb(40, 42, 54),
        surface: rgb(48, 51, 66),
        overlay: rgb(56, 59, 76),
        field_bg: rgb(33, 35, 45),
        row_alt: rgb(44, 46, 60),
        hover: rgb(62, 66, 86),
        selected: rgb(74, 62, 108),
        line: rgb(68, 71, 90),
        line_strong: rgb(98, 102, 130),
        text: rgb(248, 248, 242),
        text_muted: rgb(189, 192, 214),
        text_subtle: rgb(134, 139, 172),
        signal: rgb(189, 147, 249),
        signal_hover: rgb(208, 175, 255),
        on_signal: rgb(28, 20, 44),
        synced: rgb(80, 250, 123),
        warn: rgb(241, 250, 140),
        danger: rgb(255, 85, 85),
    },
    // 9. EMERALD SLATE
    ThemePalette {
        id: ThemeId::Emerald,
        name: "Emerald Slate",
        is_light: false,
        is_featured: false,
        frame: rgb(9, 17, 16),
        rail: rgb(13, 22, 20),
        paper: rgb(16, 27, 25),
        surface: rgb(22, 35, 32),
        overlay: rgb(27, 43, 39),
        field_bg: rgb(12, 20, 18),
        row_alt: rgb(19, 31, 29),
        hover: rgb(30, 49, 44),
        selected: rgb(18, 72, 56),
        line: rgb(38, 59, 53),
        line_strong: rgb(56, 88, 78),
        text: rgb(236, 253, 245),
        text_muted: rgb(167, 205, 191),
        text_subtle: rgb(110, 148, 136),
        signal: rgb(16, 185, 129),
        signal_hover: rgb(52, 211, 153),
        on_signal: rgb(4, 30, 21),
        synced: rgb(74, 222, 128),
        warn: rgb(251, 191, 36),
        danger: rgb(248, 113, 113),
    },
    // 10. SOLARIZED LIGHT
    ThemePalette {
        id: ThemeId::Solarized,
        name: "Solarized Light",
        is_light: true,
        is_featured: false,
        frame: rgb(238, 232, 213),
        rail: rgb(245, 239, 220),
        paper: rgb(253, 246, 227),
        surface: rgb(246, 240, 222),
        overlay: rgb(253, 246, 227),
        field_bg: rgb(255, 250, 236),
        row_alt: rgb(248, 242, 224),
        hover: rgb(234, 227, 205),
        selected: rgb(206, 229, 226),
        line: rgb(215, 207, 184),
        line_strong: rgb(186, 178, 154),
        text: rgb(7, 54, 66),
        text_muted: rgb(88, 110, 117),
        text_subtle: rgb(131, 148, 150),
        signal: rgb(42, 161, 152),
        signal_hover: rgb(56, 182, 172),
        on_signal: rgb(255, 255, 255),
        synced: rgb(133, 153, 0),
        warn: rgb(181, 137, 0),
        danger: rgb(220, 50, 47),
    },
    // 11. ROSÉ PINE
    ThemePalette {
        id: ThemeId::Rosepine,
        name: "Rosé Pine",
        is_light: false,
        is_featured: false,
        frame: rgb(19, 17, 28),
        rail: rgb(23, 20, 34),
        paper: rgb(25, 23, 36),
        surface: rgb(33, 30, 46),
        overlay: rgb(38, 35, 58),
        field_bg: rgb(20, 18, 30),
        row_alt: rgb(29, 26, 41),
        hover: rgb(46, 42, 66),
        selected: rgb(74, 54, 68),
        line: rgb(56, 52, 78),
        line_strong: rgb(82, 76, 110),
        text: rgb(224, 222, 244),
        text_muted: rgb(155, 151, 180),
        text_subtle: rgb(110, 106, 134),
        signal: rgb(235, 188, 186),
        signal_hover: rgb(245, 206, 204),
        on_signal: rgb(31, 20, 25),
        synced: rgb(156, 207, 216),
        warn: rgb(246, 193, 119),
        danger: rgb(235, 111, 146),
    },
];

pub fn palette(id: ThemeId) -> &'static ThemePalette {
    THEMES
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&THEMES[0])
}

pub fn apply_theme(ctx: &egui::Context, id: ThemeId) {
    let p = palette(id);
    let mut visuals = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    visuals.panel_fill = p.paper;
    visuals.window_fill = p.overlay;
    visuals.faint_bg_color = p.row_alt;
    visuals.extreme_bg_color = p.field_bg;
    visuals.code_bg_color = p.field_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, p.line_strong);
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(4);
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.signal;
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.danger;
    visuals.selection.bg_fill = p.selected;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.signal);

    // Crisp native desktop widget states (4px corners, 1px borders, zero bouncy scale)
    visuals.widgets.noninteractive.bg_fill = p.surface;
    visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_muted);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);

    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.line_strong);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = p.hover;
    visuals.widgets.hovered.weak_bg_fill = p.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.signal_hover);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = p.selected;
    visuals.widgets.active.weak_bg_fill = p.selected;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.signal);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = p.hover;
    visuals.widgets.open.weak_bg_fill = p.hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.signal);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(4);

    // Subtle thin Windows 11 scrollbar feel
    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(12);
    style.spacing.menu_margin = egui::Margin::same(4);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = false;
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.35;
    // Keep cursor crisp default arrow like Win32 native controls
    let _ = rgba(0, 0, 0, 0);

    ctx.set_style(style);
}
