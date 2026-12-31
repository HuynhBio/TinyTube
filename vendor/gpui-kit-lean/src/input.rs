use crate::theme::Theme;
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, InteractiveElement as _,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, RenderOnce, ShapedLine, SharedString,
    StatefulInteractiveElement as _, Style, Styled as _, Subscription, TextAlign, UTF16Selection,
    UnderlineStyle, Window, div, fill, point, prelude::FluentBuilder as _, px, size, svg,
};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation as _;

/// Events emitted by [`InputState`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Change,
    PressEnter { secondary: bool },
    Focus,
    Blur,
}

/// Read-only presentation metadata returned by [`InputState::presentation`].
#[derive(Clone, Debug)]
pub struct InputPresentation {
    placeholder: SharedString,
}

impl InputPresentation {
    pub fn placeholder(&self) -> &SharedString {
        &self.placeholder
    }
}

/// Strips CR/LF characters so single-line shaping never triggers `shape_line`'s
/// newline assertion.
fn sanitize_single_line(s: &str) -> Cow<'_, str> {
    if !s.contains(['\r', '\n']) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut prev_cr = false;
    for ch in s.chars() {
        match ch {
            '\r' => {
                out.push(' ');
                prev_cr = true;
            }
            '\n' => {
                if !prev_cr {
                    out.push(' ');
                }
                prev_cr = false;
            }
            _ => {
                out.push(ch);
                prev_cr = false;
            }
        }
    }
    Cow::Owned(out)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Pure single-line UTF-8 text buffer with grapheme-aware cursor, selection,
/// word movement, UTF-16 conversion, and IME marked range tracking.
#[derive(Debug, Clone, Default)]
struct TextBuffer {
    text: String,
    cursor: usize,
    anchor: usize,
    marked_range: Option<Range<usize>>,
}

impl TextBuffer {
    fn selection_range(&self) -> Range<usize> {
        let a = self.anchor.min(self.cursor).min(self.text.len());
        let b = self.anchor.max(self.cursor).min(self.text.len());
        self.clamp_char_boundary(a)..self.clamp_char_boundary(b)
    }

    fn has_selection(&self) -> bool {
        self.cursor != self.anchor
    }

    fn selected_text(&self) -> &str {
        &self.text[self.selection_range()]
    }

