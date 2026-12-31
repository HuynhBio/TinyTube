pub mod app;
pub mod app_icon;
pub mod cards;
pub(crate) mod history;
pub mod image_cache;
pub mod motion;
pub mod music;
pub mod pages;
pub mod pip;
pub mod slot;
pub(crate) mod thumb_disk_cache;
pub mod transcript_menu;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod topbar_drag;
pub mod widgets;

use gpui_kit::*;
pub use gpui_kit::prelude::*;
use std::sync::Arc;

// ───────────────────────── palette & design tokens ─────────────────────────

fn rgba_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut c: Hsla = rgb(hex).into();
    c.a = alpha;
    c
}

/// Geometry and layout density tokens for the active [`crate::store::UiStyle`].
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiMetrics {
    pub shell_pad: Rems,
    pub shell_gap: Rems,
    pub radius_shell: Rems,
    pub radius_card: Rems,
    pub radius_control: Rems,
    pub grid_gap: Pixels,
    pub grid_col_offset: i32,
    pub show_status_bar: bool,
    pub card_always_surface: bool,
}

impl UiMetrics {
    pub fn for_style(style: crate::store::UiStyle) -> Self {
        use crate::store::UiStyle;
        match style {
            UiStyle::Obsidian => Self {
                shell_pad: rems(0.0),
                shell_gap: rems(0.0),
                radius_shell: rems(0.0),
                radius_card: rems(0.75),
                radius_control: rems(0.5),
                grid_gap: px(14.0),
                grid_col_offset: 0,
                show_status_bar: false,
                card_always_surface: false,
            },
            UiStyle::Cinema => Self {
                shell_pad: rems(0.0),
                shell_gap: rems(0.0),
                radius_shell: rems(0.0),
                radius_card: rems(0.875),
                radius_control: rems(0.625),
                grid_gap: px(20.0),
                grid_col_offset: -1,
                show_status_bar: false,
                card_always_surface: false,
            },
            UiStyle::Bento => Self {
                shell_pad: rems(0.5),
                shell_gap: rems(0.5),
                radius_shell: rems(1.0),
                radius_card: rems(1.0),
                radius_control: rems(0.75),
                grid_gap: px(16.0),
                grid_col_offset: 0,
                show_status_bar: false,
                card_always_surface: true,
            },
            UiStyle::Tiling => Self {
                shell_pad: rems(0.0),
                shell_gap: rems(0.0),
                radius_shell: rems(0.0),
                radius_card: rems(0.25),
                radius_control: rems(0.2),
                grid_gap: px(8.0),
                grid_col_offset: 1,
                show_status_bar: true,
                card_always_surface: true,
            },
            UiStyle::Editorial => Self {
                shell_pad: rems(0.0),
                shell_gap: rems(0.0),
                radius_shell: rems(0.0),
                radius_card: rems(0.625),
                radius_control: rems(0.5),
                grid_gap: px(18.0),
                grid_col_offset: 0,
                show_status_bar: false,
                card_always_surface: false,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    #[allow(dead_code)]
    pub style: crate::store::UiStyle,
    #[allow(dead_code)]
    pub metrics: UiMetrics,
    pub bg_opacity: f32,
    // 4-tier surface elevation & semantic tokens (Phases 1-5)
    #[allow(dead_code)]
    pub shell_bg: Hsla,
    #[allow(dead_code)]
    pub canvas: Hsla,
    #[allow(dead_code)]
    pub surface_1: Hsla,
    #[allow(dead_code)]
    pub surface_2: Hsla,
    #[allow(dead_code)]
    pub surface_3: Hsla,
    #[allow(dead_code)]
    pub surface_overlay: Hsla,
    #[allow(dead_code)]
    pub border_subtle: Hsla,
    #[allow(dead_code)]
    pub border_strong: Hsla,
    #[allow(dead_code)]
    pub text_primary: Hsla,
    #[allow(dead_code)]
    pub text_secondary: Hsla,
    #[allow(dead_code)]
    pub text_muted: Hsla,
    #[allow(dead_code)]
    pub accent_soft: Hsla,
    #[allow(dead_code)]
    pub accent_border: Hsla,
    // Legacy aliases preserved for backward compatibility across existing views
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface2: Hsla,
    pub hover: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub text3: Hsla,
    pub accent: Hsla,
    pub link: Hsla,
    pub chip: Hsla,
    pub chip_active_bg: Hsla,
    pub chip_active_fg: Hsla,
    /// youtube.com's green for the "Members only" label
    pub members: Hsla,
}

impl Global for Pal {}

impl Pal {
    /// A button while it's held down: a step past `hover`, like youtube.com's
    /// press feedback.
    pub fn pressed(&self) -> Hsla {
        if self.dark { rgb(0x4a4a4a).into() } else { rgb(0xd4d4d4).into() }
    }

    #[cfg(test)]
    pub fn new(style: crate::store::UiStyle, dark: bool, accent: u32, bg_opacity: f32) -> Self {
        Self::with_custom(style, dark, accent, bg_opacity, crate::theme::LayerOpacity::default(), None)
    }

    pub fn with_custom(
        style: crate::store::UiStyle,
        dark: bool,
        accent: u32,
        bg_opacity: f32,
        layer_opacity: crate::theme::LayerOpacity,
        custom: Option<&crate::theme::CustomTheme>,
    ) -> Self {
        use crate::store::UiStyle;
        let bg_opacity = crate::store::clamp_bg_opacity(bg_opacity);
        let layer_opacity = layer_opacity.clamped();
        let dark = custom.map(|t| t.dark).unwrap_or(dark);
        let metrics = UiMetrics::for_style(style);
        let (
            shell_bg,
            canvas,
            surface_1,
            surface_2,
            surface_3,
            surface_overlay,
            border_subtle,
            border_strong,
            text_primary,
            text_secondary,
            text_muted,
        ): (Hsla, Hsla, Hsla, Hsla, Hsla, Hsla, Hsla, Hsla, Hsla, Hsla, Hsla) = match (style, dark) {
            (UiStyle::Obsidian, true) => (
                rgb(0x0B0C0E).into(),
                rgb(0x0B0C0E).into(),
                rgb(0x111216).into(),
                rgb(0x17191E).into(),
                rgb(0x1F2229).into(),
                rgba_alpha(0x1C1F26, 0.96),
                rgba_alpha(0xFFFFFF, 0.06),
                rgba_alpha(0xFFFFFF, 0.13),
                rgb(0xF3F4F6).into(),
                rgb(0x9BA1A6).into(),
                rgb(0x6B7280).into(),
            ),
            (UiStyle::Obsidian, false) => (
                rgb(0xF4F5F7).into(),
                rgb(0xF4F5F7).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xECEEF2).into(),
                rgba_alpha(0xFFFFFF, 0.97),
                rgba_alpha(0x000000, 0.07),
                rgba_alpha(0x000000, 0.14),
                rgb(0x111827).into(),
                rgb(0x4B5563).into(),
                rgb(0x9CA3AF).into(),
            ),
            (UiStyle::Cinema, true) => (
                rgb(0x050507).into(),
                rgb(0x050507).into(),
                rgb(0x0A0A0E).into(),
                rgb(0x111118).into(),
                rgb(0x1A1A24).into(),
                rgba_alpha(0x111118, 0.96),
                rgba_alpha(0xFFFFFF, 0.05),
                rgba_alpha(0xFFFFFF, 0.11),
                rgb(0xFAFAFC).into(),
                rgb(0x9898A6).into(),
                rgb(0x5E5E6E).into(),
            ),
            (UiStyle::Cinema, false) => (
                rgb(0xF3F3F7).into(),
                rgb(0xF3F3F7).into(),
                rgb(0xFAFAFC).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xEAEAEE).into(),
                rgba_alpha(0xFFFFFF, 0.97),
                rgba_alpha(0x000000, 0.07),
                rgba_alpha(0x000000, 0.14),
                rgb(0x0D0D14).into(),
                rgb(0x4E4E60).into(),
                rgb(0x8C8C9E).into(),
            ),
            (UiStyle::Bento, true) => (
                rgb(0x090A0D).into(),
                rgb(0x12141A).into(),
                rgb(0x12141A).into(),
                rgb(0x1A1D26).into(),
                rgb(0x232734).into(),
                rgba_alpha(0x1A1D26, 0.96),
                rgba_alpha(0xFFFFFF, 0.07),
                rgba_alpha(0xFFFFFF, 0.14),
                rgb(0xF4F5F8).into(),
                rgb(0x9CA3B2).into(),
                rgb(0x687082).into(),
            ),
            (UiStyle::Bento, false) => (
                rgb(0xE4E7EE).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xF4F6FA).into(),
                rgb(0xE9ECF3).into(),
                rgba_alpha(0xFFFFFF, 0.97),
                rgba_alpha(0x0F172A, 0.08),
                rgba_alpha(0x0F172A, 0.15),
                rgb(0x0F172A).into(),
                rgb(0x475569).into(),
                rgb(0x94A3B8).into(),
            ),
            (UiStyle::Tiling, true) => (
                rgb(0x0D0E11).into(),
                rgb(0x0D0E11).into(),
                rgb(0x111317).into(),
                rgb(0x16181D).into(),
                rgb(0x1E2128).into(),
                rgba_alpha(0x16181D, 0.97),
                rgba_alpha(0xFFFFFF, 0.09),
                rgba_alpha(0xFFFFFF, 0.18),
                rgb(0xE6E8EC).into(),
                rgb(0x8F96A3).into(),
                rgb(0x5C6370).into(),
            ),
            (UiStyle::Tiling, false) => (
                rgb(0xECEEF0).into(),
                rgb(0xF8F9FA).into(),
                rgb(0xF1F3F5).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xE6E9ED).into(),
                rgba_alpha(0xFFFFFF, 0.98),
                rgba_alpha(0x000000, 0.11),
                rgba_alpha(0x000000, 0.22),
                rgb(0x14171A).into(),
                rgb(0x495057).into(),
                rgb(0x868E96).into(),
            ),
            (UiStyle::Editorial, true) => (
                rgb(0x13110F).into(),
                rgb(0x13110F).into(),
                rgb(0x1B1815).into(),
                rgb(0x24201C).into(),
                rgb(0x2E2924).into(),
                rgba_alpha(0x24201C, 0.96),
                rgba_alpha(0xF2ECE4, 0.08),
                rgba_alpha(0xF2ECE4, 0.16),
                rgb(0xF2ECE4).into(),
                rgb(0xB5AA9C).into(),
                rgb(0x7C7266).into(),
            ),
            (UiStyle::Editorial, false) => (
                rgb(0xF6F3EE).into(),
                rgb(0xF6F3EE).into(),
                rgb(0xEFECE5).into(),
                rgb(0xFFFFFF).into(),
                rgb(0xE6E1D7).into(),
                rgba_alpha(0xFFFFFF, 0.97),
                rgba_alpha(0x3B2F23, 0.09),
                rgba_alpha(0x3B2F23, 0.18),
                rgb(0x1F1A14).into(),
                rgb(0x5C5246).into(),
                rgb(0x93887A).into(),
            ),
        };

