//! Lean local replacement for `gpui-kit`, built directly on `gpui-pre` and
//! `gpui-pre-platform` with only the primitives TinyTube uses.

pub use gpui::*;
pub use gpui_platform::application;

mod input;
mod scroll;
mod text;
mod theme;
mod tooltip;

/// Embedded Lucide SVG icon subset extracted for TinyTube.
pub mod assets {
    use gpui::{AssetSource, SharedString};
    use std::borrow::Cow;

    include!(concat!(env!("OUT_DIR"), "/icons.rs"));

    /// Asset source containing the 164 Lucide SVGs referenced by TinyTube.
    pub struct AllAssets;

    impl AssetSource for AllAssets {
        fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
            let found = ICONS
                .binary_search_by_key(&path, |(name, _)| *name)
                .ok()
                .map(|idx| Cow::Borrowed(ICONS[idx].1));
            Ok(found)
        }

        fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
            let items = ICON_PATHS
                .iter()
                .filter(|p| path.is_empty() || p.starts_with(path))
                .map(|p| SharedString::from(*p))
                .collect();
            Ok(items)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn loads_search_icon_and_lists_all_icons() {
            let bytes = AllAssets
                .load("icons/search.svg")
                .expect("load must succeed")
                .expect("search.svg must exist");
            let text = std::str::from_utf8(&bytes).expect("svg must be UTF-8");
            assert!(text.trim_start().starts_with("<svg"), "unexpected svg header: {text:.40}");

            let listed = AllAssets.list("icons").expect("list must succeed");
            assert_eq!(listed.len(), 164, "expected all 164 extracted icons");
            assert!(listed.iter().any(|p| p.as_ref() == "icons/search.svg"));
            assert!(AllAssets.load("icons/does-not-exist.svg").unwrap().is_none());
        }
    }
}

/// Minimal text selection and Markdown text components matching `gpui_kit::base`.
pub mod base {
    pub use crate::text::{SelectableText, TextSelection, TextView};
}

/// Minimal component subset matching `gpui_kit::component`.
pub mod component {
    pub use crate::theme::{Theme, ThemeMode, set_locale};

    pub mod input {
        pub use crate::input::{Input, InputEvent, InputPresentation, InputState};
    }

    pub mod scroll {
        pub use crate::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
    }

    pub mod tooltip {
        pub use crate::tooltip::Tooltip;
    }
}

/// Thin root wrapper keeping `window.rem_size()` aligned with `Theme::font_size`
/// and painting `Theme::background` (transparent when synced by TinyTube).
struct Root<V> {
    view: Entity<V>,
}

impl<V: 'static + Render> Render for Root<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::Theme::global(cx);
        let rem = theme.font_size;
        if rem > px(0.) && (f32::from(window.rem_size()) - f32::from(rem)).abs() > 0.01 {
            window.set_rem_size(rem);
        }
        div()
            .size_full()
            .bg(theme.background)
            .child(self.view.clone())
    }
}

/// Initializes globals required by `gpui-kit-lean` components.
pub fn init(cx: &mut App) {
    theme::init(cx);
    text::init(cx);
}

/// Opens a window whose content view is wrapped in [`Root`], returning both
/// the window handle and the inner view entity created by `build`.
pub fn open_window<V: 'static + Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> anyhow::Result<(AnyWindowHandle, Entity<V>)> {
    if !cx.has_global::<theme::Theme>() {
        init(cx);
    }
    let mut created: Option<Entity<V>> = None;
    let handle = cx.open_window(options, |window, cx| {
        let view = build(window, cx);
        created = Some(view.clone());
        cx.new(|_| Root { view })
    })?;
    let view = created.expect("open_window build closure must run");
    Ok((handle.into(), view))
}