    fn clamp_char_boundary(&self, mut offset: usize) -> usize {
        offset = offset.min(self.text.len());
        while offset > 0 && !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn prev_grapheme(&self, offset: usize) -> usize {
        let offset = self.clamp_char_boundary(offset);
        self.text[..offset]
            .grapheme_indices(true)
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_grapheme(&self, offset: usize) -> usize {
        let offset = self.clamp_char_boundary(offset);
        self.text[offset..]
            .grapheme_indices(true)
            .nth(1)
            .map(|(i, _)| offset + i)
            .unwrap_or(self.text.len())
    }

    fn prev_word(&self, offset: usize) -> usize {
        let mut iter = self.text[..self.clamp_char_boundary(offset)]
            .char_indices()
            .rev()
            .peekable();
        while let Some(&(_, ch)) = iter.peek() {
            if !is_word_char(ch) {
                iter.next();
            } else {
                break;
            }
        }
        let mut last = 0;
        while let Some(&(idx, ch)) = iter.peek() {
            if is_word_char(ch) {
                last = idx;
                iter.next();
            } else {
                return idx + ch.len_utf8();
            }
        }
        last
    }

    fn next_word(&self, offset: usize) -> usize {
        let start = self.clamp_char_boundary(offset);
        let mut iter = self.text[start..].char_indices().peekable();
        while let Some(&(_, ch)) = iter.peek() {
            if !is_word_char(ch) {
                iter.next();
            } else {
                break;
            }
        }
        while let Some(&(rel, ch)) = iter.peek() {
            if is_word_char(ch) {
                iter.next();
            } else {
                return start + rel;
            }
        }
        self.text.len()
    }

    fn word_range_at(&self, offset: usize) -> Range<usize> {
        let offset = self.clamp_char_boundary(offset);
        if self.text.is_empty() {
            return 0..0;
        }
        let mut start = offset;
        for (idx, ch) in self.text[..offset].char_indices().rev() {
            if is_word_char(ch) {
                start = idx;
            } else {
                break;
            }
        }
        let mut end = offset;
        for (rel, ch) in self.text[offset..].char_indices() {
            if is_word_char(ch) {
                end = offset + rel + ch.len_utf8();
            } else {
                break;
            }
        }
        if start == end {
            // Clicked on punctuation or whitespace: select that single grapheme.
            let next = self.next_grapheme(offset);
            if next > offset {
                return offset..next;
            }
            return self.prev_grapheme(offset)..offset;
        }
        start..end
    }

    fn set_text(&mut self, value: &str) {
        let clean = sanitize_single_line(value);
        self.text.clear();
        self.text.push_str(&clean);
        self.cursor = self.text.len();
        self.anchor = self.cursor;
        self.marked_range = None;
    }

    fn set_cursor(&mut self, offset: usize, extend: bool) {
        let offset = self.clamp_char_boundary(offset);
        self.cursor = offset;
        if !extend {
            self.anchor = offset;
        }
    }

    fn set_selection(&mut self, range: Range<usize>) {
        self.anchor = self.clamp_char_boundary(range.start);
        self.cursor = self.clamp_char_boundary(range.end);
    }

    fn replace_range_utf8(&mut self, range: Range<usize>, inserted: &str) {
        let start = self.clamp_char_boundary(range.start);
        let end = self.clamp_char_boundary(range.end).max(start);
        let clean = sanitize_single_line(inserted);
        self.text.replace_range(start..end, &clean);
        let new_cursor = start + clean.len();
        self.cursor = new_cursor;
        self.anchor = new_cursor;
        self.marked_range = None;
    }

    fn insert_text(&mut self, inserted: &str) {
        let range = self.marked_range.clone().unwrap_or_else(|| self.selection_range());
        self.replace_range_utf8(range, inserted);
    }

    fn replace_and_mark_utf16(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_utf16: Option<Range<usize>>,
    ) {
        let replace = range_utf16
            .map(|r| self.utf16_range_to_utf8(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selection_range());
        let start = self.clamp_char_boundary(replace.start);
        let end = self.clamp_char_boundary(replace.end).max(start);
        let clean = sanitize_single_line(new_text);
        self.text.replace_range(start..end, &clean);
        if clean.is_empty() {
            self.marked_range = None;
            self.cursor = start;
            self.anchor = start;
        } else {
            let marked_end = start + clean.len();
            self.marked_range = Some(start..marked_end);
            if let Some(sel) = new_selected_utf16 {
                let rel_start = utf16_to_utf8_in_slice(&clean, sel.start);
                let rel_end = utf16_to_utf8_in_slice(&clean, sel.end);
                self.anchor = start + rel_start;
                self.cursor = start + rel_end;
            } else {
                self.anchor = marked_end;
                self.cursor = marked_end;
            }
        }
    }

    fn unmark(&mut self) {
        self.marked_range = None;
    }

    fn backspace(&mut self, word: bool) -> bool {
        if self.has_selection() {
            let range = self.selection_range();
            self.replace_range_utf8(range, "");
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let from = if word {
            self.prev_word(self.cursor)
        } else {
            self.prev_grapheme(self.cursor)
        };
        self.replace_range_utf8(from..self.cursor, "");
        true
    }

    fn delete(&mut self, word: bool) -> bool {
        if self.has_selection() {
            let range = self.selection_range();
            self.replace_range_utf8(range, "");
            return true;
        }
        if self.cursor >= self.text.len() {
            return false;
        }
        let to = if word {
            self.next_word(self.cursor)
        } else {
            self.next_grapheme(self.cursor)
        };
        self.replace_range_utf8(self.cursor..to, "");
        true
    }

    fn move_left(&mut self, extend: bool, word: bool) {
        if !extend && self.has_selection() && !word {
            let start = self.selection_range().start;
            self.cursor = start;
            self.anchor = start;
            return;
        }
        let target = if word {
            self.prev_word(self.cursor)
        } else {
            self.prev_grapheme(self.cursor)
        };
        self.set_cursor(target, extend);
    }

    fn move_right(&mut self, extend: bool, word: bool) {
        if !extend && self.has_selection() && !word {
            let end = self.selection_range().end;
            self.cursor = end;
            self.anchor = end;
            return;
        }
        let target = if word {
            self.next_word(self.cursor)
        } else {
            self.next_grapheme(self.cursor)
        };
        self.set_cursor(target, extend);
    }

    fn move_home(&mut self, extend: bool) {
        self.set_cursor(0, extend);
    }

    fn move_end(&mut self, extend: bool) {
        self.set_cursor(self.text.len(), extend);
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }

    fn clear(&mut self) -> bool {
        if self.text.is_empty() && self.marked_range.is_none() {
            return false;
        }
        self.text.clear();
        self.cursor = 0;
        self.anchor = 0;
        self.marked_range = None;
        true
    }

    fn utf8_to_utf16(&self, utf8_offset: usize) -> usize {
        let clamped = self.clamp_char_boundary(utf8_offset);
        self.text[..clamped].encode_utf16().count()
    }

    fn utf16_to_utf8(&self, utf16_offset: usize) -> usize {
        utf16_to_utf8_in_slice(&self.text, utf16_offset)
    }

    fn utf8_range_to_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.utf8_to_utf16(range.start)..self.utf8_to_utf16(range.end)
    }

    fn utf16_range_to_utf8(&self, range: Range<usize>) -> Range<usize> {
        let start = self.utf16_to_utf8(range.start);
        let end = self.utf16_to_utf8(range.end);
        start..end.max(start)
    }
}

fn utf16_to_utf8_in_slice(text: &str, utf16_offset: usize) -> usize {
    let mut u16_count = 0;
    for (idx, ch) in text.char_indices() {
        if u16_count >= utf16_offset {
            return idx;
        }
        u16_count += ch.len_utf16();
        if u16_count > utf16_offset {
            return idx;
        }
    }
    text.len()
}

struct InputLineLayout {
    shaped: ShapedLine,
    bounds: Bounds<Pixels>,
    scroll_x: Pixels,
    showing_placeholder: bool,
}

/// Stateful controller for [`Input`].
pub struct InputState {
    buf: TextBuffer,
    value_cache: SharedString,
    placeholder: SharedString,
    focus_handle: FocusHandle,
    disabled: Rc<Cell<bool>>,
    input_bounds: Rc<Cell<Bounds<Pixels>>>,
    scroll_x: Rc<Cell<Pixels>>,
    dragging: Rc<Cell<bool>>,
    last_layout: Rc<RefCell<Option<InputLineLayout>>>,
    _focus_sub: Subscription,
    _blur_sub: Subscription,
}

impl EventEmitter<InputEvent> for InputState {}

impl Focusable for InputState {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl InputState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let focus_sub = cx.on_focus(&focus_handle, window, |_, _, cx| {
            cx.emit(InputEvent::Focus);
            cx.notify();
        });
        let blur_sub = cx.on_blur(&focus_handle, window, |this, _, cx| {
            this.buf.unmark();
            this.dragging.set(false);
            cx.emit(InputEvent::Blur);
            cx.notify();
        });
        Self {
            buf: TextBuffer::default(),
            value_cache: SharedString::default(),
            placeholder: SharedString::default(),
            focus_handle,
            disabled: Rc::new(Cell::new(false)),
            input_bounds: Rc::new(Cell::new(Bounds::default())),
            scroll_x: Rc::new(Cell::new(px(0.))),
            dragging: Rc::new(Cell::new(false)),
            last_layout: Rc::new(RefCell::new(None)),
            _focus_sub: focus_sub,
            _blur_sub: blur_sub,
        }
    }

    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn set_placeholder(
        &mut self,
        text: impl Into<SharedString>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = text.into();
        if self.placeholder != next {
            self.placeholder = next;
            cx.notify();
        }
    }

    pub fn value(&self) -> SharedString {
        self.value_cache.clone()
    }

    pub fn text(&self) -> &str {
        &self.buf.text
    }

    pub fn presentation(&self) -> InputPresentation {
        InputPresentation {
            placeholder: self.placeholder.clone(),
        }
    }

    pub fn input_bounds(&self) -> Bounds<Pixels> {
        self.input_bounds.get()
    }

    pub fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }

    fn sync_cache(&mut self) {
        self.value_cache = SharedString::from(self.buf.text.clone());
    }

    /// Replaces the text value and emits [`InputEvent::Change`] (matching
    /// `gpui-component` so callers using `ignore_search_change` stay in sync).
    pub fn set_value(
        &mut self,
        value: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next: SharedString = value.into();
        self.buf.set_text(next.as_ref());
        self.sync_cache();
        self.scroll_x.set(px(0.));
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.clear() {
            self.sync_cache();
            self.scroll_x.set(px(0.));
            window.notify_text_input_changed(&self.focus_handle);
            cx.emit(InputEvent::Change);
            cx.notify();
        }
    }

    fn handle_key_down(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled.get() {
            return;
        }
        let ks = &ev.keystroke;
        let key = ks.key.as_str();
        let mods = &ks.modifiers;
        let secondary = mods.secondary(cx);
        let word = if cfg!(target_os = "macos") {
            mods.alt
        } else {
            mods.control
        };

        if secondary {
            match key {
                "a" => {
                    self.buf.select_all();
                    window.notify_text_selection_changed(&self.focus_handle);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                "c" => {
                    if self.buf.has_selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.buf.selected_text().to_string(),
                        ));
                    }
                    cx.stop_propagation();
                    return;
                }
                "x" => {
                    if self.buf.has_selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.buf.selected_text().to_string(),
                        ));
                        let range = self.buf.selection_range();
                        self.buf.replace_range_utf8(range, "");
                        self.sync_cache();
                        window.notify_text_input_changed(&self.focus_handle);
                        cx.emit(InputEvent::Change);
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                        self.buf.insert_text(&text);
                        self.sync_cache();
                        window.notify_text_input_changed(&self.focus_handle);
                        cx.emit(InputEvent::Change);
                        cx.notify();
                    }
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }

        match key {
            "enter" => {
                cx.emit(InputEvent::PressEnter { secondary });
                cx.stop_propagation();
            }
            "backspace" => {
                if self.buf.backspace(word) {
                    self.sync_cache();
                    window.notify_text_input_changed(&self.focus_handle);
                    cx.emit(InputEvent::Change);
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "delete" => {
                if self.buf.delete(word) {
                    self.sync_cache();
                    window.notify_text_input_changed(&self.focus_handle);
                    cx.emit(InputEvent::Change);
                    cx.notify();
                }
                cx.stop_propagation();
            }
            "left" => {
                self.buf.move_left(mods.shift, word);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.stop_propagation();
                cx.notify();
            }
            "right" => {
                self.buf.move_right(mods.shift, word);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.stop_propagation();
                cx.notify();
            }
            "home" => {
                self.buf.move_home(mods.shift);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.stop_propagation();
                cx.notify();
            }
            "end" => {
                self.buf.move_end(mods.shift);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.stop_propagation();
                cx.notify();
            }
            _ => {}
        }
    }

    fn index_for_x(&self, x: Pixels) -> usize {
        let borrow = self.last_layout.borrow();
        let Some(layout) = borrow.as_ref() else {
            return self.buf.text.len();
        };
        if layout.showing_placeholder {
            return 0;
        }
        let local_x = (x - layout.bounds.left() + layout.scroll_x).max(px(0.));
        self.buf
            .clamp_char_boundary(layout.shaped.closest_index_for_x(local_x))
    }
}