        let shell_a = layer_opacity.shell_bg.unwrap_or_else(|| {
            if bg_opacity < 0.999 && style == UiStyle::Bento {
                (bg_opacity * 0.6).clamp(0.0, 1.0)
            } else {
                bg_opacity
            }
        });
        let canvas_a = layer_opacity.canvas.unwrap_or(bg_opacity);
        let s1_a = layer_opacity.surface_1.unwrap_or(bg_opacity);
        let s2_a = layer_opacity.surface_2.unwrap_or_else(|| {
            if bg_opacity >= 0.999 {
                1.0
            } else if bg_opacity <= 0.005 {
                0.0
            } else {
                (bg_opacity * 1.12).min(1.0)
            }
        });
        let s3_a = if s2_a >= 0.999 {
            1.0
        } else if s2_a <= 0.005 {
            0.10
        } else {
            (s2_a * 1.15).clamp(0.10, 1.0)
        };
        let overlay_a = layer_opacity.surface_overlay.unwrap_or(surface_overlay.a);

        let shell_bg = shell_bg.opacity(shell_a);
        let canvas = canvas.opacity(canvas_a);
        let surface_1 = surface_1.opacity(s1_a);
        let surface_2 = surface_2.opacity(s2_a);
        let surface_3 = surface_3.opacity(s3_a);
        let mut surface_overlay = surface_overlay;
        surface_overlay.a = overlay_a;

