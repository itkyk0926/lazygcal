use std::fmt;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::{THEME_FILE_NAME, load_yaml_file};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreset {
    #[default]
    #[serde(alias = "google-dark")]
    GoogleDark,
    #[serde(alias = "catppuccin-latte")]
    CatppuccinLatte,
    #[serde(alias = "catppuccin-frappe")]
    CatppuccinFrappe,
    #[serde(alias = "catppuccin-macchiato")]
    CatppuccinMacchiato,
    #[serde(alias = "catppuccin-mocha")]
    CatppuccinMocha,
    #[serde(alias = "tokyo-night")]
    TokyoNight,
    Dracula,
    Nord,
    Light,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 9] = [
        ThemePreset::GoogleDark,
        ThemePreset::CatppuccinLatte,
        ThemePreset::CatppuccinFrappe,
        ThemePreset::CatppuccinMacchiato,
        ThemePreset::CatppuccinMocha,
        ThemePreset::TokyoNight,
        ThemePreset::Dracula,
        ThemePreset::Nord,
        ThemePreset::Light,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ThemePreset::GoogleDark => "google_dark",
            ThemePreset::CatppuccinLatte => "catppuccin_latte",
            ThemePreset::CatppuccinFrappe => "catppuccin_frappe",
            ThemePreset::CatppuccinMacchiato => "catppuccin_macchiato",
            ThemePreset::CatppuccinMocha => "catppuccin_mocha",
            ThemePreset::TokyoNight => "tokyo_night",
            ThemePreset::Dracula => "dracula",
            ThemePreset::Nord => "nord",
            ThemePreset::Light => "light",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::GoogleDark => "Google Dark",
            ThemePreset::CatppuccinLatte => "Catppuccin Latte",
            ThemePreset::CatppuccinFrappe => "Catppuccin Frappé",
            ThemePreset::CatppuccinMacchiato => "Catppuccin Macchiato",
            ThemePreset::CatppuccinMocha => "Catppuccin Mocha",
            ThemePreset::TokyoNight => "Tokyo Night",
            ThemePreset::Dracula => "Dracula",
            ThemePreset::Nord => "Nord",
            ThemePreset::Light => "Light",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSpec(pub Color);

impl<'de> Deserialize<'de> for ColorSpec {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ColorVisitor;

        impl Visitor<'_> for ColorVisitor {
            type Value = ColorSpec;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a hex color (#RRGGBB), named ANSI color, or 0..=255 color index")
            }

            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                parse_color(v).map(ColorSpec).map_err(E::custom)
            }

            fn visit_u64<E>(self, v: u64) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v <= 255 {
                    Ok(ColorSpec(Color::Indexed(v as u8)))
                } else {
                    Err(E::custom(format!("color index {v} out of range 0..=255")))
                }
            }

            fn visit_i64<E>(self, v: i64) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                if (0..=255).contains(&v) {
                    Ok(ColorSpec(Color::Indexed(v as u8)))
                } else {
                    Err(E::custom(format!("color index {v} out of range 0..=255")))
                }
            }
        }

        deserializer.deserialize_any(ColorVisitor)
    }
}

pub fn parse_color(input: &str) -> Result<Color> {
    let s = input.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            let g = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            let b = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            return Ok(Color::Rgb(r, g, b));
        }
        if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            let g = u8::from_str_radix(&hex[1..2], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            let b = u8::from_str_radix(&hex[2..3], 16)
                .map_err(|_| anyhow::anyhow!("Invalid hex color '{s}'"))?;
            return Ok(Color::Rgb(r * 17, g * 17, b * 17));
        }
        bail!("Invalid hex color '{s}' (expected #RRGGBB or #RGB)");
    }

    if let Ok(idx) = s.parse::<u8>() {
        return Ok(Color::Indexed(idx));
    }

    let normalized = s.to_ascii_lowercase().replace(['-', ' '], "_");
    let color = match normalized.as_str() {
        "reset" | "default" | "transparent" => Color::Reset,
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" | "purple" => Color::Magenta,
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "dark_gray" | "dark_grey" | "darkgray" | "darkgrey" => Color::DarkGray,
        "light_red" | "lightred" => Color::LightRed,
        "light_green" | "lightgreen" => Color::LightGreen,
        "light_yellow" | "lightyellow" => Color::LightYellow,
        "light_blue" | "lightblue" => Color::LightBlue,
        "light_magenta" | "lightmagenta" => Color::LightMagenta,
        "light_cyan" | "lightcyan" => Color::LightCyan,
        "white" => Color::White,
        _ => bail!("Unknown color name '{s}'"),
    };
    Ok(color)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ThemeFile {
    pub preset: Option<ThemePreset>,
    pub background: Option<ColorSpec>,
    pub surface: Option<ColorSpec>,
    pub popup_bg: Option<ColorSpec>,
    pub text: Option<ColorSpec>,
    pub text_muted: Option<ColorSpec>,
    pub text_inverse: Option<ColorSpec>,
    pub border: Option<ColorSpec>,
    pub border_focused: Option<ColorSpec>,
    pub grid_line: Option<ColorSpec>,
    pub grid_hour_label: Option<ColorSpec>,
    pub accent: Option<ColorSpec>,
    pub today_bg: Option<ColorSpec>,
    pub today_fg: Option<ColorSpec>,
    pub selected_bg: Option<ColorSpec>,
    pub selected_fg: Option<ColorSpec>,
    pub current_time_line: Option<ColorSpec>,
    pub weekend_fg: Option<ColorSpec>,
    pub other_month_fg: Option<ColorSpec>,
    pub status_accepted: Option<ColorSpec>,
    pub status_declined: Option<ColorSpec>,
    pub status_tentative: Option<ColorSpec>,
    pub status_awaiting: Option<ColorSpec>,
    pub meet_link: Option<ColorSpec>,
    pub phone_link: Option<ColorSpec>,
    pub gemini_accent: Option<ColorSpec>,
    pub error: Option<ColorSpec>,
    pub warning: Option<ColorSpec>,
    pub success: Option<ColorSpec>,
    pub calendar_palette: Option<Vec<ColorSpec>>,
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub preset: ThemePreset,
    pub background: Color,
    pub surface: Color,
    pub popup_bg: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_inverse: Color,
    pub border: Color,
    pub border_focused: Color,
    pub grid_line: Color,
    pub grid_hour_label: Color,
    pub accent: Color,
    pub today_bg: Color,
    pub today_fg: Color,
    pub selected_bg: Color,
    pub selected_fg: Color,
    pub current_time_line: Color,
    pub weekend_fg: Color,
    pub other_month_fg: Color,
    pub status_accepted: Color,
    pub status_declined: Color,
    pub status_tentative: Color,
    pub status_awaiting: Color,
    pub meet_link: Color,
    pub phone_link: Color,
    pub gemini_accent: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
    pub calendar_palette: Vec<Color>,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_preset(ThemePreset::GoogleDark)
    }
}