impl EntityInputHandler for InputState {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.buf.utf16_range_to_utf8(range_utf16);
        *adjusted_range = Some(self.buf.utf8_range_to_utf16(range.clone()));
        Some(self.buf.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.buf.utf8_range_to_utf16(self.buf.selection_range());
        Some(UTF16Selection {
            range,
            reversed: self.buf.cursor < self.buf.anchor,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.buf
            .marked_range
            .clone()
            .map(|r| self.buf.utf8_range_to_utf16(r))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.buf.marked_range.take().is_some() {
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled.get() {
            return;
        }
        let range = range_utf16
            .map(|r| self.buf.utf16_range_to_utf8(r))
            .or_else(|| self.buf.marked_range.clone())
            .unwrap_or_else(|| self.buf.selection_range());
        self.buf.replace_range_utf8(range, text);
        self.sync_cache();
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled.get() {
            return;
        }
        self.buf
            .replace_and_mark_utf16(range_utf16, new_text, new_selected_range_utf16);
        self.sync_cache();
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Change);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let borrow = self.last_layout.borrow();
        let layout = borrow.as_ref()?;
        if layout.showing_placeholder {
            return Some(Bounds::new(
                element_bounds.origin,
                size(px(2.), element_bounds.size.height),
            ));
        }
        let range = self.buf.utf16_range_to_utf8(range_utf16);
        let start_x = layout.shaped.x_for_index(range.start) - layout.scroll_x;
        let end_x = layout.shaped.x_for_index(range.end) - layout.scroll_x;
        Some(Bounds::new(
            point(element_bounds.left() + start_x, element_bounds.top()),
            size((end_x - start_x).max(px(1.)), element_bounds.size.height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let utf8 = self.index_for_x(point.x);
        Some(self.buf.utf8_to_utf16(utf8))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.buf.utf16_range_to_utf8(range_utf16);
        self.buf.set_selection(range);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.buf.utf8_to_utf16(self.buf.text.len()))
    }

    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        !self.disabled.get()
    }
}

/// Single-line text input element bound to an [`InputState`].
#[derive(IntoElement)]
pub struct Input {
    state: Entity<InputState>,
    appearance: bool,
    cleanable: bool,
    disabled: bool,
}

impl Input {
    #[must_use]
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            appearance: true,
            cleanable: false,
            disabled: false,
        }
    }

    #[must_use]
    pub fn appearance(mut self, appearance: bool) -> Self {
        self.appearance = appearance;
        self
    }

    #[must_use]
    pub fn cleanable(mut self, cleanable: bool) -> Self {
        self.cleanable = cleanable;
        self
    }

    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for Input {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::global(cx);
        let ring_color = theme.ring;
        let border_color = theme.border;
        let input_bg = theme.input;
        let clear_color = theme.muted_foreground;
        let clear_hover = theme.foreground;
        let (focus_handle, is_empty, disabled_cell) = {
            let st = self.state.read(cx);
            (
                st.focus_handle.clone(),
                st.buf.text.is_empty(),
                st.disabled.clone(),
            )
        };
        disabled_cell.set(self.disabled);
        let focused = focus_handle.is_focused(window);
        let show_clear = self.cleanable && !self.disabled && !is_empty;

        let clear_id = self.state.entity_id();
        let clear_state = self.state.clone();
        let clear_focus = focus_handle.clone();

        let key_state = self.state.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .when(self.appearance, |d| {
                d.px_2p5()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if focused { ring_color } else { border_color })
                    .bg(input_bg)
            })
            .when(self.disabled, |d| d.opacity(0.6))
            .track_focus(&focus_handle)
            .when(!self.disabled, |d| d.cursor_text())
            .on_key_down(move |ev, window, cx| {
                key_state.update(cx, |st, cx| st.handle_key_down(ev, window, cx));
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(InputTextElement {
                        state: self.state,
                        disabled: self.disabled,
                    }),
            )
            .when(show_clear, |d| {
                d.child(
                    div()
                        .id(("input-clear", clear_id))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size_5()
                        .rounded_full()
                        .cursor_pointer()
                        .text_color(clear_color)
                        .hover(move |s| s.text_color(clear_hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            clear_state.update(cx, |st, cx| st.clear(window, cx));
                            window.focus(&clear_focus, cx);
                        })
                        .child(
                            svg()
                                .path("icons/x.svg")
                                .size_3p5()
                                .flex_none()
                                .text_color(clear_color),
                        ),
                )
            })
    }
}

struct InputTextElement {
    state: Entity<InputState>,
    disabled: bool,
}

impl IntoElement for InputTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

struct InputTextPrepaint {
    hitbox: Hitbox,
    shaped: ShapedLine,
    scroll_x: Pixels,
    line_height: Pixels,
    showing_placeholder: bool,
}

impl Element for InputTextElement {
    type RequestLayoutState = Pixels;
    type PrepaintState = InputTextPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let line_height = window.pixel_snap(window.line_height());
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = line_height.into();
        style.min_size.width = px(0.).into();
        (window.request_layout(style, None, cx), line_height)
    }

