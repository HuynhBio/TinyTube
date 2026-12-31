//! Custom theme engine: 14 customizable UI color slots, hex/HSLA conversions,
//! curated color swatches, and JSON export/import.
use crate::store::UiStyle;
use gpui_kit::{Hsla, hsla};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const THEME_FORMAT: &str = "tinytube-theme";
pub const THEME_VERSION: u32 = 1;

/// Every customizable UI color token mapped directly onto [`crate::ui::Pal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeSlot {
    ShellBg,
    Canvas,
    Surface1,
    Surface2,
    Surface3,
    SurfaceOverlay,
    BorderSubtle,
    BorderStrong,
    TextPrimary,
    TextSecondary,
    TextMuted,
    Accent,
    Link,
    Members,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSlotGroup {
    Surfaces,
    Borders,
    Text,
    Accents,
}

impl ThemeSlotGroup {
    pub const ALL: &'static [Self] = &[
        Self::Surfaces,
        Self::Borders,
        Self::Text,
        Self::Accents,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Surfaces => "Backgrounds & surfaces",
            Self::Borders => "Borders & dividers",
            Self::Text => "Text & icons",
            Self::Accents => "Accents & highlights",
        }
    }
}

impl ThemeSlot {
    pub const ALL: &'static [Self] = &[
        Self::ShellBg,
        Self::Canvas,
        Self::Surface1,
        Self::Surface2,
        Self::Surface3,
        Self::SurfaceOverlay,
        Self::BorderSubtle,
        Self::BorderStrong,
        Self::TextPrimary,
        Self::TextSecondary,
        Self::TextMuted,
        Self::Accent,
        Self::Link,
        Self::Members,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::ShellBg => "shell_bg",
            Self::Canvas => "canvas",
            Self::Surface1 => "surface_1",
            Self::Surface2 => "surface_2",
            Self::Surface3 => "surface_3",
            Self::SurfaceOverlay => "surface_overlay",
            Self::BorderSubtle => "border_subtle",
            Self::BorderStrong => "border_strong",
            Self::TextPrimary => "text_primary",
            Self::TextSecondary => "text_secondary",
            Self::TextMuted => "text_muted",
            Self::Accent => "accent",
            Self::Link => "link",
            Self::Members => "members",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ShellBg => "Window frame",
            Self::Canvas => "Page background",
            Self::Surface1 => "Topbar & sidebar",
            Self::Surface2 => "Cards & panels",
            Self::Surface3 => "Hover & controls",
            Self::SurfaceOverlay => "Menus & dialogs",
            Self::BorderSubtle => "Subtle borders",
            Self::BorderStrong => "Strong borders",
            Self::TextPrimary => "Primary text",
            Self::TextSecondary => "Secondary text",
            Self::TextMuted => "Muted text & hints",
            Self::Accent => "Accent color",
            Self::Link => "Links",
            Self::Members => "Members & status badge",
        }
    }

    pub fn group(self) -> ThemeSlotGroup {
        match self {
            Self::ShellBg
            | Self::Canvas
            | Self::Surface1
            | Self::Surface2
            | Self::Surface3
            | Self::SurfaceOverlay => ThemeSlotGroup::Surfaces,
            Self::BorderSubtle | Self::BorderStrong => ThemeSlotGroup::Borders,
            Self::TextPrimary | Self::TextSecondary | Self::TextMuted => ThemeSlotGroup::Text,
            Self::Accent | Self::Link | Self::Members => ThemeSlotGroup::Accents,
        }
    }

    pub fn get(self, colors: &ThemeColors) -> Option<&str> {
        match self {
            Self::ShellBg => colors.shell_bg.as_deref(),
            Self::Canvas => colors.canvas.as_deref(),
            Self::Surface1 => colors.surface_1.as_deref(),
            Self::Surface2 => colors.surface_2.as_deref(),
            Self::Surface3 => colors.surface_3.as_deref(),
            Self::SurfaceOverlay => colors.surface_overlay.as_deref(),
            Self::BorderSubtle => colors.border_subtle.as_deref(),
            Self::BorderStrong => colors.border_strong.as_deref(),
            Self::TextPrimary => colors.text_primary.as_deref(),
            Self::TextSecondary => colors.text_secondary.as_deref(),
            Self::TextMuted => colors.text_muted.as_deref(),
            Self::Accent => colors.accent.as_deref(),
            Self::Link => colors.link.as_deref(),
            Self::Members => colors.members.as_deref(),
        }
    }

    pub fn set(self, colors: &mut ThemeColors, value: Option<String>) {
        match self {
            Self::ShellBg => colors.shell_bg = value,
            Self::Canvas => colors.canvas = value,
            Self::Surface1 => colors.surface_1 = value,
            Self::Surface2 => colors.surface_2 = value,
            Self::Surface3 => colors.surface_3 = value,
            Self::SurfaceOverlay => colors.surface_overlay = value,
            Self::BorderSubtle => colors.border_subtle = value,
            Self::BorderStrong => colors.border_strong = value,
            Self::TextPrimary => colors.text_primary = value,
            Self::TextSecondary => colors.text_secondary = value,
            Self::TextMuted => colors.text_muted = value,
            Self::Accent => colors.accent = value,
            Self::Link => colors.link = value,
            Self::Members => colors.members = value,
        }
    }
}