impl Theme {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::GoogleDark => Self {
                preset,
                background: Color::Rgb(0x13, 0x13, 0x14),
                surface: Color::Rgb(0x1e, 0x1f, 0x20),
                popup_bg: Color::Rgb(0x1b, 0x1b, 0x1f),
                text: Color::Rgb(0xe3, 0xe3, 0xe3),
                text_muted: Color::Rgb(0x9a, 0xa0, 0xa6),
                text_inverse: Color::Rgb(0x13, 0x13, 0x14),
                border: Color::Rgb(0x3c, 0x40, 0x43),
                border_focused: Color::Rgb(0x8a, 0xb4, 0xf8),
                grid_line: Color::Rgb(0x2d, 0x2f, 0x33),
                grid_hour_label: Color::Rgb(0x8e, 0x91, 0x8f),
                accent: Color::Rgb(0x8a, 0xb4, 0xf8),
                today_bg: Color::Rgb(0x1a, 0x73, 0xe8),
                today_fg: Color::Rgb(0xff, 0xff, 0xff),
                selected_bg: Color::Rgb(0x28, 0x35, 0x4a),
                selected_fg: Color::Rgb(0xe8, 0xf0, 0xfe),
                current_time_line: Color::Rgb(0xea, 0x43, 0x35),
                weekend_fg: Color::Rgb(0xf2, 0x8b, 0x82),
                other_month_fg: Color::Rgb(0x5f, 0x63, 0x68),
                status_accepted: Color::Rgb(0x81, 0xc9, 0x95),
                status_declined: Color::Rgb(0xf2, 0x8b, 0x82),
                status_tentative: Color::Rgb(0xfd, 0xd6, 0x63),
                status_awaiting: Color::Rgb(0x9a, 0xa0, 0xa6),
                meet_link: Color::Rgb(0x8a, 0xb4, 0xf8),
                phone_link: Color::Rgb(0x8a, 0xb4, 0xf8),
                gemini_accent: Color::Rgb(0xc5, 0x8a, 0xf9),
                error: Color::Rgb(0xf2, 0x8b, 0x82),
                warning: Color::Rgb(0xfd, 0xd6, 0x63),
                success: Color::Rgb(0x81, 0xc9, 0x95),
                calendar_palette: vec![
                    Color::Rgb(0x4f, 0x9d, 0xe6),
                    Color::Rgb(0x33, 0xb6, 0x79),
                    Color::Rgb(0x8e, 0x24, 0xaa),
                    Color::Rgb(0xe6, 0x7c, 0x73),
                    Color::Rgb(0xf6, 0xbf, 0x26),
                    Color::Rgb(0x03, 0x9b, 0xe5),
                    Color::Rgb(0xf4, 0x51, 0x1e),
                    Color::Rgb(0x61, 0x61, 0x61),
                ],
            },
            ThemePreset::CatppuccinLatte => Self {
                preset,
                background: Color::Rgb(0xef, 0xf1, 0xf5),
                surface: Color::Rgb(0xe6, 0xe9, 0xef),
                popup_bg: Color::Rgb(0xef, 0xf1, 0xf5),
                text: Color::Rgb(0x4c, 0x4f, 0x69),
                text_muted: Color::Rgb(0x6c, 0x6f, 0x85),
                text_inverse: Color::Rgb(0xef, 0xf1, 0xf5),
                border: Color::Rgb(0xbc, 0xc0, 0xcc),
                border_focused: Color::Rgb(0x88, 0x39, 0xef), // Mauve
                grid_line: Color::Rgb(0xcc, 0xd0, 0xda),
                grid_hour_label: Color::Rgb(0x6c, 0x6f, 0x85),
                accent: Color::Rgb(0x88, 0x39, 0xef), // Mauve
                today_bg: Color::Rgb(0x88, 0x39, 0xef),
                today_fg: Color::Rgb(0xef, 0xf1, 0xf5),
                selected_bg: Color::Rgb(0xcc, 0xd0, 0xda),
                selected_fg: Color::Rgb(0x4c, 0x4f, 0x69),
                current_time_line: Color::Rgb(0xd2, 0x0f, 0x39),
                weekend_fg: Color::Rgb(0xe6, 0x45, 0x53),
                other_month_fg: Color::Rgb(0x9c, 0xa0, 0xb0),
                status_accepted: Color::Rgb(0x40, 0xa0, 0x2b),
                status_declined: Color::Rgb(0xd2, 0x0f, 0x39),
                status_tentative: Color::Rgb(0xdf, 0x8e, 0x1d),
                status_awaiting: Color::Rgb(0x6c, 0x6f, 0x85),
                meet_link: Color::Rgb(0x1e, 0x66, 0xf5),
                phone_link: Color::Rgb(0x20, 0x9f, 0xb5),
                gemini_accent: Color::Rgb(0xea, 0x76, 0xcb),
                error: Color::Rgb(0xd2, 0x0f, 0x39),
                warning: Color::Rgb(0xdf, 0x8e, 0x1d),
                success: Color::Rgb(0x40, 0xa0, 0x2b),
                calendar_palette: vec![
                    Color::Rgb(0x88, 0x39, 0xef),
                    Color::Rgb(0x1e, 0x66, 0xf5),
                    Color::Rgb(0x40, 0xa0, 0x2b),
                    Color::Rgb(0xfe, 0x64, 0x0b),
                    Color::Rgb(0x17, 0x92, 0x99),
                    Color::Rgb(0xea, 0x76, 0xcb),
                    Color::Rgb(0xdf, 0x8e, 0x1d),
                ],
            },
            ThemePreset::CatppuccinFrappe => Self {
                preset,
                background: Color::Rgb(0x30, 0x34, 0x46),
                surface: Color::Rgb(0x29, 0x2c, 0x3c),
                popup_bg: Color::Rgb(0x29, 0x2c, 0x3c),
                text: Color::Rgb(0xc6, 0xd0, 0xf5),
                text_muted: Color::Rgb(0xa5, 0xad, 0xce),
                text_inverse: Color::Rgb(0x23, 0x26, 0x34),
                border: Color::Rgb(0x51, 0x57, 0x6d),
                border_focused: Color::Rgb(0xca, 0x9e, 0xe6), // Mauve
                grid_line: Color::Rgb(0x41, 0x45, 0x59),
                grid_hour_label: Color::Rgb(0x73, 0x79, 0x94),
                accent: Color::Rgb(0xca, 0x9e, 0xe6), // Mauve
                today_bg: Color::Rgb(0xca, 0x9e, 0xe6),
                today_fg: Color::Rgb(0x23, 0x26, 0x34),
                selected_bg: Color::Rgb(0x41, 0x45, 0x59),
                selected_fg: Color::Rgb(0xc6, 0xd0, 0xf5),
                current_time_line: Color::Rgb(0xe7, 0x82, 0x84),
                weekend_fg: Color::Rgb(0xea, 0x99, 0x9c),
                other_month_fg: Color::Rgb(0x62, 0x68, 0x80),
                status_accepted: Color::Rgb(0xa6, 0xd1, 0x89),
                status_declined: Color::Rgb(0xe7, 0x82, 0x84),
                status_tentative: Color::Rgb(0xe5, 0xc8, 0x90),
                status_awaiting: Color::Rgb(0xa5, 0xad, 0xce),
                meet_link: Color::Rgb(0x99, 0xd1, 0xdb),
                phone_link: Color::Rgb(0x85, 0xc1, 0xdc),
                gemini_accent: Color::Rgb(0xf4, 0xb8, 0xe4),
                error: Color::Rgb(0xe7, 0x82, 0x84),
                warning: Color::Rgb(0xe5, 0xc8, 0x90),
                success: Color::Rgb(0xa6, 0xd1, 0x89),
                calendar_palette: vec![
                    Color::Rgb(0xca, 0x9e, 0xe6),
                    Color::Rgb(0x8c, 0xaa, 0xee),
                    Color::Rgb(0xa6, 0xd1, 0x89),
                    Color::Rgb(0xef, 0x9f, 0x76),
                    Color::Rgb(0x81, 0xc8, 0xbe),
                    Color::Rgb(0xe5, 0xc8, 0x90),
                    Color::Rgb(0xe7, 0x82, 0x84),
                ],
            },
            ThemePreset::CatppuccinMacchiato => Self {
                preset,
                background: Color::Rgb(0x24, 0x27, 0x3a),
                surface: Color::Rgb(0x1e, 0x20, 0x30),
                popup_bg: Color::Rgb(0x1e, 0x20, 0x30),
                text: Color::Rgb(0xca, 0xd3, 0xf5),
                text_muted: Color::Rgb(0xa5, 0xad, 0xcb),
                text_inverse: Color::Rgb(0x18, 0x19, 0x26),
                border: Color::Rgb(0x49, 0x4d, 0x64),
                border_focused: Color::Rgb(0xc6, 0xa0, 0xf6), // Mauve
                grid_line: Color::Rgb(0x36, 0x3a, 0x4f),
                grid_hour_label: Color::Rgb(0x6e, 0x73, 0x8d),
                accent: Color::Rgb(0xc6, 0xa0, 0xf6), // Mauve
                today_bg: Color::Rgb(0xc6, 0xa0, 0xf6),
                today_fg: Color::Rgb(0x18, 0x19, 0x26),
                selected_bg: Color::Rgb(0x36, 0x3a, 0x4f),
                selected_fg: Color::Rgb(0xca, 0xd3, 0xf5),
                current_time_line: Color::Rgb(0xed, 0x87, 0x96),
                weekend_fg: Color::Rgb(0xee, 0x99, 0xa0),
                other_month_fg: Color::Rgb(0x5b, 0x60, 0x78),
                status_accepted: Color::Rgb(0xa6, 0xda, 0x95),
                status_declined: Color::Rgb(0xed, 0x87, 0x96),
                status_tentative: Color::Rgb(0xee, 0xd4, 0x9f),
                status_awaiting: Color::Rgb(0xa5, 0xad, 0xcb),
                meet_link: Color::Rgb(0x91, 0xd7, 0xe3),
                phone_link: Color::Rgb(0x7d, 0xc4, 0xe4),
                gemini_accent: Color::Rgb(0xf5, 0xbd, 0xe6),
                error: Color::Rgb(0xed, 0x87, 0x96),
                warning: Color::Rgb(0xee, 0xd4, 0x9f),
                success: Color::Rgb(0xa6, 0xda, 0x95),
                calendar_palette: vec![
                    Color::Rgb(0xc6, 0xa0, 0xf6),
                    Color::Rgb(0x8a, 0xad, 0xf4),
                    Color::Rgb(0xa6, 0xda, 0x95),
                    Color::Rgb(0xf5, 0xa9, 0x7f),
                    Color::Rgb(0x8b, 0xd5, 0xca),
                    Color::Rgb(0xee, 0xd4, 0x9f),
                    Color::Rgb(0xed, 0x87, 0x96),
                ],
            },
            ThemePreset::CatppuccinMocha => Self {
                preset,
                background: Color::Rgb(0x1e, 0x1e, 0x2e),
                surface: Color::Rgb(0x18, 0x18, 0x25),
                popup_bg: Color::Rgb(0x18, 0x18, 0x25),
                text: Color::Rgb(0xcd, 0xd6, 0xf4),
                text_muted: Color::Rgb(0xa6, 0xad, 0xc8),
                text_inverse: Color::Rgb(0x11, 0x11, 0x1b),
                border: Color::Rgb(0x45, 0x47, 0x5a),
                border_focused: Color::Rgb(0xcb, 0xa6, 0xf7), // Mauve
                grid_line: Color::Rgb(0x31, 0x32, 0x44),
                grid_hour_label: Color::Rgb(0x6c, 0x70, 0x86),
                accent: Color::Rgb(0xcb, 0xa6, 0xf7), // Mauve
                today_bg: Color::Rgb(0xcb, 0xa6, 0xf7),
                today_fg: Color::Rgb(0x11, 0x11, 0x1b),
                selected_bg: Color::Rgb(0x31, 0x32, 0x44),
                selected_fg: Color::Rgb(0xcd, 0xd6, 0xf4),
                current_time_line: Color::Rgb(0xf3, 0x8b, 0xa8),
                weekend_fg: Color::Rgb(0xeb, 0xa0, 0xac),
                other_month_fg: Color::Rgb(0x58, 0x5b, 0x70),
                status_accepted: Color::Rgb(0xa6, 0xe3, 0xa1),
                status_declined: Color::Rgb(0xf3, 0x8b, 0xa8),
                status_tentative: Color::Rgb(0xf9, 0xe2, 0xaf),
                status_awaiting: Color::Rgb(0xa6, 0xad, 0xc8),
                meet_link: Color::Rgb(0x89, 0xdc, 0xeb),
                phone_link: Color::Rgb(0x74, 0xc7, 0xec),
                gemini_accent: Color::Rgb(0xf5, 0xc2, 0xe7),
                error: Color::Rgb(0xf3, 0x8b, 0xa8),
                warning: Color::Rgb(0xf9, 0xe2, 0xaf),
                success: Color::Rgb(0xa6, 0xe3, 0xa1),
                calendar_palette: vec![
                    Color::Rgb(0xcb, 0xa6, 0xf7),
                    Color::Rgb(0x89, 0xb4, 0xfa),
                    Color::Rgb(0xa6, 0xe3, 0xa1),
                    Color::Rgb(0xfa, 0xb3, 0x87),
                    Color::Rgb(0x94, 0xe2, 0xd5),
                    Color::Rgb(0xf9, 0xe2, 0xaf),
                    Color::Rgb(0xf3, 0x8b, 0xa8),
                ],
            },
            ThemePreset::TokyoNight => Self {
                preset,
                background: Color::Rgb(0x1a, 0x1b, 0x26),
                surface: Color::Rgb(0x16, 0x16, 0x1e),
                popup_bg: Color::Rgb(0x1f, 0x23, 0x35),
                text: Color::Rgb(0xc0, 0xca, 0xf5),
                text_muted: Color::Rgb(0x78, 0x7c, 0x99),
                text_inverse: Color::Rgb(0x15, 0x16, 0x1e),
                border: Color::Rgb(0x3b, 0x42, 0x61),
                border_focused: Color::Rgb(0x7a, 0xa2, 0xf7),
                grid_line: Color::Rgb(0x29, 0x2e, 0x42),
                grid_hour_label: Color::Rgb(0x56, 0x5f, 0x89),
                accent: Color::Rgb(0x7a, 0xa2, 0xf7),
                today_bg: Color::Rgb(0x7a, 0xa2, 0xf7),
                today_fg: Color::Rgb(0x15, 0x16, 0x1e),
                selected_bg: Color::Rgb(0x28, 0x34, 0x57),
                selected_fg: Color::Rgb(0xc0, 0xca, 0xf5),
                current_time_line: Color::Rgb(0xf7, 0x76, 0x8e),
                weekend_fg: Color::Rgb(0xff, 0x9e, 0x64),
                other_month_fg: Color::Rgb(0x54, 0x5c, 0x7e),
                status_accepted: Color::Rgb(0x9e, 0xce, 0x6a),
                status_declined: Color::Rgb(0xf7, 0x76, 0x8e),
                status_tentative: Color::Rgb(0xe0, 0xaf, 0x68),
                status_awaiting: Color::Rgb(0x78, 0x7c, 0x99),
                meet_link: Color::Rgb(0x7d, 0xcf, 0xff),
                phone_link: Color::Rgb(0x7a, 0xa2, 0xf7),
                gemini_accent: Color::Rgb(0xbb, 0x9a, 0xf7),
                error: Color::Rgb(0xf7, 0x76, 0x8e),
                warning: Color::Rgb(0xe0, 0xaf, 0x68),
                success: Color::Rgb(0x9e, 0xce, 0x6a),
                calendar_palette: vec![
                    Color::Rgb(0x7a, 0xa2, 0xf7),
                    Color::Rgb(0x9e, 0xce, 0x6a),
                    Color::Rgb(0xbb, 0x9a, 0xf7),
                    Color::Rgb(0xff, 0x9e, 0x64),
                    Color::Rgb(0x2a, 0xc3, 0xde),
                    Color::Rgb(0xf7, 0x76, 0x8e),
                ],
            },
            ThemePreset::Dracula => Self {
                preset,
                background: Color::Rgb(0x28, 0x2a, 0x36),
                surface: Color::Rgb(0x21, 0x22, 0x2c),
                popup_bg: Color::Rgb(0x2d, 0x30, 0x3e),
                text: Color::Rgb(0xf8, 0xf8, 0xf2),
                text_muted: Color::Rgb(0x8b, 0x95, 0xc0),
                text_inverse: Color::Rgb(0x28, 0x2a, 0x36),
                border: Color::Rgb(0x44, 0x47, 0x5a),
                border_focused: Color::Rgb(0xbd, 0x93, 0xf9),
                grid_line: Color::Rgb(0x34, 0x37, 0x46),
                grid_hour_label: Color::Rgb(0x62, 0x72, 0xa4),
                accent: Color::Rgb(0xbd, 0x93, 0xf9),
                today_bg: Color::Rgb(0xbd, 0x93, 0xf9),
                today_fg: Color::Rgb(0x28, 0x2a, 0x36),
                selected_bg: Color::Rgb(0x44, 0x47, 0x5a),
                selected_fg: Color::Rgb(0xf8, 0xf8, 0xf2),
                current_time_line: Color::Rgb(0xff, 0x55, 0x55),
                weekend_fg: Color::Rgb(0xff, 0x79, 0xc6),
                other_month_fg: Color::Rgb(0x62, 0x72, 0xa4),
                status_accepted: Color::Rgb(0x50, 0xfa, 0x7b),
                status_declined: Color::Rgb(0xff, 0x55, 0x55),
                status_tentative: Color::Rgb(0xf1, 0xfa, 0x8c),
                status_awaiting: Color::Rgb(0x8b, 0x95, 0xc0),
                meet_link: Color::Rgb(0x8b, 0xe9, 0xfd),
                phone_link: Color::Rgb(0x8b, 0xe9, 0xfd),
                gemini_accent: Color::Rgb(0xff, 0x79, 0xc6),
                error: Color::Rgb(0xff, 0x55, 0x55),
                warning: Color::Rgb(0xf1, 0xfa, 0x8c),
                success: Color::Rgb(0x50, 0xfa, 0x7b),
                calendar_palette: vec![
                    Color::Rgb(0x8b, 0xe9, 0xfd),
                    Color::Rgb(0x50, 0xfa, 0x7b),
                    Color::Rgb(0xbd, 0x93, 0xf9),
                    Color::Rgb(0xff, 0xb8, 0x6c),
                    Color::Rgb(0xff, 0x79, 0xc6),
                    Color::Rgb(0xf1, 0xfa, 0x8c),
                ],
            },
            ThemePreset::Nord => Self {
                preset,
                background: Color::Rgb(0x2e, 0x34, 0x40),
                surface: Color::Rgb(0x27, 0x2c, 0x36),
                popup_bg: Color::Rgb(0x34, 0x3a, 0x48),
                text: Color::Rgb(0xec, 0xef, 0xf4),
                text_muted: Color::Rgb(0x9a, 0xa5, 0xb8),
                text_inverse: Color::Rgb(0x2e, 0x34, 0x40),
                border: Color::Rgb(0x4c, 0x56, 0x6a),
                border_focused: Color::Rgb(0x88, 0xc0, 0xd0),
                grid_line: Color::Rgb(0x3b, 0x42, 0x52),
                grid_hour_label: Color::Rgb(0x7c, 0x88, 0x9f),
                accent: Color::Rgb(0x88, 0xc0, 0xd0),
                today_bg: Color::Rgb(0x5e, 0x81, 0xac),
                today_fg: Color::Rgb(0xec, 0xef, 0xf4),
                selected_bg: Color::Rgb(0x43, 0x4c, 0x5e),
                selected_fg: Color::Rgb(0xec, 0xef, 0xf4),
                current_time_line: Color::Rgb(0xbf, 0x61, 0x6a),
                weekend_fg: Color::Rgb(0xd0, 0x87, 0x70),
                other_month_fg: Color::Rgb(0x61, 0x6e, 0x88),
                status_accepted: Color::Rgb(0xa3, 0xbe, 0x8c),
                status_declined: Color::Rgb(0xbf, 0x61, 0x6a),
                status_tentative: Color::Rgb(0xeb, 0xcb, 0x8b),
                status_awaiting: Color::Rgb(0x9a, 0xa5, 0xb8),
                meet_link: Color::Rgb(0x88, 0xc0, 0xd0),
                phone_link: Color::Rgb(0x81, 0xa1, 0xc1),
                gemini_accent: Color::Rgb(0xb4, 0x8e, 0xad),
                error: Color::Rgb(0xbf, 0x61, 0x6a),
                warning: Color::Rgb(0xeb, 0xcb, 0x8b),
                success: Color::Rgb(0xa3, 0xbe, 0x8c),
                calendar_palette: vec![
                    Color::Rgb(0x88, 0xc0, 0xd0),
                    Color::Rgb(0xa3, 0xbe, 0x8c),
                    Color::Rgb(0xb4, 0x8e, 0xad),
                    Color::Rgb(0xd0, 0x87, 0x70),
                    Color::Rgb(0xeb, 0xcb, 0x8b),
                    Color::Rgb(0x5e, 0x81, 0xac),
                ],
            },
            ThemePreset::Light => Self {
                preset,
                background: Color::Rgb(0xff, 0xff, 0xff),
                surface: Color::Rgb(0xf1, 0xf3, 0xf4),
                popup_bg: Color::Rgb(0xff, 0xff, 0xff),
                text: Color::Rgb(0x20, 0x21, 0x24),
                text_muted: Color::Rgb(0x5f, 0x63, 0x68),
                text_inverse: Color::Rgb(0xff, 0xff, 0xff),
                border: Color::Rgb(0xda, 0xdc, 0xe0),
                border_focused: Color::Rgb(0x1a, 0x73, 0xe8),
                grid_line: Color::Rgb(0xe8, 0xea, 0xed),
                grid_hour_label: Color::Rgb(0x5f, 0x63, 0x68),
                accent: Color::Rgb(0x1a, 0x73, 0xe8),
                today_bg: Color::Rgb(0x1a, 0x73, 0xe8),
                today_fg: Color::Rgb(0xff, 0xff, 0xff),
                selected_bg: Color::Rgb(0xd2, 0xe3, 0xfc),
                selected_fg: Color::Rgb(0x17, 0x4e, 0xa6),
                current_time_line: Color::Rgb(0xea, 0x43, 0x35),
                weekend_fg: Color::Rgb(0xc5, 0x22, 0x1f),
                other_month_fg: Color::Rgb(0x9a, 0xa0, 0xa6),
                status_accepted: Color::Rgb(0x13, 0x73, 0x33),
                status_declined: Color::Rgb(0xc5, 0x22, 0x1f),
                status_tentative: Color::Rgb(0xb0, 0x60, 0x00),
                status_awaiting: Color::Rgb(0x5f, 0x63, 0x68),
                meet_link: Color::Rgb(0x1a, 0x73, 0xe8),
                phone_link: Color::Rgb(0x1a, 0x73, 0xe8),
                gemini_accent: Color::Rgb(0x76, 0x27, 0xbb),
                error: Color::Rgb(0xc5, 0x22, 0x1f),
                warning: Color::Rgb(0xb0, 0x60, 0x00),
                success: Color::Rgb(0x13, 0x73, 0x33),
                calendar_palette: vec![
                    Color::Rgb(0x1a, 0x73, 0xe8),
                    Color::Rgb(0x0b, 0x80, 0x43),
                    Color::Rgb(0x8e, 0x24, 0xaa),
                    Color::Rgb(0xd5, 0x00, 0x00),
                    Color::Rgb(0xf6, 0xbf, 0x26),
                    Color::Rgb(0x03, 0x9b, 0xe5),
                ],
            },
        }
    }

    pub fn from_file(file: ThemeFile) -> Self {
        let mut theme = Self::from_preset(file.preset.unwrap_or_default());
        if let Some(c) = file.background {
            theme.background = c.0;
        }
        if let Some(c) = file.surface {
            theme.surface = c.0;
        }
        if let Some(c) = file.popup_bg {
            theme.popup_bg = c.0;
        }
        if let Some(c) = file.text {
            theme.text = c.0;
        }
        if let Some(c) = file.text_muted {
            theme.text_muted = c.0;
        }
        if let Some(c) = file.text_inverse {
            theme.text_inverse = c.0;
        }
        if let Some(c) = file.border {
            theme.border = c.0;
        }
        if let Some(c) = file.border_focused {
            theme.border_focused = c.0;
        }
        if let Some(c) = file.grid_line {
            theme.grid_line = c.0;
        }
        if let Some(c) = file.grid_hour_label {
            theme.grid_hour_label = c.0;
        }
        if let Some(c) = file.accent {
            theme.accent = c.0;
        }
        if let Some(c) = file.today_bg {
            theme.today_bg = c.0;
        }
        if let Some(c) = file.today_fg {
            theme.today_fg = c.0;
        }
        if let Some(c) = file.selected_bg {
            theme.selected_bg = c.0;
        }
        if let Some(c) = file.selected_fg {
            theme.selected_fg = c.0;
        }
        if let Some(c) = file.current_time_line {
            theme.current_time_line = c.0;
        }
        if let Some(c) = file.weekend_fg {
            theme.weekend_fg = c.0;
        }
        if let Some(c) = file.other_month_fg {
            theme.other_month_fg = c.0;
        }
        if let Some(c) = file.status_accepted {
            theme.status_accepted = c.0;
        }
        if let Some(c) = file.status_declined {
            theme.status_declined = c.0;
        }
        if let Some(c) = file.status_tentative {
            theme.status_tentative = c.0;
        }
        if let Some(c) = file.status_awaiting {
            theme.status_awaiting = c.0;
        }
        if let Some(c) = file.meet_link {
            theme.meet_link = c.0;
        }
        if let Some(c) = file.phone_link {
            theme.phone_link = c.0;
        }
        if let Some(c) = file.gemini_accent {
            theme.gemini_accent = c.0;
        }
        if let Some(c) = file.error {
            theme.error = c.0;
        }
        if let Some(c) = file.warning {
            theme.warning = c.0;
        }
        if let Some(c) = file.success {
            theme.success = c.0;
        }
        if let Some(palette) = file.calendar_palette
            && !palette.is_empty()
        {
            theme.calendar_palette = palette.into_iter().map(|c| c.0).collect();
        }
        theme
    }

    pub fn color_for_calendar(&self, calendar_index: usize) -> Color {
        if self.calendar_palette.is_empty() {
            return self.accent;
        }
        self.calendar_palette[calendar_index % self.calendar_palette.len()]
    }

    pub fn color_for_event(&self, color_id: Option<&str>, calendar_index: usize) -> Color {
        match color_id {
            Some("1") => Color::Rgb(0x79, 0x86, 0xcb),  // Lavender
            Some("2") => Color::Rgb(0x33, 0xb6, 0x79),  // Sage
            Some("3") => Color::Rgb(0x8e, 0x24, 0xaa),  // Grape
            Some("4") => Color::Rgb(0xe6, 0x7c, 0x73),  // Flamingo
            Some("5") => Color::Rgb(0xf6, 0xbf, 0x26),  // Banana
            Some("6") => Color::Rgb(0xf4, 0x51, 0x1e),  // Tangerine
            Some("7") => Color::Rgb(0x03, 0x9b, 0xe5),  // Peacock
            Some("8") => Color::Rgb(0x61, 0x61, 0x61),  // Graphite
            Some("9") => Color::Rgb(0x3f, 0x51, 0xb5),  // Blueberry
            Some("10") => Color::Rgb(0x0b, 0x80, 0x43), // Basil
            Some("11") => Color::Rgb(0xd5, 0x00, 0x00), // Tomato
            _ => self.color_for_calendar(calendar_index),
        }
    }
}