        let mut accent_hsla: Hsla = rgb(accent).into();
        let mut accent_soft = rgba_alpha(accent, 0.14);
        let mut accent_border = rgba_alpha(accent, 0.50);
        let mut link: Hsla = if dark { rgb(0x3ea6ff).into() } else { rgb(0x065fd4).into() };
        let mut members: Hsla = rgb(0x2ba640).into();

        let (
            mut shell_bg,
            mut canvas,
            mut surface_1,
            mut surface_2,
            mut surface_3,
            mut surface_overlay,
            mut border_subtle,
            mut border_strong,
            mut text_primary,
            mut text_secondary,
            mut text_muted,
        ) = (
            shell_bg,
            canvas,
            surface_1,
            surface_2,
            surface_3,
            surface_overlay,
            border_subtle,
            border_strong,
            text_primary,
            text_secondary,
            text_muted,
        );

        if let Some(ct) = custom {
            let apply_surface = |slot: Option<&str>, dst: &mut Hsla, layer_a: f32| {
                if let Some(hex) = slot
                    && let Some((r, g, b, a)) = crate::theme::parse_hex_rgba(hex)
                {
                    let mut c = crate::theme::rgba8_to_hsla(r, g, b, a);
                    if a == 255 {
                        c.a = layer_a;
                    }
                    *dst = c;
                }
            };
            let apply_plain = |slot: Option<&str>, dst: &mut Hsla| {
                if let Some(hex) = slot
                    && let Some(c) = crate::theme::hex_to_hsla(hex)
                {
                    *dst = c;
                }
            };
            apply_surface(ct.colors.shell_bg.as_deref(), &mut shell_bg, shell_a);
            apply_surface(ct.colors.canvas.as_deref(), &mut canvas, canvas_a);
            apply_surface(ct.colors.surface_1.as_deref(), &mut surface_1, s1_a);
            apply_surface(ct.colors.surface_2.as_deref(), &mut surface_2, s2_a);
            apply_surface(ct.colors.surface_3.as_deref(), &mut surface_3, s3_a);
            apply_surface(ct.colors.surface_overlay.as_deref(), &mut surface_overlay, overlay_a);
            apply_plain(ct.colors.border_subtle.as_deref(), &mut border_subtle);
            apply_plain(ct.colors.border_strong.as_deref(), &mut border_strong);
            apply_plain(ct.colors.text_primary.as_deref(), &mut text_primary);
            apply_plain(ct.colors.text_secondary.as_deref(), &mut text_secondary);
            apply_plain(ct.colors.text_muted.as_deref(), &mut text_muted);
            apply_plain(ct.colors.link.as_deref(), &mut link);
            apply_plain(ct.colors.members.as_deref(), &mut members);
            if let Some(hex) = ct.colors.accent.as_deref()
                && let Some((r, g, b, a)) = crate::theme::parse_hex_rgba(hex)
            {
                let base = crate::theme::rgba8_to_hsla(r, g, b, a);
                accent_hsla = base;
                accent_soft = base.opacity(0.14);
                accent_border = base.opacity(0.50);
            }
        }

        Self {
            dark,
            style,
            metrics,
            bg_opacity,
            shell_bg,
            canvas,
            surface_1,
            surface_2,
            surface_3,
            surface_overlay,
            border_subtle,
            border_strong,
            text_primary,
            text_secondary,
            text_muted,
            accent_soft,
            accent_border,
            // Legacy mappings
            bg: canvas,
            surface: surface_1,
            surface2: surface_2,
            hover: surface_3,
            border: border_subtle,
            text: text_primary,
            text2: text_secondary,
            text3: text_muted,
            accent: accent_hsla,
            link,
            chip: surface_3,
            chip_active_bg: text_primary,
            chip_active_fg: canvas,
            members,
        }
    }

    /// Returns `true` when any primary background layer is translucent and needs an alpha window.
    pub fn is_transparent(&self) -> bool {
        self.shell_bg.a < 0.999
            || self.canvas.a < 0.999
            || self.surface_1.a < 0.999
            || self.surface_2.a < 0.999
    }

    /// Reads the currently resolved color for a [`crate::theme::ThemeSlot`].
    pub fn slot_color(&self, slot: crate::theme::ThemeSlot) -> Hsla {
        use crate::theme::ThemeSlot;
        match slot {
            ThemeSlot::ShellBg => self.shell_bg,
            ThemeSlot::Canvas => self.canvas,
            ThemeSlot::Surface1 => self.surface_1,
            ThemeSlot::Surface2 => self.surface_2,
            ThemeSlot::Surface3 => self.surface_3,
            ThemeSlot::SurfaceOverlay => self.surface_overlay,
            ThemeSlot::BorderSubtle => self.border_subtle,
            ThemeSlot::BorderStrong => self.border_strong,
            ThemeSlot::TextPrimary => self.text_primary,
            ThemeSlot::TextSecondary => self.text_secondary,
            ThemeSlot::TextMuted => self.text_muted,
            ThemeSlot::Accent => self.accent,
            ThemeSlot::Link => self.link,
            ThemeSlot::Members => self.members,
        }
    }

    /// Captures all 14 resolved palette colors into a portable [`crate::theme::ThemeColors`].
    /// Surface slots store their full-opacity RGB so background opacity remains independently adjustable.
    pub fn snapshot_colors(&self) -> crate::theme::ThemeColors {
        use crate::theme::ThemeSlot;
        let opaque_hex = |c: Hsla| {
            let (r, g, b, _) = crate::theme::hsla_to_rgba8(c);
            crate::theme::format_hex_rgba(r, g, b, 255)
        };
        let mut out = crate::theme::ThemeColors::default();
        for &slot in ThemeSlot::ALL {
            let c = self.slot_color(slot);
            let hex = match slot {
                ThemeSlot::ShellBg
                | ThemeSlot::Canvas
                | ThemeSlot::Surface1
                | ThemeSlot::Surface2
                | ThemeSlot::Surface3 => opaque_hex(c),
                _ => crate::theme::hsla_to_hex(c),
            };
            slot.set(&mut out, Some(hex));
        }
        out
    }
}