/// Optional hex color overrides (`#RRGGBB` or `#RRGGBBAA`) for each UI surface/token.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeColors {
    pub shell_bg: Option<String>,
    pub canvas: Option<String>,
    pub surface_1: Option<String>,
    pub surface_2: Option<String>,
    pub surface_3: Option<String>,
    pub surface_overlay: Option<String>,
    pub border_subtle: Option<String>,
    pub border_strong: Option<String>,
    pub text_primary: Option<String>,
    pub text_secondary: Option<String>,
    pub text_muted: Option<String>,
    pub accent: Option<String>,
    pub link: Option<String>,
    pub members: Option<String>,
}

impl ThemeColors {
    /// Normalizes every present hex string (`#RRGGBB` or `#RRGGBBAA`), failing on invalid hex.
    pub fn validate_and_normalize(&mut self) -> anyhow::Result<()> {
        for &slot in ThemeSlot::ALL {
            if let Some(raw) = slot.get(self).map(str::to_string) {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    slot.set(self, None);
                } else {
                    let (r, g, b, a) = parse_hex_rgba(trimmed)
                        .ok_or_else(|| anyhow::anyhow!("Invalid hex color for {}: {}", slot.key(), raw))?;
                    slot.set(self, Some(format_hex_rgba(r, g, b, a)));
                }
            }
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

/// The 5 background/surface layers that support independent opacity control (`0%`–`100%`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpacityLayer {
    ShellBg,
    Canvas,
    Surface1,
    Surface2,
    SurfaceOverlay,
}

impl OpacityLayer {
    pub const ALL: &'static [Self] = &[
        Self::ShellBg,
        Self::Canvas,
        Self::Surface1,
        Self::Surface2,
        Self::SurfaceOverlay,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::ShellBg => 0,
            Self::Canvas => 1,
            Self::Surface1 => 2,
            Self::Surface2 => 3,
            Self::SurfaceOverlay => 4,
        }
    }

    pub fn key(self) -> &'static str {
        self.slot().key()
    }

    pub fn label(self) -> &'static str {
        self.slot().label()
    }

    pub fn slot(self) -> ThemeSlot {
        match self {
            Self::ShellBg => ThemeSlot::ShellBg,
            Self::Canvas => ThemeSlot::Canvas,
            Self::Surface1 => ThemeSlot::Surface1,
            Self::Surface2 => ThemeSlot::Surface2,
            Self::SurfaceOverlay => ThemeSlot::SurfaceOverlay,
        }
    }

    pub fn from_slot(slot: ThemeSlot) -> Option<Self> {
        match slot {
            ThemeSlot::ShellBg => Some(Self::ShellBg),
            ThemeSlot::Canvas => Some(Self::Canvas),
            ThemeSlot::Surface1 => Some(Self::Surface1),
            ThemeSlot::Surface2 => Some(Self::Surface2),
            ThemeSlot::SurfaceOverlay => Some(Self::SurfaceOverlay),
            _ => None,
        }
    }

    pub fn get(self, layers: &LayerOpacity) -> Option<f32> {
        match self {
            Self::ShellBg => layers.shell_bg,
            Self::Canvas => layers.canvas,
            Self::Surface1 => layers.surface_1,
            Self::Surface2 => layers.surface_2,
            Self::SurfaceOverlay => layers.surface_overlay,
        }
    }

    pub fn set(self, layers: &mut LayerOpacity, value: Option<f32>) {
        let v = value.map(crate::store::clamp_bg_opacity);
        match self {
            Self::ShellBg => layers.shell_bg = v,
            Self::Canvas => layers.canvas = v,
            Self::Surface1 => layers.surface_1 = v,
            Self::Surface2 => layers.surface_2 = v,
            Self::SurfaceOverlay => layers.surface_overlay = v,
        }
    }
}