pub fn blend_color(fg: Color, bg: Color, alpha: f32) -> Color {
    let a = alpha.clamp(0.0, 1.0);
    match (fg, bg) {
        (Color::Rgb(fr, fg_c, fb), Color::Rgb(br, bg_c, bb)) => {
            let mix = |f: u8, b: u8| -> u8 {
                ((f as f32) * a + (b as f32) * (1.0 - a)).round().clamp(0.0, 255.0) as u8
            };
            Color::Rgb(mix(fr, br), mix(fg_c, bg_c), mix(fb, bb))
        }
        _ => bg,
    }
}

pub fn load_theme(path: &Path) -> Result<Theme> {
    match load_yaml_file::<ThemeFile>(path)? {
        Some(file) => Ok(Theme::from_file(file)),
        None => Ok(Theme::default()),
    }
}

pub fn save_theme_preset(preset: ThemePreset) -> Result<()> {
    let dir = super::config_dir()?;
    save_theme_preset_to_dir(&dir, preset)
}

pub fn save_theme_preset_to_dir(dir: &Path, preset: ThemePreset) -> Result<()> {
    fs::create_dir_all(dir)
        .with_context(|| format!("Failed to create config directory {}", dir.display()))?;
    let path = dir.join(THEME_FILE_NAME);
    let preset_line = format!("preset: {}", preset.id());

    let new_content = if path.exists() {
        let existing = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        let mut replaced = false;
        let mut out_lines: Vec<String> = Vec::new();
        for line in existing.lines() {
            let trimmed = line.trim_start();
            if !replaced && !trimmed.starts_with('#') && trimmed.starts_with("preset:") {
                out_lines.push(preset_line.clone());
                replaced = true;
            } else {
                out_lines.push(line.to_string());
            }
        }
        if !replaced {
            out_lines.insert(0, preset_line);
        }
        let mut joined = out_lines.join("\n");
        if existing.ends_with('\n') || !joined.is_empty() {
            joined.push('\n');
        }
        joined
    } else {
        default_theme_yaml().replace("preset: google_dark", &preset_line)
    };

    fs::write(&path, new_content)
        .with_context(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}

pub fn default_theme_yaml() -> &'static str {
    r##"# lazygcal theme configuration (~/.config/lazygcal/theme.yaml)
# Available presets (kebab-case aliases like catppuccin-mocha are also accepted):
#   google_dark, catppuccin_latte, catppuccin_frappe, catppuccin_macchiato,
#   catppuccin_mocha, tokyo_night, dracula, nord, light
preset: google_dark

# Any field below can be overridden with:
# - hex RGB: "#8ab4f8" (or "#fff")
# - named ANSI color: "cyan", "dark_gray", "reset", etc.
# - 256-color index: 39

# background: "#131314"
# surface: "#1e1f20"
# popup_bg: "#1b1b1f"
# text: "#e3e3e3"
# text_muted: "#9aa0a6"
# text_inverse: "#131314"
# border: "#3c4043"
# border_focused: "#8ab4f8"
# grid_line: "#2d2f33"
# grid_hour_label: "#8e918f"
# accent: "#8ab4f8"
# today_bg: "#1a73e8"
# today_fg: "#ffffff"
# selected_bg: "#28354a"
# selected_fg: "#e8f0fe"
# current_time_line: "#ea4335"
# weekend_fg: "#f28b82"
# other_month_fg: "#5f6368"
# status_accepted: "#81c995"
# status_declined: "#f28b82"
# status_tentative: "#fdd663"
# status_awaiting: "#9aa0a6"
# meet_link: "#8ab4f8"
# phone_link: "#8ab4f8"
# gemini_accent: "#c58af9"
# error: "#f28b82"
# warning: "#fdd663"
# success: "#81c995"
# calendar_palette:
#   - "#4f9de6"
#   - "#33b679"
#   - "#8e24aa"
#   - "#e67c73"
#   - "#f6bf26"
#   - "#039be5"
"##
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_named_and_indexed_colors() {
        assert_eq!(parse_color("#8ab4f8").unwrap(), Color::Rgb(0x8a, 0xb4, 0xf8));
        assert_eq!(parse_color("#0f8").unwrap(), Color::Rgb(0x00, 0xff, 0x88));
        assert_eq!(parse_color("cyan").unwrap(), Color::Cyan);
        assert_eq!(parse_color("dark_gray").unwrap(), Color::DarkGray);
        assert_eq!(parse_color("reset").unwrap(), Color::Reset);
        assert_eq!(parse_color("39").unwrap(), Color::Indexed(39));
        assert!(parse_color("#zzzzzz").is_err());
    }

    #[test]
    fn partial_yaml_overrides_preset() {
        let yaml = r##"
preset: tokyo_night
accent: "#ff00aa"
meet_link: cyan
gemini_accent: 141
"##;
        let file: ThemeFile = yaml_serde::from_str(yaml).unwrap();
        let theme = Theme::from_file(file);
        let base = Theme::from_preset(ThemePreset::TokyoNight);
        assert_eq!(theme.accent, Color::Rgb(0xff, 0x00, 0xaa));
        assert_eq!(theme.meet_link, Color::Cyan);
        assert_eq!(theme.gemini_accent, Color::Indexed(141));
        assert_eq!(theme.background, base.background);
        assert_eq!(theme.text, base.text);
    }

    #[test]
    fn catppuccin_presets_parse_both_cases_and_use_mauve_accent() {
        let cases = [
            (
                "catppuccin_latte",
                "catppuccin-latte",
                ThemePreset::CatppuccinLatte,
                Color::Rgb(0x88, 0x39, 0xef),
                Color::Rgb(0xef, 0xf1, 0xf5),
            ),
            (
                "catppuccin_frappe",
                "catppuccin-frappe",
                ThemePreset::CatppuccinFrappe,
                Color::Rgb(0xca, 0x9e, 0xe6),
                Color::Rgb(0x23, 0x26, 0x34),
            ),
            (
                "catppuccin_macchiato",
                "catppuccin-macchiato",
                ThemePreset::CatppuccinMacchiato,
                Color::Rgb(0xc6, 0xa0, 0xf6),
                Color::Rgb(0x18, 0x19, 0x26),
            ),
            (
                "catppuccin_mocha",
                "catppuccin-mocha",
                ThemePreset::CatppuccinMocha,
                Color::Rgb(0xcb, 0xa6, 0xf7),
                Color::Rgb(0x11, 0x11, 0x1b),
            ),
        ];

        for (snake, kebab, expected_preset, expected_mauve, expected_inverse) in cases {
            for spec in [snake, kebab] {
                let yaml = format!("preset: {spec}\n");
                let file: ThemeFile = yaml_serde::from_str(&yaml).unwrap();
                let theme = Theme::from_file(file);
                assert_eq!(theme.preset, expected_preset);
                assert_eq!(theme.accent, expected_mauve);
                assert_eq!(theme.border_focused, expected_mauve);
                assert_eq!(theme.today_bg, expected_mauve);
                assert_eq!(theme.text_inverse, expected_inverse);
            }
        }
    }

    #[test]
    fn save_theme_preset_creates_and_updates_without_losing_overrides() {
        let dir = std::env::temp_dir().join(format!(
            "lazygcal-theme-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        save_theme_preset_to_dir(&dir, ThemePreset::CatppuccinFrappe).unwrap();
        let path = dir.join(THEME_FILE_NAME);
        let initial = fs::read_to_string(&path).unwrap();
        assert!(initial.contains("preset: catppuccin_frappe"));

        // Add a custom override and comment, then switch preset.
        let customized = format!("{initial}\n# custom override\nmeet_link: \"#ff5500\"\n");
        fs::write(&path, customized).unwrap();
        save_theme_preset_to_dir(&dir, ThemePreset::CatppuccinMacchiato).unwrap();

        let updated = fs::read_to_string(&path).unwrap();
        assert!(updated.contains("preset: catppuccin_macchiato"));
        assert!(!updated.contains("\npreset: catppuccin_frappe"));
        assert!(updated.contains("# custom override"));
        assert!(updated.contains("meet_link: \"#ff5500\""));

        let reloaded = load_theme(&path).unwrap();
        assert_eq!(reloaded.preset, ThemePreset::CatppuccinMacchiato);
        assert_eq!(reloaded.meet_link, Color::Rgb(0xff, 0x55, 0x00));

        let _ = fs::remove_dir_all(&dir);
    }
}