pub fn pal(cx: &App) -> Pal {
    *cx.global::<Pal>()
}

pub fn rem_size_for_scale(scale: f32) -> Pixels {
    px(16.0 * scale.clamp(crate::store::UI_SCALE_MIN, crate::store::UI_SCALE_MAX))
}

pub fn ui_rem_size() -> Pixels {
    rem_size_for_scale(crate::store::settings_snapshot().ui_scale)
}

pub fn window_background_for_pal(p: Pal) -> WindowBackgroundAppearance {
    if p.is_transparent() {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// Removes the native 1px DWM window border on Windows 11 (`DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE`).
#[cfg(windows)]
fn hide_window_border(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFFFFFE;
    if let Ok(h) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(w) = h.as_raw()
    {
        let color = DWMWA_COLOR_NONE;
        // SAFETY: valid live HWND owned by this process; DWM ignores unsupported attributes on Windows 10.
        unsafe {
            let _ = DwmSetWindowAttribute(
                w.hwnd.get(),
                DWMWA_BORDER_COLOR,
                &color as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
fn hide_window_border(_window: &Window) {}

/// Synchronizes `gpui-component`'s theme with [`Pal`]: clears `Root`'s background and
/// client `window_border` so our own translucent surfaces compose directly over the desktop.
fn sync_kit_theme(p: Pal, rem: Option<Pixels>, cx: &mut App) {
    gpui_kit::component::Theme::update(cx, |t| {
        t.background = gpui_kit::transparent_black();
        t.window_border = gpui_kit::transparent_black();
        t.popover = p.surface_overlay;
        t.popover_foreground = p.text_primary;
        t.caret = p.accent;
        t.ring = p.accent;
        t.selection = p.accent.opacity(0.35);
        if let Some(rem) = rem {
            t.font_size = rem;
        }
    });
}

/// Applies a live background-opacity preview without touching disk settings (used while dragging the slider).
pub fn preview_background_opacity(opacity: f32, window: &mut Window, cx: &mut App) {
    let s = crate::store::settings_snapshot();
    let custom = s.active_custom_theme_ref();
    let dark = custom.map(|t| t.dark).unwrap_or_else(|| match s.theme.as_str() {
        "light" => false,
        "system" => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        _ => true,
    });
    let opacity = crate::store::clamp_bg_opacity(opacity);
    let p = Pal::with_custom(s.ui_style, dark, s.accent, opacity, s.layer_opacity, custom);
    cx.set_global(p);
    sync_kit_theme(p, None, cx);
    window.set_background_appearance(window_background_for_pal(p));
    hide_window_border(window);
    cx.refresh_windows();
}

/// Applies a live per-layer opacity preview without touching disk settings.
pub fn preview_layer_opacity(layer_opacity: crate::theme::LayerOpacity, window: &mut Window, cx: &mut App) {
    let s = crate::store::settings_snapshot();
    let custom = s.active_custom_theme_ref();
    let dark = custom.map(|t| t.dark).unwrap_or_else(|| match s.theme.as_str() {
        "light" => false,
        "system" => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        _ => true,
    });
    let p = Pal::with_custom(s.ui_style, dark, s.accent, s.background_opacity, layer_opacity, custom);
    cx.set_global(p);
    sync_kit_theme(p, None, cx);
    window.set_background_appearance(window_background_for_pal(p));
    hide_window_border(window);
    cx.refresh_windows();
}

/// Applies a live custom-theme color preview without writing to disk (used while dragging color sliders).
pub fn preview_custom_theme(custom: &crate::theme::CustomTheme, window: &mut Window, cx: &mut App) {
    let s = crate::store::settings_snapshot();
    let bg_opacity = crate::store::clamp_bg_opacity(s.background_opacity);
    let p = Pal::with_custom(s.ui_style, custom.dark, s.accent, bg_opacity, s.layer_opacity, Some(custom));
    cx.set_global(p);
    sync_kit_theme(p, None, cx);
    window.set_background_appearance(window_background_for_pal(p));
    hide_window_border(window);
    cx.refresh_windows();
}

pub fn apply_theme(window: Option<&mut Window>, cx: &mut App) {
    let s = crate::store::settings_snapshot();
    let custom = s.active_custom_theme_ref();
    let dark = custom.map(|t| t.dark).unwrap_or_else(|| match s.theme.as_str() {
        "light" => false,
        "system" => window.as_ref().map(|w| matches!(w.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)).unwrap_or(true),
        _ => true,
    });
    let bg_opacity = crate::store::clamp_bg_opacity(s.background_opacity);
    let p = Pal::with_custom(s.ui_style, dark, s.accent, bg_opacity, s.layer_opacity, custom);
    cx.set_global(p);
    let bg_app = window_background_for_pal(p);
    let current_handle = window.as_ref().map(|w| w.window_handle());
    let rem = rem_size_for_scale(s.ui_scale);
    if let Some(w) = window {
        w.set_background_appearance(bg_app);
        hide_window_border(w);
        gpui_kit::component::Theme::change(
            if dark { gpui_kit::component::ThemeMode::Dark } else { gpui_kit::component::ThemeMode::Light },
            Some(w),
            cx,
        );
    } else {
        gpui_kit::component::Theme::change(
            if dark { gpui_kit::component::ThemeMode::Dark } else { gpui_kit::component::ThemeMode::Light },
            None,
            cx,
        );
    }
    cx.defer(move |cx| {
        let pip = crate::ui::pip::handle(cx);
        for handle in cx.windows() {
            if Some(handle) == current_handle || Some(handle) == pip {
                continue;
            }
            let _ = handle.update(cx, |_, win, _| {
                win.set_background_appearance(bg_app);
                hide_window_border(win);
            });
        }
    });
    // Keep Root's background & window_border transparent, sync popover/accent colors,
    // and set font_size so gpui-component's Root::render keeps rem_size steady on cached frames (#337).
    sync_kit_theme(p, Some(rem), cx);
}

// ───────────────────────── icons ─────────────────────────

/// A Lucide icon. Give it a `text_color`: an svg paints only with its own colour
/// (it doesn't inherit the parent's), so one without stays invisible.
pub fn icon(name: &str) -> Svg {
    svg().path(SharedString::from(format!("icons/{name}.svg"))).flex_none().size_5()
}

// ───────────────────────── background work ─────────────────────────

/// Runs blocking work on a dedicated OS thread and returns a future for its result.
struct BlockingPool {
    state: parking_lot::Mutex<BlockingPoolState>,
    cv: parking_lot::Condvar,
}

struct BlockingPoolState {
    queue: std::collections::VecDeque<Box<dyn FnOnce() + Send>>,
    workers: usize,
    idle: usize,
}

fn blocking_pool() -> &'static BlockingPool {
    static POOL: std::sync::OnceLock<BlockingPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| BlockingPool {
        state: parking_lot::Mutex::new(BlockingPoolState {
            queue: std::collections::VecDeque::new(),
            workers: 0,
            idle: 0,
        }),
        cv: parking_lot::Condvar::new(),
    })
}

fn submit_blocking(job: Box<dyn FnOnce() + Send>) {
    const MAX_WORKERS: usize = 6;
    const WORKER_STACK_SIZE: usize = 512 * 1024;
    const IDLE_TTL: std::time::Duration = std::time::Duration::from_secs(15);
    let pool = blocking_pool();
    let mut st = pool.state.lock();
    st.queue.push_back(job);
    let need_spawn = st.idle == 0 && st.workers < MAX_WORKERS;
    if need_spawn {
        st.workers += 1;
    }
    pool.cv.notify_one();
    drop(st);
    if need_spawn {
        let spawned = std::thread::Builder::new()
            .name("ui-blocking".into())
            .stack_size(WORKER_STACK_SIZE)
            .spawn(|| {
            let pool = blocking_pool();
            loop {
                let job = {
                    let mut st = pool.state.lock();
                    loop {
                        if let Some(j) = st.queue.pop_front() {
                            break Some(j);
                        }
                        st.idle += 1;
                        let timed_out = pool.cv.wait_for(&mut st, IDLE_TTL).timed_out();
                        st.idle -= 1;
                        if let Some(j) = st.queue.pop_front() {
                            break Some(j);
                        }
                        if timed_out {
                            st.workers = st.workers.saturating_sub(1);
                            break None;
                        }
                    }
                };
                let Some(job) = job else { break };
                job();
            }
        });
        if spawned.is_err() {
            let mut st = pool.state.lock();
            st.workers = st.workers.saturating_sub(1);
        }
    }
}

/// Runs a fire-and-forget blocking task on the shared bounded worker pool.
pub(crate) fn spawn_blocking(f: impl FnOnce() + Send + 'static) {
    let incog = crate::incognito::active();
    submit_blocking(Box::new(move || {
        crate::incognito::with_scope(incog, f);
    }));
}

/// Like [`blocking`], returning `None` if the worker channel closed before sending a result.
fn blocking_try<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> impl std::future::Future<Output = Option<T>> {
    let incog = crate::incognito::active();
    let (tx, rx) = futures::channel::oneshot::channel();
    submit_blocking(Box::new(move || {
        let res = crate::incognito::with_scope(incog, f);
        let _ = tx.send(res);
    }));
    async move { rx.await.ok() }
}

/// Captures the calling thread's incognito state so an Incognito tab's background
/// requests stay anonymous even if the user switches to a normal tab mid-flight.
/// Runs on a bounded worker pool. Release builds use `panic = "abort"`, so worker
/// closures must handle untrusted input via `Result`/`Option` instead of panicking.
pub fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> impl std::future::Future<Output = T> {
    let rx = blocking_try(f);
    async move {
        match rx.await {
            Some(v) => v,
            None => std::future::pending().await,
        }
    }
}

// ───────────────────────── HTTP client for gpui img() ─────────────────────────

pub struct UreqHttp {
    ua: http_client::http::HeaderValue,
}

impl UreqHttp {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { ua: http_client::http::HeaderValue::from_static(crate::api::http::BROWSER_UA) })
    }
}

impl http_client::HttpClient for UreqHttp {
    fn user_agent(&self) -> Option<&http_client::http::HeaderValue> {
        Some(&self.ua)
    }

    fn proxy(&self) -> Option<&http_client::Url> {
        None
    }

    fn send(
        &self,
        req: http_client::Request<http_client::AsyncBody>,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<http_client::Response<http_client::AsyncBody>>> {
        let uri = req.uri().to_string();
        Box::pin(async move {
            let bytes = blocking_try(move || crate::api::http::get_image_bytes(&uri))
                .await
                .ok_or_else(|| anyhow::anyhow!("image worker exited without sending a response"))??;
            Ok(http_client::Response::builder()
                .status(200)
                .body(http_client::AsyncBody::from(bytes))?)
        })
    }
}

// ───────────────────────── toasts ─────────────────────────

pub type WindowAction = Arc<dyn Fn(&mut Window, &mut App)>;
pub type ToastAction = (SharedString, WindowAction);

#[derive(Clone)]
pub struct Toast {
    pub id: u64,
    pub text: SharedString,
    pub action: Option<ToastAction>,
    /// further buttons after `action`
    pub extra: Vec<ToastAction>,
}

#[derive(Default)]
pub struct Toasts {
    pub items: Vec<Toast>,
    pub next: u64,
}

impl Global for Toasts {}

/// Opens a web link in the browser. Links from comments, descriptions, annotations
/// and external sources are untrusted, so only http(s) goes to the system: never
/// files, network shares or other programs' URL schemes.
pub fn open_web(url: &str) {
    if is_web_url(url) {
        let _ = open::that(url.trim());
    }
}

/// Non-blocking variant of [`open_web`], enforcing the same strict http(s) check.
pub fn open_web_detached(url: &str) {
    if is_web_url(url) {
        let _ = open::that_detached(url.trim());
    }
}

pub fn is_web_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    url::Url::parse(trimmed)
        .ok()
        .is_some_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}

pub fn toast(cx: &mut App, text: impl Into<SharedString>) {
    toast_with_action(cx, text, None);
}

pub fn toast_with_action(cx: &mut App, text: impl Into<SharedString>, action: Option<ToastAction>) {
    toast_with_actions(cx, text, action.into_iter().collect());
}

pub fn toast_with_actions(cx: &mut App, text: impl Into<SharedString>, actions: Vec<ToastAction>) {
    toast_with_actions_for(cx, text, actions, std::time::Duration::from_secs(4));
}

/// Like `toast_with_actions`, with its own lifetime: a longer one keeps an Undo
/// reachable for as long as the hide it reverses.
pub fn toast_with_actions_for(
    cx: &mut App,
    text: impl Into<SharedString>,
    mut actions: Vec<ToastAction>,
    life: std::time::Duration,
) {
    let action = if actions.is_empty() { None } else { Some(actions.remove(0)) };
    let t = cx.default_global::<Toasts>();
    t.next += 1;
    let id = t.next;
    t.items.push(Toast { id, text: text.into(), action, extra: actions });
    if t.items.len() > 4 {
        t.items.remove(0);
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(life).await;
        cx.update(|cx| {
            cx.default_global::<Toasts>().items.retain(|x| x.id != id);
        });
    })
    .detach();
}

// ───────────────────────── small builders ─────────────────────────

/// Circular icon button (YouTube style).
pub fn icon_button(id: impl Into<ElementId>, name: &str, cx: &App) -> Stateful<Div> {
    let p = pal(cx);
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size_10()
        .rounded_full()
        .cursor_pointer()
        .text_color(p.text)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed()))
        .child(icon(name).text_color(p.text))
}