    fn prepaint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        line_height: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let theme = Theme::global(cx);
        let (text, placeholder, cursor, marked_range, bounds_cell, scroll_cell, layout_cell) = {
            let st = self.state.read(cx);
            (
                st.value_cache.clone(),
                st.placeholder.clone(),
                st.buf.cursor,
                st.buf.marked_range.clone(),
                st.input_bounds.clone(),
                st.scroll_x.clone(),
                st.last_layout.clone(),
            )
        };
        bounds_cell.set(bounds);

        let showing_placeholder = text.is_empty();
        let (display_text, runs) = if showing_placeholder {
            let mut ph_style = text_style.clone();
            ph_style.color = theme.muted_foreground;
            let clean = sanitize_single_line(placeholder.as_ref());
            let shared: SharedString = match clean {
                Cow::Borrowed(_) => placeholder,
                Cow::Owned(s) => s.into(),
            };
            let run = ph_style.to_run(shared.len());
            (shared, vec![run])
        } else if let Some(marked) = marked_range {
            let mut runs = Vec::with_capacity(3);
            let m_start = marked.start.min(text.len());
            let m_end = marked.end.min(text.len()).max(m_start);
            if m_start > 0 {
                runs.push(text_style.to_run(m_start));
            }
            if m_end > m_start {
                let mut run = text_style.to_run(m_end - m_start);
                run.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(text_style.color),
                    wavy: false,
                });
                runs.push(run);
            }
            if m_end < text.len() {
                runs.push(text_style.to_run(text.len() - m_end));
            }
            (text, runs)
        } else {
            let run = text_style.to_run(text.len());
            (text, vec![run])
        };

        let shaped = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let mut scroll_x = scroll_cell.get();
        let visible_w = bounds.size.width.max(px(0.));
        if showing_placeholder {
            scroll_x = px(0.);
        } else {
            let caret_x = shaped.x_for_index(cursor);
            let pad = px(2.);
            if caret_x - scroll_x > visible_w - pad {
                scroll_x = (caret_x - visible_w + pad).max(px(0.));
            }
            if caret_x - scroll_x < px(0.) {
                scroll_x = caret_x.max(px(0.));
            }
            let max_scroll = (shaped.width() - visible_w + pad).max(px(0.));
            scroll_x = scroll_x.clamp(px(0.), max_scroll);
        }
        scroll_cell.set(scroll_x);

        *layout_cell.borrow_mut() = Some(InputLineLayout {
            shaped: shaped.clone(),
            bounds,
            scroll_x,
            showing_placeholder,
        });

        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        InputTextPrepaint {
            hitbox,
            shaped,
            scroll_x,
            line_height: *line_height,
            showing_placeholder,
        }
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = Theme::global(cx);
        let selection_color = theme.selection;
        let caret_color = theme.caret;
        let (focus_handle, selection, cursor, dragging_cell) = {
            let st = self.state.read(cx);
            (
                st.focus_handle.clone(),
                st.buf.selection_range(),
                st.buf.cursor,
                st.dragging.clone(),
            )
        };
        let focused = focus_handle.is_focused(window);

        if !self.disabled {
            window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        }
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.state.clone()),
            cx,
        );

        let origin = point(bounds.left() - prepaint.scroll_x, bounds.top());
        let line_height = prepaint.line_height;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused && !prepaint.showing_placeholder && !selection.is_empty() {
                let start_x = prepaint.shaped.x_for_index(selection.start);
                let end_x = prepaint.shaped.x_for_index(selection.end);
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x + start_x, bounds.top()),
                        size((end_x - start_x).max(px(0.)), line_height),
                    ),
                    selection_color,
                ));
            }
            let _ = prepaint.shaped.paint(
                origin,
                line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            if focused && !self.disabled && selection.is_empty() {
                let caret_x = if prepaint.showing_placeholder {
                    px(0.)
                } else {
                    prepaint.shaped.x_for_index(cursor)
                };
                window.paint_quad(fill(
                    Bounds::new(
                        point(origin.x + caret_x, bounds.top() + px(1.)),
                        size(px(1.5), (line_height - px(2.)).max(px(1.))),
                    ),
                    caret_color,
                ));
            }
        });

        if self.disabled {
            return;
        }

        let hitbox = prepaint.hitbox.clone();
        let state_down = self.state.clone();
        let focus_down = focus_handle;
        let drag_down = dragging_cell.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || ev.button != MouseButton::Left || !hitbox.is_hovered(window) {
                return;
            }
            window.focus(&focus_down, cx);
            state_down.update(cx, |st, cx| {
                let idx = st.index_for_x(ev.position.x);
                match ev.click_count {
                    1 => {
                        st.buf.set_cursor(idx, ev.modifiers.shift);
                        drag_down.set(true);
                    }
                    2 => {
                        let range = st.buf.word_range_at(idx);
                        st.buf.set_selection(range);
                        drag_down.set(false);
                    }
                    _ => {
                        st.buf.select_all();
                        drag_down.set(false);
                    }
                }
                window.notify_text_selection_changed(&st.focus_handle);
                cx.notify();
            });
            cx.stop_propagation();
        });

        let state_move = self.state.clone();
        let drag_move = dragging_cell.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() || !drag_move.get() {
                return;
            }
            if ev.pressed_button != Some(MouseButton::Left) {
                drag_move.set(false);
                return;
            }
            state_move.update(cx, |st, cx| {
                let idx = st.index_for_x(ev.position.x);
                if st.buf.cursor != idx {
                    st.buf.set_cursor(idx, true);
                    window.notify_text_selection_changed(&st.focus_handle);
                    cx.notify();
                }
            });
            cx.stop_propagation();
        });

        let drag_up = dragging_cell;
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, _| {
            if phase.bubble() && ev.button == MouseButton::Left {
                drag_up.set(false);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_edits_utf8_and_vietnamese_graphemes() {
        let mut buf = TextBuffer::default();
        // Precomposed Vietnamese + combining sequence (e + U+0301) + ZWJ emoji.
        buf.insert_text("Việt");
        assert_eq!(buf.text, "Việt");
        assert_eq!(buf.cursor, "Việt".len());

        buf.move_left(false, false);
        assert_eq!(&buf.text[..buf.cursor], "Việ");
        buf.move_left(false, false);
        assert_eq!(&buf.text[..buf.cursor], "Vi");

        // Insert combining acute accent as a single grapheme cluster "e\u{0301}".
        buf.set_text("ae\u{0301}b");
        buf.move_left(false, false);
        assert_eq!(&buf.text[..buf.cursor], "ae\u{0301}");
        assert!(buf.backspace(false));
        assert_eq!(buf.text, "ab");

        buf.set_text("a👍b");
        buf.move_left(false, false);
        assert!(buf.backspace(false));
        assert_eq!(buf.text, "ab");
    }

    #[test]
    fn buffer_selection_replace_select_all_delete_and_clear() {
        let mut buf = TextBuffer::default();
        buf.set_text("hello world");
        buf.move_home(false);
        buf.move_right(true, true);
        assert_eq!(buf.selected_text(), "hello");

        buf.insert_text("hi");
        assert_eq!(buf.text, "hi world");
        assert_eq!(buf.cursor, 2);
        assert!(!buf.has_selection());

        assert!(buf.delete(false));
        assert_eq!(buf.text, "hiworld");
        assert!(buf.delete(true));
        assert_eq!(buf.text, "hi");

        buf.select_all();
        assert_eq!(buf.selected_text(), "hi");
        assert!(buf.clear());
        assert_eq!(buf.text, "");
        assert!(!buf.clear());
    }

    #[test]
    fn buffer_sanitizes_newlines_and_converts_utf16() {
        let mut buf = TextBuffer::default();
        buf.insert_text("foo\r\nbar\nbaz");
        assert_eq!(buf.text, "foo bar baz");

        buf.set_text("a😀b");
        assert_eq!(buf.utf8_to_utf16("a😀".len()), 3);
        assert_eq!(buf.utf16_to_utf8(3), "a😀".len());
        // Mid-surrogate offset clamps safely to char boundary.
        assert_eq!(buf.utf16_to_utf8(2), 1);
    }

    #[test]
    fn buffer_ime_mark_replace_and_unmark() {
        let mut buf = TextBuffer::default();
        buf.set_text("hi ");
        buf.replace_and_mark_utf16(None, "tie", None);
        assert_eq!(buf.text, "hi tie");
        assert_eq!(buf.marked_range, Some(3..6));

        buf.replace_and_mark_utf16(None, "tiếng", Some(5..5));
        assert_eq!(buf.text, "hi tiếng");
        assert_eq!(buf.marked_range, Some(3.."hi tiếng".len()));
        buf.unmark();
        assert_eq!(buf.marked_range, None);
    }

    #[test]
    fn buffer_utf16_range_normalizes_reversed_and_out_of_bounds() {
        let mut buf = TextBuffer::default();
        buf.set_text("hello");
        assert_eq!(buf.utf16_range_to_utf8(5..2), 5..5);
        assert_eq!(&buf.text[buf.utf16_range_to_utf8(5..2)], "");
        assert_eq!(buf.utf16_range_to_utf8(2..100), 2..5);
        assert_eq!(buf.utf16_range_to_utf8(100..200), 5..5);

        buf.set_text("a😀b");
        assert_eq!(buf.utf16_range_to_utf8(3..1), 5..5);
        assert_eq!(&buf.text[buf.utf16_range_to_utf8(3..1)], "");
        assert_eq!(buf.utf16_range_to_utf8(0..99), 0..buf.text.len());
    }
}
