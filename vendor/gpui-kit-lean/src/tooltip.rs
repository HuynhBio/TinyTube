use crate::theme::Theme;
use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, Window, div,
};

/// Lightweight floating tooltip matching `gpui_kit::component::tooltip::Tooltip`.
pub struct Tooltip {
    text: SharedString,
    max_w: Option<Pixels>,
}

impl Tooltip {
    #[must_use]
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            max_w: None,
        }
    }

    #[must_use]
    pub fn max_w(mut self, width: Pixels) -> Self {
        self.max_w = Some(width);
        self
    }

    pub fn build(self, _window: &mut Window, cx: &mut App) -> AnyView {
        cx.new(|_| self).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::global(cx);
        let mut el = div()
            .px_2p5()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_xs()
            .text_color(theme.popover_foreground)
            .shadow_md();
        if let Some(max_w) = self.max_w {
            el = el.max_w(max_w);
        }
        el.child(self.text.clone())
    }
}