/// Pill button with optional icon.
pub fn pill(id: impl Into<ElementId>, icon_name: Option<&str>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let p = pal(cx);
    let label: SharedString = label.into();
    let translated = crate::i18n::t(&label);
    let label = if translated != label.as_ref() { SharedString::from(translated.to_owned()) } else { label };
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h_9()
        .px_4()
        .rounded_full()
        .bg(p.chip)
        .cursor_pointer()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text)
        .hover(move |s| s.bg(p.hover))
        .active(move |s| s.bg(p.pressed()))
        .when_some(icon_name.map(str::to_string), |d, n| d.child(icon(&n).size_4().text_color(p.text)))
        .when(!label.is_empty(), |d| d.child(label))
}

pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, active: bool, cx: &App) -> Stateful<Div> {
    let p = pal(cx);
    div()
        .id(id.into())
        .flex_none()
        .px_3()
        .py_1p5()
        .rounded_lg()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(active, |d| d.bg(p.chip_active_bg).text_color(p.chip_active_fg))
        .when(!active, move |d| d.bg(p.chip).text_color(p.text).hover(move |s| s.bg(p.hover)).active(move |s| s.bg(p.pressed())))
        .child(label.into())
}

/// Self-contained 30fps spinner entity so rotating a loader never forces the
/// entire parent page (WatchPage, HomePage, etc.) to re-render on every VSync.
struct SpinnerView {
    started: std::time::Instant,
    last_render: std::time::Instant,
    ticking: bool,
}

