use gpui::{App, Global, Hsla, Pixels, Window, hsla, px, transparent_black};
use std::sync::{Mutex, OnceLock};

/// Light or dark theme polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Shared visual tokens read by `Input`, `Tooltip`, `Scrollbar`, `TextView`,
/// `SelectableText`, and `Root`.
#[derive(Debug, Clone)]
pub struct Theme {
    pub mode: ThemeMode,
    pub background: Hsla,
    pub window_border: Hsla,
    pub popover: Hsla,
    pub popover_foreground: Hsla,
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub caret: Hsla,
    pub ring: Hsla,
    pub selection: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub link: Hsla,
    pub scrollbar_thumb: Hsla,
    pub scrollbar_thumb_hover: Hsla,
    pub font_size: Pixels,
}

impl Global for Theme {}

impl Default for Theme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            background: transparent_black(),
            window_border: transparent_black(),
            popover: hsla(0., 0., 0.11, 0.96),
            popover_foreground: hsla(0., 0., 0.95, 1.),
            foreground: hsla(0., 0., 0.95, 1.),
            muted_foreground: hsla(0., 0., 0.62, 1.),
            caret: hsla(211. / 360., 0.90, 0.62, 1.),
            ring: hsla(211. / 360., 0.90, 0.62, 1.),
            selection: hsla(211. / 360., 0.90, 0.62, 0.35),
            border: hsla(0., 0., 1., 0.14),
            input: hsla(0., 0., 1., 0.06),
            link: hsla(211. / 360., 0.92, 0.66, 1.),
            scrollbar_thumb: hsla(0., 0., 1., 0.28),
            scrollbar_thumb_hover: hsla(0., 0., 1., 0.48),
            font_size: px(16.),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            background: transparent_black(),
            window_border: transparent_black(),
            popover: hsla(0., 0., 0.99, 0.97),
            popover_foreground: hsla(0., 0., 0.10, 1.),
            foreground: hsla(0., 0., 0.10, 1.),
            muted_foreground: hsla(0., 0., 0.42, 1.),
            caret: hsla(212. / 360., 0.88, 0.44, 1.),
            ring: hsla(212. / 360., 0.88, 0.44, 1.),
            selection: hsla(212. / 360., 0.88, 0.44, 0.28),
            border: hsla(0., 0., 0., 0.14),
            input: hsla(0., 0., 0., 0.04),
            link: hsla(212. / 360., 0.90, 0.42, 1.),
            scrollbar_thumb: hsla(0., 0., 0., 0.24),
            scrollbar_thumb_hover: hsla(0., 0., 0., 0.44),
            font_size: px(16.),
        }
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn update(cx: &mut App, f: impl FnOnce(&mut Self)) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::dark());
        }
        f(cx.global_mut::<Self>());
    }

    pub fn change(mode: ThemeMode, window: Option<&mut Window>, cx: &mut App) {
        let prev_font_size = cx.try_global::<Self>().map(|t| t.font_size).unwrap_or(px(16.));
        let mut next = match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        };
        next.font_size = prev_font_size;
        cx.set_global(next);
        if let Some(window) = window {
            window.refresh();
        }
    }
}

pub(crate) fn init(cx: &mut App) {
    if !cx.has_global::<Theme>() {
        cx.set_global(Theme::dark());
    }
}

static LOCALE: OnceLock<Mutex<String>> = OnceLock::new();

/// Stores the active UI locale tag.
pub fn set_locale(locale: impl Into<String>) {
    let lock = LOCALE.get_or_init(|| Mutex::new(String::from("en")));
    if let Ok(mut guard) = lock.lock() {
        *guard = locale.into();
    }
}

/// Returns the active UI locale tag.
#[allow(dead_code)]
pub fn locale() -> String {
    let lock = LOCALE.get_or_init(|| Mutex::new(String::from("en")));
    lock.lock().map(|g| g.clone()).unwrap_or_else(|_| String::from("en"))
}