/// Optional per-layer opacity overrides (`0.0..=1.0`). `None` inherits from global `background_opacity`
/// (or the style's built-in overlay opacity for `surface_overlay`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerOpacity {
    pub shell_bg: Option<f32>,
    pub canvas: Option<f32>,
    pub surface_1: Option<f32>,
    pub surface_2: Option<f32>,
    pub surface_overlay: Option<f32>,
}

impl LayerOpacity {
    pub fn clamped(self) -> Self {
        Self {
            shell_bg: self.shell_bg.map(crate::store::clamp_bg_opacity),
            canvas: self.canvas.map(crate::store::clamp_bg_opacity),
            surface_1: self.surface_1.map(crate::store::clamp_bg_opacity),
            surface_2: self.surface_2.map(crate::store::clamp_bg_opacity),
            surface_overlay: self.surface_overlay.map(crate::store::clamp_bg_opacity),
        }
    }

    pub fn any_custom(self) -> bool {
        self.shell_bg.is_some()
            || self.canvas.is_some()
            || self.surface_1.is_some()
            || self.surface_2.is_some()
            || self.surface_overlay.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    /// Native control appearance (`true` = dark, `false` = light).
    #[serde(default = "default_true")]
    pub dark: bool,
    /// Optional recommended layout preset when activating/importing this theme.
    pub ui_style: Option<UiStyle>,
    /// Optional recommended global window background opacity (`0.0..=1.0`).
    pub background_opacity: Option<f32>,
    /// Optional per-layer opacity overrides (`0.0..=1.0`).
    #[serde(default)]
    pub layer_opacity: LayerOpacity,
    pub colors: ThemeColors,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            id: new_theme_id(),
            name: "Custom theme".into(),
            dark: true,
            ui_style: None,
            background_opacity: None,
            layer_opacity: LayerOpacity::default(),
            colors: ThemeColors::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThemeExportFile {
    pub format: String,
    pub version: u32,
    pub theme: CustomTheme,
}

/// Curated swatches shown in the quick palette picker (neutrals + warm + vivid colors).
pub const CURATED_SWATCHES: &[u32] = &[
    // Deep & dark neutrals
    0x050507, 0x0B0C0E, 0x111317, 0x17191E, 0x1F2229, 0x2A2F3A, 0x3F4654,
    // Light & warm neutrals
    0xFFFFFF, 0xF4F5F7, 0xE4E7EE, 0xF6F3EE, 0x1B1815, 0x9BA1A6, 0x4B5563,
    // Vivid accents & status colors
    0xFF0033, 0xF43F5E, 0xF0307E, 0xEC4899, 0xA855F7, 0x8B5CF6, 0x6366F1,
    0x3EA6FF, 0x06B6D4, 0x00BFA5, 0x10B981, 0x2BA640, 0xF59E0B, 0xF97316,
];

/// Generates a unique theme identifier using monotonic timestamp + counter.
pub fn new_theme_id() -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("theme-{ts}-{n}")
}

/// Parses `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` (with or without leading `#`).
pub fn parse_hex_rgba(input: &str) -> Option<(u8, u8, u8, u8)> {
    let s = input.trim().strip_prefix('#').unwrap_or(input.trim());
    let hex_nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let bytes = s.as_bytes();
    match bytes.len() {
        3 => {
            let r = hex_nibble(bytes[0])?;
            let g = hex_nibble(bytes[1])?;
            let b = hex_nibble(bytes[2])?;
            Some((r * 17, g * 17, b * 17, 255))
        }
        4 => {
            let r = hex_nibble(bytes[0])?;
            let g = hex_nibble(bytes[1])?;
            let b = hex_nibble(bytes[2])?;
            let a = hex_nibble(bytes[3])?;
            Some((r * 17, g * 17, b * 17, a * 17))
        }
        6 => {
            let r = (hex_nibble(bytes[0])? << 4) | hex_nibble(bytes[1])?;
            let g = (hex_nibble(bytes[2])? << 4) | hex_nibble(bytes[3])?;
            let b = (hex_nibble(bytes[4])? << 4) | hex_nibble(bytes[5])?;
            Some((r, g, b, 255))
        }
        8 => {
            let r = (hex_nibble(bytes[0])? << 4) | hex_nibble(bytes[1])?;
            let g = (hex_nibble(bytes[2])? << 4) | hex_nibble(bytes[3])?;
            let b = (hex_nibble(bytes[4])? << 4) | hex_nibble(bytes[5])?;
            let a = (hex_nibble(bytes[6])? << 4) | hex_nibble(bytes[7])?;
            Some((r, g, b, a))
        }
        _ => None,
    }
}

/// Formats RGBA8 as `#RRGGBB` (when fully opaque) or `#RRGGBBAA`.
pub fn format_hex_rgba(r: u8, g: u8, b: u8, a: u8) -> String {
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

pub fn rgba8_to_hsla(r: u8, g: u8, b: u8, a: u8) -> Hsla {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    let (h, s) = if d.abs() < 1e-6 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h = if (max - rf).abs() < 1e-6 {
            (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
        } else if (max - gf).abs() < 1e-6 {
            (bf - rf) / d + 2.0
        } else {
            (rf - gf) / d + 4.0
        };
        h /= 6.0;
        (h.rem_euclid(1.0), s.clamp(0.0, 1.0))
    };
    hsla(h, s, l.clamp(0.0, 1.0), (a as f32 / 255.0).clamp(0.0, 1.0))
}

pub fn hsla_to_rgba8(c: Hsla) -> (u8, u8, u8, u8) {
    let h = c.h.rem_euclid(1.0);
    let s = c.s.clamp(0.0, 1.0);
    let l = c.l.clamp(0.0, 1.0);
    let a = c.a.clamp(0.0, 1.0);

    let (r, g, b) = if s.abs() < 1e-6 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let hue2rgb = |mut t: f32| {
            if t < 0.0 { t += 1.0; }
            if t > 1.0 { t -= 1.0; }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        (hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0))
    };

    (
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (a * 255.0).round() as u8,
    )
}

pub fn hsla_to_hex(c: Hsla) -> String {
    let (r, g, b, a) = hsla_to_rgba8(c);
    format_hex_rgba(r, g, b, a)
}

pub fn hex_to_hsla(hex: &str) -> Option<Hsla> {
    let (r, g, b, a) = parse_hex_rgba(hex)?;
    Some(rgba8_to_hsla(r, g, b, a))
}

/// Serializes a custom theme into a portable, pretty-printed JSON envelope.
pub fn serialize_theme_json(theme: &CustomTheme) -> anyhow::Result<String> {
    let mut normalized = theme.clone();
    normalized.colors.validate_and_normalize()?;
    let envelope = ThemeExportFile {
        format: THEME_FORMAT.into(),
        version: THEME_VERSION,
        theme: normalized,
    };
    Ok(serde_json::to_string_pretty(&envelope)?)
}

/// Parses either a `ThemeExportFile` envelope or a bare `CustomTheme` JSON object.
pub fn parse_theme_json(raw: &str) -> anyhow::Result<CustomTheme> {
    let val: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| anyhow::anyhow!("Invalid JSON theme file: {e}"))?;
    let mut theme: CustomTheme = if val.get("theme").is_some() {
        let env: ThemeExportFile = serde_json::from_value(val)
            .map_err(|e| anyhow::anyhow!("Invalid TinyTube theme file: {e}"))?;
        if !env.format.is_empty() && env.format != THEME_FORMAT && env.format != "streamtube-theme" {
            anyhow::bail!("Unsupported theme format: {}", env.format);
        }
        env.theme
    } else if val.get("colors").is_some() || val.get("name").is_some() {
        serde_json::from_value(val)
            .map_err(|e| anyhow::anyhow!("Invalid theme structure: {e}"))?
    } else {
        anyhow::bail!("JSON file does not contain a TinyTube theme");
    };