impl SpinnerView {
    fn new() -> Self {
        let now = std::time::Instant::now();
        Self { started: now, last_render: now, ticking: false }
    }

    fn ensure_ticking(&mut self, cx: &mut Context<Self>) {
        if self.ticking || crate::ui::motion::mode() == crate::ui::motion::MotionMode::Off {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(33)).await;
                let keep_going = this
                    .update(cx, |s, cx| {
                        if crate::ui::motion::mode() == crate::ui::motion::MotionMode::Off
                            || s.last_render.elapsed() > std::time::Duration::from_millis(300)
                        {
                            s.ticking = false;
                            return false;
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }
}

impl Render for SpinnerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.last_render = std::time::Instant::now();
        let p = pal(cx);
        let static_only = crate::ui::motion::mode() == crate::ui::motion::MotionMode::Off || !window.is_window_active();
        if !static_only {
            self.ensure_ticking(cx);
        }
        let delta = if static_only {
            0.0
        } else {
            (self.started.elapsed().as_secs_f32() / 0.9).fract()
        };
        icon("loader-circle")
            .size_8()
            .text_color(p.text2)
            .with_transformation(Transformation::rotate(percentage(delta)))
    }
}

#[derive(IntoElement)]
pub struct Spinner;

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = window.use_keyed_state("isolated-spinner-view", cx, |_, _| SpinnerView::new());
        div().flex().w_full().justify_center().py_8().child(view)
    }
}

pub fn spinner(_cx: &App) -> impl IntoElement {
    Spinner
}

pub fn localize_placeholder(
    input: &Entity<gpui_kit::component::input::InputState>,
    source: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    let text = crate::i18n::t(source);
    if input.read(cx).presentation().placeholder().as_ref() != text {
        input.update(cx, |state, cx| state.set_placeholder(text, window, cx));
    }
}

pub fn empty_state(icon_name: &str, title: &str, subtitle: &str, cx: &App) -> Div {
    let p = pal(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .py_20()
        .w_full()
        .child(icon(icon_name).size_16().text_color(p.text3))
        .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(crate::i18n::t(title).to_string()))
        .child(div().text_sm().text_color(p.text2).max_w(px(480.)).text_center().child(subtitle.to_string()))
}

pub fn error_state(err: &str, cx: &App) -> Div {
    empty_state("circle-alert", "Something went wrong", &friendly_error(err), cx)
}

pub fn incognito_state(subtitle: &str, cx: &App) -> Div {
    div()
        .size_full()
        .p_6()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(empty_state("incognito", "You're incognito", crate::i18n::t(subtitle), cx))
                .child(
                    pill("incognito-off-page", Some("incognito"), "Turn off Incognito", cx)
                        .on_click(|_, _, cx| crate::ui::app::set_incognito(false, cx)),
                ),
        )
}

/// One readable line instead of raw HTTP bodies or error chains.
pub fn friendly_error(err: &str) -> String {
    use crate::i18n::{t, tf};
    let lower = err.to_ascii_lowercase();
    let status = lower
        .split("http ")
        .nth(1)
        .and_then(|r| r.get(..3))
        .and_then(|c| c.parse::<u16>().ok());
    match status {
        Some(404) => return t("This page isn't available.").into(),
        Some(429) => return t("YouTube is rate limiting requests. Try again in a minute.").into(),
        Some(s) if (400..500).contains(&s) => return tf!("YouTube rejected the request (HTTP {0}).", s),
        Some(s) if s >= 500 => return tf!("YouTube had a problem (HTTP {0}). Try again.", s),
        _ => {}
    }
    if ["dns", "timed out", "timeout", "connect", "network", "resolve"].iter().any(|k| lower.contains(k)) {
        return t("Couldn't reach YouTube. Check your connection.").into();
    }
    if lower.contains("recording is not available") {
        return t("This live stream has ended and its recording isn't available.").into();
    }
    if lower.contains("premieres in") || lower.contains("live event will begin") {
        return t("This hasn't started yet.").into();
    }
    if lower.contains("members-only") || lower.contains("join this channel") {
        return t("This video is for channel members only.").into();
    }
    if lower.contains("private video") {
        return t("This video is private.").into();
    }
    if lower.contains("playback stopped before the end of the video") {
        return t("Playback stopped before the end of the video.").into();
    }
    let line = err.lines().next().unwrap_or(err).trim();
    // which YouTube client failed is a detail, not news
    let line = ["visionOS: ", "Android VR: ", "Innertube: ", "yt-dlp: "]
        .iter()
        .fold(line, |l, p| l.strip_prefix(p).unwrap_or(l));
    if line.chars().count() > 160 { format!("{}…", line.chars().take(160).collect::<String>()) } else { line.to_string() }
}

/// Scale each thumbnail's usual corner radius by the user's selected size.
pub(crate) fn thumbnail_corner_scale() -> f32 {
    crate::store::settings_snapshot().thumb_radius / 12.0
}

pub fn avatar(url: Option<&str>, size: Pixels, name: &str, cx: &App) -> AnyElement {
    let p = pal(cx);
    if crate::store::settings_snapshot().hide_channel_avatars {
        return div().size(size).flex_none().into_any_element();
    }
    match url {
        Some(u) if !u.is_empty() => img(SharedString::from(crate::api::json::limit_avatar(u)))
            .size(size)
            .flex_none()
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .with_fallback({
                let n = name.chars().next().unwrap_or('?').to_uppercase().to_string();
                move || div().size_full().rounded_full().bg(rgb(0x5c6bc0)).flex().items_center().justify_center().text_color(white()).child(n.clone()).into_any_element()
            })
            .into_any_element(),
        _ => div()
            .size(size)
            .flex_none()
            .rounded_full()
            .bg(p.hover)
            .flex()
            .items_center()
            .justify_center()
            .text_color(p.text)
            .child(name.chars().next().unwrap_or('?').to_uppercase().to_string())
            .into_any_element(),
    }
}

/// Renders overlapping circular avatars when a collaborative video has multiple
/// channels (#673), or falls back to a single [`avatar`] otherwise.
pub fn avatar_stack(primary: Option<&str>, extra: &[String], size: Pixels, name: &str, cx: &App) -> AnyElement {
    if extra.len() < 2 || crate::store::settings_snapshot().hide_channel_avatars {
        return avatar(primary.or_else(|| extra.first().map(String::as_str)), size, name, cx);
    }
    let p = pal(cx);
    let shown: Vec<&str> = extra.iter().map(String::as_str).take(3).collect();
    let overlap = size * 0.35;
    div()
        .flex()
        .flex_none()
        .items_center()
        .children(shown.into_iter().enumerate().map(|(i, url)| {
            div()
                .flex_none()
                .rounded_full()
                .when(i > 0, |d| d.ml(-overlap).border_2().border_color(p.bg))
                .child(avatar(Some(url), size, name, cx))
        }))
        .into_any_element()
}

pub fn copy_to_clipboard(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    toast(cx, crate::i18n::t("Link copied to clipboard"));
}

pub fn copy_text_to_clipboard(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    toast(cx, crate::i18n::t("Copied to clipboard"));
}