    theme.name = theme.name.trim().to_string();
    if theme.name.is_empty() {
        theme.name = "Imported theme".into();
    }
    if theme.id.trim().is_empty() {
        theme.id = new_theme_id();
    }
    if let Some(op) = theme.background_opacity {
        theme.background_opacity = Some(crate::store::clamp_bg_opacity(op));
    }
    theme.layer_opacity = theme.layer_opacity.clamped();
    theme.colors.validate_and_normalize()?;
    Ok(theme)
}

pub fn export_theme_to_path(theme: &CustomTheme, path: &Path) -> anyhow::Result<()> {
    let json = serialize_theme_json(theme)?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, json)?;
    Ok(())
}

pub fn import_theme_from_path(path: &Path) -> anyhow::Result<CustomTheme> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > 2 * 1024 * 1024 {
        anyhow::bail!("Theme file is too large (max 2 MB)");
    }
    let raw = std::fs::read_to_string(path)?;
    parse_theme_json(&raw)
}

/// Sanitizes a theme name into a clean default export filename (`my-theme.tinytube-theme.json`).
pub fn export_filename(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else if c == ' ' || c == '-' || c == '_' {
                '-'
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-');
    let base = if slug.is_empty() { "custom-theme" } else { slug };
    format!("{base}.tinytube-theme.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_handles_short_full_alpha_and_invalid() {
        assert_eq!(parse_hex_rgba("#abc"), Some((0xAA, 0xBB, 0xCC, 0xFF)));
        assert_eq!(parse_hex_rgba("0f84"), Some((0x00, 0xFF, 0x88, 0x44)));
        assert_eq!(parse_hex_rgba("#17191e"), Some((0x17, 0x19, 0x1E, 0xFF)));
        assert_eq!(parse_hex_rgba(" #1C1F26F5 "), Some((0x1C, 0x1F, 0x26, 0xF5)));
        assert_eq!(parse_hex_rgba("#12345"), None);
        assert_eq!(parse_hex_rgba("#GGGGGG"), None);
        assert_eq!(parse_hex_rgba(""), None);
    }

    #[test]
    fn hsla_rgba_roundtrip_preserves_colors() {
        for &(r, g, b, a) in &[
            (0x0B, 0x0C, 0x0E, 0xFF),
            (0xFF, 0x00, 0x33, 0xFF),
            (0x3E, 0xA6, 0xFF, 0x80),
            (0xFF, 0xFF, 0xFF, 0x14),
            (0x2B, 0xA6, 0x40, 0xFF),
        ] {
            let c = rgba8_to_hsla(r, g, b, a);
            let (r2, g2, b2, a2) = hsla_to_rgba8(c);
            assert!((r as i16 - r2 as i16).abs() <= 1);
            assert!((g as i16 - g2 as i16).abs() <= 1);
            assert!((b as i16 - b2 as i16).abs() <= 1);
            assert!((a as i16 - a2 as i16).abs() <= 1);
        }
    }

    #[test]
    fn export_and_import_roundtrip_and_validate() {
        let mut t = CustomTheme {
            id: "test-1".into(),
            name: "Midnight Neon".into(),
            dark: true,
            ui_style: Some(UiStyle::Bento),
            background_opacity: Some(0.88),
            layer_opacity: LayerOpacity {
                canvas: Some(0.0),
                surface_1: Some(0.45),
                ..Default::default()
            },
            colors: ThemeColors {
                canvas: Some("#0b0c0e".into()),
                accent: Some("#0fa".into()),
                border_subtle: Some("#ffffff18".into()),
                ..Default::default()
            },
        };
        let json = serialize_theme_json(&t).unwrap();
        let parsed = parse_theme_json(&json).unwrap();
        assert_eq!(parsed.name, "Midnight Neon");
        assert_eq!(parsed.ui_style, Some(UiStyle::Bento));
        assert_eq!(parsed.layer_opacity.canvas, Some(0.0));
        assert_eq!(parsed.layer_opacity.surface_1, Some(0.45));
        assert_eq!(parsed.colors.canvas.as_deref(), Some("#0B0C0E"));
        assert_eq!(parsed.colors.accent.as_deref(), Some("#00FFAA"));
        assert_eq!(parsed.colors.border_subtle.as_deref(), Some("#FFFFFF18"));

        // Bare JSON also imports cleanly
        t.colors.accent = Some("#3ea6ff".into());
        let bare = serde_json::to_string(&t).unwrap();
        let parsed_bare = parse_theme_json(&bare).unwrap();
        assert_eq!(parsed_bare.colors.accent.as_deref(), Some("#3EA6FF"));

        // Invalid hex fails cleanly
        let bad = r##"{"name":"Bad","colors":{"canvas":"#ZZZZZZ"}}"##;
        assert!(parse_theme_json(bad).is_err());
    }
}