/// The TinyTube app logo, adapted to Dark/Light mode and the current accent colour.
pub fn logo(size: Pixels, cx: &App) -> Img {
    let accent = app_icon::icon_accent(crate::store::settings_snapshot().accent);
    let mode = if pal(cx).dark { "dark" } else { "light" };
    img(SharedString::from(format!("brand/logo-{mode}-{accent:06x}.svg"))).size(size).flex_none()
}

/// "TinyTube" wordmark next to the logo.
pub fn wordmark(cx: &App) -> Div {
    let p = pal(cx);
    div()
        .flex()
        .items_baseline()
        .gap(px(0.))
        .text_lg()
        .font_weight(FontWeight::BOLD)
        .child(div().text_color(p.text).child("Tiny"))
        .child(div().text_color(p.accent).child("Tube"))
}

#[cfg(test)]
mod tests {
    use super::{Pal, UiMetrics, rem_size_for_scale};
    use crate::store::{Settings, UiStyle};
    use gpui_kit::{px, rems};

    #[test]
    fn rem_size_clamps_and_scales_base_16() {
        assert_eq!(rem_size_for_scale(0.25), px(8.0));
        assert_eq!(rem_size_for_scale(0.5), px(8.0));
        assert_eq!(rem_size_for_scale(0.9), px(14.4));
        assert_eq!(rem_size_for_scale(1.0), px(16.0));
        assert_eq!(rem_size_for_scale(1.1), px(17.6));
        assert_eq!(rem_size_for_scale(1.25), px(20.0));
        assert_eq!(rem_size_for_scale(2.0), px(24.0));
    }

    #[test]
    fn ui_style_serde_defaults_and_roundtrips() {
        let legacy: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.ui_style, UiStyle::Obsidian);
        for &style in UiStyle::ALL {
            let encoded = serde_json::to_string(&style).unwrap();
            let decoded: UiStyle = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, style);
        }
    }

    #[test]
    fn all_five_ui_styles_produce_valid_metrics_and_accent_tokens() {
        assert_eq!(UiMetrics::for_style(UiStyle::Bento).shell_pad, rems(0.5));
        assert_eq!(UiMetrics::for_style(UiStyle::Bento).radius_shell, rems(1.0));
        assert_eq!(UiMetrics::for_style(UiStyle::Cinema).grid_col_offset, -1);
        assert_eq!(UiMetrics::for_style(UiStyle::Tiling).grid_col_offset, 1);
        assert!(UiMetrics::for_style(UiStyle::Tiling).show_status_bar);
        assert!(UiMetrics::for_style(UiStyle::Bento).card_always_surface);
        assert!(!UiMetrics::for_style(UiStyle::Obsidian).card_always_surface);

        const ACCENTS: [u32; 7] = [0xff0033, 0xf0307e, 0xab47bc, 0x3ea6ff, 0x00bfa5, 0x2ba640, 0xffa000];
        for &style in UiStyle::ALL {
            for dark in [true, false] {
                for accent in ACCENTS {
                    let p = Pal::new(style, dark, accent, 1.0);
                    assert_eq!(p.style, style);
                    assert_eq!(p.dark, dark);
                    assert!((p.bg_opacity - 1.0).abs() < 1e-5);
                    assert!((p.accent_soft.a - 0.14).abs() < 1e-5);
                    assert!((p.accent_border.a - 0.50).abs() < 1e-5);
                    assert!(p.surface_overlay.a >= 0.95);
                    assert!(p.border_strong.a > p.border_subtle.a);
                    assert_eq!(p.bg, p.canvas);
                    assert_eq!(p.surface, p.surface_1);
                    assert_eq!(p.surface2, p.surface_2);
                    assert_eq!(p.text, p.text_primary);
                    assert_eq!(p.text2, p.text_secondary);
                    assert_eq!(p.text3, p.text_muted);

                    let tp = Pal::new(style, dark, accent, 0.75);
                    assert!((tp.canvas.a - 0.75).abs() < 1e-5);
                    assert!((tp.surface_1.a - 0.75).abs() < 1e-5);
                    assert!(tp.surface_2.a > tp.canvas.a);
                    assert!(tp.surface_overlay.a >= 0.95);

                    let full_t = Pal::new(style, dark, accent, 0.0);
                    assert!(full_t.is_transparent());
                    assert!(full_t.shell_bg.a.abs() < 1e-5);
                    assert!(full_t.canvas.a.abs() < 1e-5);
                    assert!(full_t.surface_1.a.abs() < 1e-5);
                    assert!(full_t.surface_2.a.abs() < 1e-5);
                    assert!(full_t.surface_overlay.a >= 0.95);
                }
            }
        }

        // Per-layer opacity override activates window transparency even when global opacity is 100%
        let per_layer = Pal::with_custom(
            UiStyle::Obsidian,
            true,
            0xff0033,
            1.0,
            crate::theme::LayerOpacity {
                canvas: Some(0.0),
                surface_1: Some(0.4),
                ..Default::default()
            },
            None,
        );
        assert!(per_layer.is_transparent());
        assert!(per_layer.canvas.a.abs() < 1e-5);
        assert!((per_layer.surface_1.a - 0.4).abs() < 1e-5);
        assert!((per_layer.surface_2.a - 1.0).abs() < 1e-5);

        // Explicit #RRGGBBAA in CustomTheme activates window transparency independently
        let ct = crate::theme::CustomTheme {
            colors: crate::theme::ThemeColors {
                canvas: Some("#11223340".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let from_hex = Pal::with_custom(
            UiStyle::Obsidian,
            true,
            0xff0033,
            1.0,
            crate::theme::LayerOpacity::default(),
            Some(&ct),
        );
        assert!(from_hex.is_transparent());
        assert!((from_hex.canvas.a - (0x40 as f32 / 255.0)).abs() < 0.01);
    }
}
