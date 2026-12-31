use crate::theme::Theme;
use gpui::{
    App, Bounds, ClickEvent, ClipboardItem, ContentMask, CursorStyle, Element, ElementId,
    Global, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    InteractiveElement as _, IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseClickEvent,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement as _, Pixels, Point,
    RenderOnce, SharedString, SharedUri, Styled as _, StyledImage as _, TextAlign, TextOverflow, TextRun,
    TruncateFrom, UnderlineStyle, WhiteSpace, Window, WindowId, WrappedLine, div, fill, img,
    point, px, size,
};
use smallvec::SmallVec;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

struct ActiveTextSelection {
    owner: ElementId,
    text: SharedString,
    anchor: usize,
    cursor: usize,
    dragging: bool,
    drag_origin: Point<Pixels>,
}

impl ActiveTextSelection {
    fn range(&self) -> Range<usize> {
        let len = self.text.len();
        let start = clamp_char_boundary(&self.text, self.anchor.min(self.cursor).min(len));
        let end = clamp_char_boundary(&self.text, self.anchor.max(self.cursor).min(len));
        start..end
    }
}

#[derive(Default)]
struct TextSelectionState {
    by_window: HashMap<WindowId, ActiveTextSelection>,
}

impl Global for TextSelectionState {}

pub(crate) fn init(cx: &mut App) {
    if !cx.has_global::<TextSelectionState>() {
        cx.set_global(TextSelectionState::default());
    }
}

/// Global handle to the active text selection in a window.
pub struct TextSelection;

impl TextSelection {
    pub fn selected_text(window: &Window, cx: &App) -> String {
        let wid = window.window_handle().window_id();
        cx.try_global::<TextSelectionState>()
            .and_then(|s| s.by_window.get(&wid))
            .map(|sel| sel.text[sel.range()].to_string())
            .unwrap_or_default()
    }

    pub fn end(window: &mut Window, cx: &mut App) {
        let wid = window.window_handle().window_id();
        if cx.has_global::<TextSelectionState>()
            && cx.global_mut::<TextSelectionState>().by_window.remove(&wid).is_some()
        {
            window.refresh();
        }
    }
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    let offset = clamp_char_boundary(text, offset);
    if text.is_empty() {
        return 0..0;
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = offset;
    for (i, c) in text[..offset].char_indices().rev() {
        if is_word(c) {
            start = i;
        } else {
            break;
        }
    }
    let mut end = offset;
    for (rel, c) in text[offset..].char_indices() {
        if is_word(c) {
            end = offset + rel + c.len_utf8();
        } else {
            break;
        }
    }
    if start == end {
        let next = text[offset..]
            .char_indices()
            .nth(1)
            .map(|(i, _)| offset + i)
            .unwrap_or(text.len());
        offset..next
    } else {
        start..end
    }
}

struct WrappedTextCache {
    lines: SmallVec<[WrappedLine; 1]>,
    line_height: Pixels,
    size: gpui::Size<Pixels>,
    full_text: SharedString,
    painted_len: usize,
}

fn measure_wrapped_text(
    full_text: &SharedString,
    runs: &[TextRun],
    window: &mut Window,
    cx: &mut App,
    known_width: Option<Pixels>,
    available_width: gpui::AvailableSpace,
) -> WrappedTextCache {
    let text_style = window.text_style();
    let font_size = text_style.font_size.to_pixels(window.rem_size());
    let line_height = window.pixel_snap(
        text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size()),
    );
    let wrap_width = if text_style.white_space == WhiteSpace::Normal {
        known_width.or(match available_width {
            gpui::AvailableSpace::Definite(x) => Some(x),
            _ => None,
        })
    } else {
        None
    };

    let (truncate_width, truncation_affix, truncate_from) =
        if let Some(overflow) = text_style.text_overflow.clone() {
            let width = known_width.or(match available_width {
                gpui::AvailableSpace::Definite(x) => match text_style.line_clamp {
                    Some(max_lines) => Some(x * max_lines as f32),
                    None => Some(x),
                },
                _ => None,
            });
            match overflow {
                TextOverflow::Truncate(s) => (width, s, TruncateFrom::End),
                TextOverflow::TruncateStart(s) => (width, s, TruncateFrom::Start),
                TextOverflow::TruncateMiddle(s) => (width, s, TruncateFrom::Middle),
            }
        } else {
            (None, SharedString::from(""), TruncateFrom::End)
        };

    let (shaped_text, shaped_runs) = if let Some(max_w) = truncate_width {
        let mut line_wrapper = cx.text_system().line_wrapper(text_style.font(), font_size);
        let (t, r) = if let Some(max_lines) = text_style.line_clamp
            && let Some(ww) = wrap_width
        {
            line_wrapper.truncate_wrapped_line(
                full_text.clone(),
                ww,
                max_lines,
                &truncation_affix,
                runs,
                truncate_from,
            )
        } else if let Ok(unclipped) = window
            .text_system()
            .shape_text(full_text.clone(), font_size, runs, None, None)
            && unclipped
                .iter()
                .all(|line| line.size(line_height).width <= max_w)
        {
            (full_text.clone(), Cow::Borrowed(runs))
        } else {
            line_wrapper.truncate_line(
                full_text.clone(),
                max_w,
                &truncation_affix,
                runs,
                truncate_from,
            )
        };
        (t, r)
    } else {
        (full_text.clone(), Cow::Borrowed(runs))
    };

    let painted_len = shaped_text.len();
    let lines = window
        .text_system()
        .shape_text(
            shaped_text,
            font_size,
            &shaped_runs,
            wrap_width,
            text_style.line_clamp,
        )
        .unwrap_or_default();

    let mut total_size = size(px(0.), px(0.));
    for line in &lines {
        let ls = line.size(line_height);
        total_size.width = total_size.width.max(ls.width);
        total_size.height += ls.height;
    }

    WrappedTextCache {
        lines,
        line_height,
        size: total_size,
        full_text: full_text.clone(),
        painted_len,
    }
}

fn index_for_position(cache: &WrappedTextCache, bounds: Bounds<Pixels>, pos: Point<Pixels>) -> usize {
    if cache.lines.is_empty() {
        return 0;
    }
    if pos.y < bounds.top() {
        return 0;
    }
    let mut line_origin = bounds.origin;
    let mut line_start_ix = 0usize;
    for line in &cache.lines {
        let h = line.size(cache.line_height).height;
        let line_bottom = line_origin.y + h;
        if pos.y > line_bottom {
            line_origin.y = line_bottom;
            line_start_ix += line.len() + 1;
        } else {
            let local = pos - line_origin;
            let rel = line.closest_index_for_position(local, cache.line_height).unwrap_or(0);
            return clamp_char_boundary(&cache.full_text, (line_start_ix + rel).min(cache.painted_len));
        }
    }
    clamp_char_boundary(&cache.full_text, line_start_ix.saturating_sub(1).min(cache.painted_len))
}

fn paint_selection_highlight(
    cache: &WrappedTextCache,
    bounds: Bounds<Pixels>,
    sel: Range<usize>,
    color: gpui::Hsla,
    window: &mut Window,
) {
    if sel.is_empty() {
        return;
    }
    let sel_start = sel.start.min(cache.painted_len);
    let sel_end = sel.end.min(cache.painted_len);
    if sel_start >= sel_end {
        return;
    }
    let mut line_origin = bounds.origin;
    let mut line_start_ix = 0usize;
    for line in &cache.lines {
        let line_end_ix = line_start_ix + line.len();
        let ov_start = sel_start.max(line_start_ix);
        let ov_end = sel_end.min(line_end_ix);
        if ov_start < ov_end {
            let local_start = ov_start - line_start_ix;
            let local_end = ov_end - line_start_ix;
            let mut seg_start = 0usize;
            let mut row_ix = 0usize;
            let seg_ends = line
                .wrap_boundaries
                .iter()
                .filter_map(|wb| {
                    line.unwrapped_layout
                        .runs
                        .get(wb.run_ix)
                        .and_then(|r| r.glyphs.get(wb.glyph_ix))
                        .map(|g| g.index)
                })
                .chain([line.len()]);
            for seg_end in seg_ends {
                let rs = local_start.max(seg_start);
                let re = local_end.min(seg_end);
                if rs < re {
                    let row_x0 = line.unwrapped_layout.x_for_index(seg_start);
                    let x0 = line.unwrapped_layout.x_for_index(rs) - row_x0;
                    let x1 = line.unwrapped_layout.x_for_index(re) - row_x0;
                    let y = line_origin.y + cache.line_height * row_ix as f32;
                    window.paint_quad(fill(
                        Bounds::new(
                            point(line_origin.x + x0, y),
                            size((x1 - x0).max(px(1.)), cache.line_height),
                        ),
                        color,
                    ));
                }
                seg_start = seg_end;
                row_ix += 1;
            }
        }
        line_origin.y += line.size(cache.line_height).height;
        line_start_ix = line_end_ix + 1;
    }
}

fn paint_wrapped_lines(
    cache: &WrappedTextCache,
    bounds: Bounds<Pixels>,
    align: TextAlign,
    window: &mut Window,
    cx: &mut App,
) {
    let mut origin = bounds.origin;
    for line in &cache.lines {
        let _ = line.paint(origin, cache.line_height, align, Some(bounds), window, cx);
        origin.y += line.size(cache.line_height).height;
    }
}

struct SegmentHit {
    bounds: Bounds<Pixels>,
    hitbox: Hitbox,
    base_offset: usize,
    cache: Rc<WrappedTextCache>,
}

struct SelectionTarget {
    owner: ElementId,
    text: SharedString,
    base_offset: usize,
    is_primary: bool,
    seg_hits: Option<Rc<RefCell<Vec<SegmentHit>>>>,
}

fn nearest_segment_index(hits: &[SegmentHit], pos: Point<Pixels>) -> Option<usize> {
    if hits.is_empty() {
        return None;
    }
    if let Some(hit) = hits.iter().find(|h| h.bounds.contains(&pos)) {
        return Some(hit.base_offset + index_for_position(&hit.cache, hit.bounds, pos));
    }
    let best = hits.iter().min_by(|a, b| {
        let dy_a = if pos.y < a.bounds.top() {
            f32::from(a.bounds.top() - pos.y)
        } else if pos.y > a.bounds.bottom() {
            f32::from(pos.y - a.bounds.bottom())
        } else {
            0.0
        };
        let dy_b = if pos.y < b.bounds.top() {
            f32::from(b.bounds.top() - pos.y)
        } else if pos.y > b.bounds.bottom() {
            f32::from(pos.y - b.bounds.bottom())
        } else {
            0.0
        };
        let dx_a = if pos.x < a.bounds.left() {
            f32::from(a.bounds.left() - pos.x)
        } else if pos.x > a.bounds.right() {
            f32::from(pos.x - a.bounds.right())
        } else {
            0.0
        };
        let dx_b = if pos.x < b.bounds.left() {
            f32::from(b.bounds.left() - pos.x)
        } else if pos.x > b.bounds.right() {
            f32::from(pos.x - b.bounds.right())
        } else {
            0.0
        };
        dy_a.total_cmp(&dy_b).then_with(|| dx_a.total_cmp(&dx_b))
    })?;
    Some(best.base_offset + index_for_position(&best.cache, best.bounds, pos))
}

fn install_selection_handlers(
    target: SelectionTarget,
    cache: Rc<WrappedTextCache>,
    bounds: Bounds<Pixels>,
    hitbox: Hitbox,
    link_ranges: Option<Rc<Vec<(Range<usize>, SharedString)>>>,
    on_link_click: Option<Rc<dyn Fn(&str, &ClickEvent, &mut Window, &mut App)>>,
    last_down: Rc<RefCell<Option<(MouseDownEvent, Option<usize>)>>>,
    window: &mut Window,
    cx: &mut App,
) {
    let owner = target.owner;
    let selection_text = target.text;
    let base_offset = target.base_offset;
    let is_primary = target.is_primary;
    let seg_hits = target.seg_hits;

    let wid = window.window_handle().window_id();
    let is_owner = cx
        .try_global::<TextSelectionState>()
        .and_then(|s| s.by_window.get(&wid))
        .is_some_and(|s| s.owner == owner);
    let has_own_selection = cx
        .try_global::<TextSelectionState>()
        .and_then(|s| s.by_window.get(&wid))
        .is_some_and(|s| s.owner == owner && !s.range().is_empty());

    // Ctrl/Cmd+C copies the active selection (registered once per selection owner).
    if is_primary && has_own_selection {
        let copy_id = owner.clone();
        window.on_key_event(move |ev: &KeyDownEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            if ev.keystroke.modifiers.secondary(cx) && ev.keystroke.key == "c" {
                let wid = window.window_handle().window_id();
                let copied = cx
                    .try_global::<TextSelectionState>()
                    .and_then(|s| s.by_window.get(&wid))
                    .filter(|s| s.owner == copy_id)
                    .map(|s| s.text[s.range()].to_string())
                    .filter(|t| !t.is_empty());
                if let Some(selected) = copied {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected));
                    cx.stop_propagation();
                }
            }
        });
    }

    let id_down = owner.clone();
    let text_down = selection_text;
    let cache_down = cache.clone();
    let hitbox_down = hitbox.clone();
    let links_down = link_ranges.clone();
    let last_down_rec = last_down.clone();
    let seg_hits_down = seg_hits.clone();
    window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
        if !phase.bubble() {
            return;
        }
        let wid = window.window_handle().window_id();
        if !hitbox_down.is_hovered(window) {
            if is_primary && ev.button == MouseButton::Left && is_owner {
                let any_seg_hovered = seg_hits_down
                    .as_ref()
                    .is_some_and(|hits| hits.borrow().iter().any(|h| h.hitbox.is_hovered(window)));
                if !any_seg_hovered && cx.has_global::<TextSelectionState>() {
                    let state = cx.global_mut::<TextSelectionState>();
                    if state.by_window.get(&wid).is_some_and(|s| s.owner == id_down) {
                        state.by_window.remove(&wid);
                        window.refresh();
                    }
                }
            }
            return;
        }
        let local_idx = index_for_position(&cache_down, bounds, ev.position);
        let global_idx = base_offset + local_idx;
        let link_idx = links_down
            .as_ref()
            .and_then(|ls| ls.iter().position(|(r, _)| r.contains(&local_idx)));
        if matches!(ev.button, MouseButton::Left | MouseButton::Middle) {
            *last_down_rec.borrow_mut() = Some((ev.clone(), link_idx));
        }
        if ev.button != MouseButton::Left {
            return;
        }
        if !cx.has_global::<TextSelectionState>() {
            cx.set_global(TextSelectionState::default());
        }
        let state = cx.global_mut::<TextSelectionState>();
        match ev.click_count {
            1 => {
                // Keep anchor ready; highlight only begins once pointer drags past 3px
                // so normal clicks on cards or links still fire cleanly.
                state.by_window.insert(
                    wid,
                    ActiveTextSelection {
                        owner: id_down.clone(),
                        text: text_down.clone(),
                        anchor: global_idx,
                        cursor: global_idx,
                        dragging: true,
                        drag_origin: ev.position,
                    },
                );
            }
            2 => {
                let r = word_range_at(&text_down, global_idx);
                state.by_window.insert(
                    wid,
                    ActiveTextSelection {
                        owner: id_down.clone(),
                        text: text_down.clone(),
                        anchor: r.start,
                        cursor: r.end,
                        dragging: false,
                        drag_origin: ev.position,
                    },
                );
                window.refresh();
            }
            _ => {
                state.by_window.insert(
                    wid,
                    ActiveTextSelection {
                        owner: id_down.clone(),
                        text: text_down.clone(),
                        anchor: 0,
                        cursor: text_down.len(),
                        dragging: false,
                        drag_origin: ev.position,
                    },
                );
                window.refresh();
            }
        }
    });

    if is_primary {
        let id_move = owner.clone();
        let cache_move = cache.clone();
        let seg_hits_move = seg_hits;
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            let wid = window.window_handle().window_id();
            if !cx.has_global::<TextSelectionState>() {
                return;
            }
            let state = cx.global_mut::<TextSelectionState>();
            let Some(sel) = state.by_window.get_mut(&wid) else {
                return;
            };
            if sel.owner != id_move || !sel.dragging {
                return;
            }
            if ev.pressed_button != Some(MouseButton::Left) {
                sel.dragging = false;
                return;
            }
            if (ev.position - sel.drag_origin).magnitude() < 3. && sel.anchor == sel.cursor {
                return;
            }
            let next_idx = if let Some(hits) = &seg_hits_move {
                nearest_segment_index(&hits.borrow(), ev.position)
            } else {
                Some(base_offset + index_for_position(&cache_move, bounds, ev.position))
            };
            if let Some(idx) = next_idx
                && sel.cursor != idx
            {
                sel.cursor = idx;
                cx.stop_propagation();
                window.refresh();
            }
        });
    }

    let id_up = owner;
    let links_up = link_ranges;
    let cache_up = cache;
    window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
        if !phase.bubble() {
            return;
        }
        let wid = window.window_handle().window_id();
        let mut had_drag_selection = false;
        if cx.has_global::<TextSelectionState>() {
            let state = cx.global_mut::<TextSelectionState>();
            if let Some(sel) = state.by_window.get_mut(&wid) {
                if sel.owner == id_up && ev.button == MouseButton::Left {
                    had_drag_selection = !sel.range().is_empty();
                    if is_primary && sel.dragging {
                        sel.dragging = false;
                        if !had_drag_selection {
                            state.by_window.remove(&wid);
                        }
                    }
                }
            }
        }
        let pending_down = if matches!(ev.button, MouseButton::Left | MouseButton::Middle) {
            last_down.borrow_mut().take()
        } else {
            None
        };
        if !had_drag_selection
            && hitbox.is_hovered(window)
            && let Some((down, Some(down_link_idx))) = pending_down
            && down.button == ev.button
            && let Some(links) = &links_up
            && let Some(callback) = &on_link_click
        {
            let up_idx = index_for_position(&cache_up, bounds, ev.position);
            if let Some((range, url)) = links.get(down_link_idx)
                && range.contains(&up_idx)
            {
                let click = ClickEvent::Mouse(MouseClickEvent {
                    down,
                    up: ev.clone(),
                });
                callback(url.as_ref(), &click, window, cx);
            }
        }
    });
}

/// Selectable plain text element matching `gpui_kit::base::SelectableText`.
pub struct SelectableText {
    id: ElementId,
    text: SharedString,
}

impl SelectableText {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

impl IntoElement for SelectableText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

pub struct SelectableLayoutState(Rc<RefCell<Option<Rc<WrappedTextCache>>>>);

pub struct SelectablePrepaint {
    cache: Rc<WrappedTextCache>,
    hitbox: Hitbox,
    last_down: Rc<RefCell<Option<(MouseDownEvent, Option<usize>)>>>,
}

impl Element for SelectableText {
    type RequestLayoutState = SelectableLayoutState;
    type PrepaintState = SelectablePrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let slot: Rc<RefCell<Option<Rc<WrappedTextCache>>>> = Rc::new(RefCell::new(None));
        let slot_measure = slot.clone();
        let text = self.text.clone();
        let layout_id = window.request_measured_layout(
            Default::default(),
            move |known, available, window, cx| {
                let text_style = window.text_style();
                let runs = [text_style.to_run(text.len())];
                let cache = Rc::new(measure_wrapped_text(
                    &text,
                    &runs,
                    window,
                    cx,
                    known.width,
                    available.width,
                ));
                let sz = cache.size;
                *slot_measure.borrow_mut() = Some(cache);
                sz
            },
        );
        (layout_id, SelectableLayoutState(slot))
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let last_down = window.with_element_state(
            global_id.expect("SelectableText always has an ElementId"),
            |existing: Option<Rc<RefCell<Option<(MouseDownEvent, Option<usize>)>>>>, _| {
                let v = existing.unwrap_or_default();
                (v.clone(), v)
            },
        );
        let cache = state.0.borrow().clone().unwrap_or_else(|| {
            let text_style = window.text_style();
            let runs = [text_style.to_run(self.text.len())];
            Rc::new(measure_wrapped_text(
                &self.text,
                &runs,
                window,
                cx,
                Some(bounds.size.width),
                gpui::AvailableSpace::Definite(bounds.size.width),
            ))
        });
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        SelectablePrepaint {
            cache,
            hitbox,
            last_down,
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
        let selection_color = Theme::global(cx).selection;
        let wid = window.window_handle().window_id();
        let active_sel = cx
            .try_global::<TextSelectionState>()
            .and_then(|s| s.by_window.get(&wid))
            .filter(|s| s.owner == self.id)
            .map(|s| s.range())
            .filter(|r| !r.is_empty());
        let text_align = window.text_style().text_align;

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(sel) = active_sel {
                paint_selection_highlight(&prepaint.cache, bounds, sel, selection_color, window);
            }
            paint_wrapped_lines(&prepaint.cache, bounds, text_align, window, cx);
        });

        install_selection_handlers(
            SelectionTarget {
                owner: self.id.clone(),
                text: self.text.clone(),
                base_offset: 0,
                is_primary: true,
                seg_hits: None,
            },
            prepaint.cache.clone(),
            bounds,
            prepaint.hitbox.clone(),
            None,
            None,
            prepaint.last_down.clone(),
            window,
            cx,
        );
    }
}

/// Parsed inline span produced by [`parse_markdown`].
#[derive(Debug, Clone, PartialEq)]
pub enum MdSpan {
    Text(String),
    Link { label: String, url: String },
    Image { src: String, alt: String, width: f32, height: f32 },
    Break,
}

fn push_text(out: &mut Vec<MdSpan>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(MdSpan::Text(last)) = out.last_mut() {
        last.push_str(s);
    } else {
        out.push(MdSpan::Text(s.to_string()));
    }
}

fn push_char(out: &mut Vec<MdSpan>, c: char) {
    if let Some(MdSpan::Text(last)) = out.last_mut() {
        last.push(c);
    } else {
        out.push(MdSpan::Text(c.to_string()));
    }
}

fn parse_img_tag(input: &str) -> Option<(MdSpan, usize)> {
    if !input.starts_with("<img") {
        return None;
    }
    let after = input.as_bytes().get(4).copied()?;
    if !after.is_ascii_whitespace() {
        return None;
    }
    let close = input.find('>')?;
    let inner = input[4..close].trim_end_matches('/').trim();
    let mut src = String::new();
    let mut alt = String::new();
    let mut width = 18.0_f32;
    let mut height = 18.0_f32;

    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
            i += 1;
        }
        let name = &inner[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if name.is_empty() || bytes.get(i) != Some(&b'=') {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if let Some(&q @ (b'"' | b'\'')) = bytes.get(i) {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != q {
                i += 1;
            }
            let v = &inner[start..i];
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            &inner[start..i]
        };
        match name.to_ascii_lowercase().as_str() {
            "src" => src = val.to_string(),
            "alt" => alt = val.to_string(),
            "width" => {
                if let Ok(w) = val.parse::<f32>() {
                    width = w.max(1.);
                }
            }
            "height" => {
                if let Ok(h) = val.parse::<f32>() {
                    height = h.max(1.);
                }
            }
            _ => {}
        }
    }
    if src.is_empty() {
        return None;
    }
    Some((
        MdSpan::Image {
            src,
            alt,
            width,
            height,
        },
        close + 1,
    ))
}

fn parse_link(input: &str) -> Option<(MdSpan, usize)> {
    if !input.starts_with('[') {
        return None;
    }
    let bytes = input.as_bytes();
    let mut i = 1;
    let mut label = String::new();
    let mut found_close = false;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_punctuation() {
            label.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        if bytes[i] == b']' {
            found_close = true;
            i += 1;
            break;
        }
        let ch = input[i..].chars().next()?;
        label.push(ch);
        i += ch.len_utf8();
    }
    if !found_close || bytes.get(i) != Some(&b'(') {
        return None;
    }
    i += 1;
    let (url, consumed) = if bytes.get(i) == Some(&b'<') {
        i += 1;
        let url_start = i;
        let rel_gt = input[i..].find('>')?;
        let url = &input[url_start..i + rel_gt];
        i += rel_gt + 1;
        if bytes.get(i) != Some(&b')') {
            return None;
        }
        (url, i + 1)
    } else {
        let url_start = i;
        let mut depth = 0usize;
        let mut end = None;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => {
                    depth += 1;
                    i += 1;
                }
                b')' => {
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                    depth -= 1;
                    i += 1;
                }
                _ => {
                    i += input[i..].chars().next()?.len_utf8();
                }
            }
        }
        let url_end = end?;
        (&input[url_start..url_end], url_end + 1)
    };
    Some((
        MdSpan::Link {
            label,
            url: url.to_string(),
        },
        consumed,
    ))
}

/// Parses the subset of Markdown produced by TinyTube's `to_markdown` and
/// emoji replacement: backslash escapes, `[label](<url>)` / `[label](url)`,
/// inline `<img ... />`, and line breaks (`"  \n"`, `"\r\n"`, `"\n"`).
pub fn parse_markdown(input: &str) -> Vec<MdSpan> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(MdSpan::Break);
            }
            b'\n' => {
                // Trim the two trailing spaces inserted by `to_markdown` for hard line breaks.
                if let Some(MdSpan::Text(last)) = out.last_mut() {
                    if last.ends_with("  ") {
                        last.truncate(last.len() - 2);
                        if last.is_empty() {
                            out.pop();
                        }
                    }
                }
                out.push(MdSpan::Break);
                i += 1;
            }
            b'\\' if i + 1 < bytes.len() && bytes[i + 1].is_ascii_punctuation() => {
                push_char(&mut out, bytes[i + 1] as char);
                i += 2;
            }
            b'[' => {
                if let Some((span, consumed)) = parse_link(&input[i..]) {
                    out.push(span);
                    i += consumed;
                } else {
                    push_char(&mut out, '[');
                    i += 1;
                }
            }
            b'<' => {
                if let Some((span, consumed)) = parse_img_tag(&input[i..]) {
                    out.push(span);
                    i += consumed;
                } else {
                    push_char(&mut out, '<');
                    i += 1;
                }
            }
            _ => {
                let ch = input[i..].chars().next().expect("valid UTF-8 char");
                let start = i;
                i += ch.len_utf8();
                while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n' | b'\\' | b'[' | b'<') {
                    i += 1;
                }
                push_text(&mut out, &input[start..i]);
            }
        }
    }
    out
}

/// Lightweight Markdown view matching `gpui_kit::base::TextView`.
#[derive(IntoElement)]
pub struct TextView {
    id: ElementId,
    markdown: SharedString,
    selectable: bool,
    on_link_click: Option<Rc<dyn Fn(&str, &ClickEvent, &mut Window, &mut App)>>,
}

impl TextView {
    #[must_use]
    pub fn markdown(id: impl Into<ElementId>, markdown: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            markdown: markdown.into(),
            selectable: false,
            on_link_click: None,
        }
    }

    #[must_use]
    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    #[must_use]
    pub fn on_link_click(
        mut self,
        listener: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_link_click = Some(Rc::new(listener));
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
struct RichSegment {
    base_range: Range<usize>,
    links: Vec<(Range<usize>, SharedString)>,
}

#[derive(Debug, Clone, PartialEq)]
enum InlineLayoutItem {
    Text { seg_idx: usize },
    Image { src: String, width: f32, height: f32 },
}

#[derive(Debug, Clone, PartialEq)]
struct FlattenedRichText {
    plain_text: String,
    segments: Vec<RichSegment>,
    lines: Vec<Vec<InlineLayoutItem>>,
}

fn word_chunk_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut chunk_start = 0usize;
    let mut seen_ws = false;
    for (idx, ch) in text.char_indices() {
        let ws = ch.is_whitespace();
        if seen_ws && !ws && idx > chunk_start {
            ranges.push(chunk_start..idx);
            chunk_start = idx;
            seen_ws = false;
        } else if ws {
            seen_ws = true;
        }
    }
    if chunk_start < text.len() {
        ranges.push(chunk_start..text.len());
    }
    ranges
}

/// Flattens parsed Markdown spans into one shared `plain_text` buffer while
/// splitting render segments at inline `<img>`, line-break, and word boundaries
/// so inline emoji rows wrap smoothly while sharing a single selection owner.
fn flatten_markdown_segments(spans: &[MdSpan]) -> FlattenedRichText {
    let mut plain_text = String::new();
    let mut segments = Vec::new();
    let mut lines: Vec<Vec<InlineLayoutItem>> = vec![Vec::new()];

    let mut open_start: Option<usize> = None;
    let mut cur_links: Vec<(Range<usize>, SharedString)> = Vec::new();

    let flush = |plain_text: &str,
                 segments: &mut Vec<RichSegment>,
                 lines: &mut [Vec<InlineLayoutItem>],
                 open_start: &mut Option<usize>,
                 cur_links: &mut Vec<(Range<usize>, SharedString)>| {
        if let Some(start) = open_start.take() {
            let end = plain_text.len();
            if end > start {
                for chunk in word_chunk_ranges(&plain_text[start..end]) {
                    let abs_start = start + chunk.start;
                    let abs_end = start + chunk.end;
                    let chunk_links = cur_links
                        .iter()
                        .filter_map(|(r, url)| {
                            let ls = r.start.max(chunk.start);
                            let le = r.end.min(chunk.end);
                            (le > ls).then(|| ((ls - chunk.start)..(le - chunk.start), url.clone()))
                        })
                        .collect();
                    let seg_idx = segments.len();
                    segments.push(RichSegment {
                        base_range: abs_start..abs_end,
                        links: chunk_links,
                    });
                    if let Some(line) = lines.last_mut() {
                        line.push(InlineLayoutItem::Text { seg_idx });
                    }
                }
            }
            cur_links.clear();
        }
    };

    for span in spans {
        match span {
            MdSpan::Text(t) => {
                if !t.is_empty() {
                    if open_start.is_none() {
                        open_start = Some(plain_text.len());
                    }
                    plain_text.push_str(t);
                }
            }
            MdSpan::Link { label, url } => {
                if !label.is_empty() {
                    let start = *open_start.get_or_insert(plain_text.len());
                    let rel_start = plain_text.len() - start;
                    plain_text.push_str(label);
                    let rel_end = plain_text.len() - start;
                    cur_links.push((rel_start..rel_end, SharedString::from(url.as_str())));
                }
            }
            MdSpan::Image {
                src,
                width,
                height,
                ..
            } => {
                flush(&plain_text, &mut segments, &mut lines, &mut open_start, &mut cur_links);
                if let Some(line) = lines.last_mut() {
                    line.push(InlineLayoutItem::Image {
                        src: src.clone(),
                        width: *width,
                        height: *height,
                    });
                }
            }
            MdSpan::Break => {
                flush(&plain_text, &mut segments, &mut lines, &mut open_start, &mut cur_links);
                plain_text.push('\n');
                lines.push(Vec::new());
            }
        }
    }
    flush(&plain_text, &mut segments, &mut lines, &mut open_start, &mut cur_links);

    FlattenedRichText {
        plain_text,
        segments,
        lines,
    }
}

impl RenderOnce for TextView {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let spans = parse_markdown(self.markdown.as_ref());
        let has_images = spans.iter().any(|s| matches!(s, MdSpan::Image { .. }));
        if !has_images {
            let mut plain = String::with_capacity(self.markdown.len());
            let mut links = Vec::new();
            for span in spans {
                match span {
                    MdSpan::Text(t) => plain.push_str(&t),
                    MdSpan::Link { label, url } => {
                        let start = plain.len();
                        plain.push_str(&label);
                        let end = plain.len();
                        if end > start {
                            links.push((start..end, SharedString::from(url)));
                        }
                    }
                    MdSpan::Break => plain.push('\n'),
                    MdSpan::Image { .. } => {}
                }
            }
            let text = SharedString::from(plain);
            return RichTextElement {
                id: self.id.clone(),
                selection_owner: self.id,
                selection_text: text.clone(),
                base_offset: 0,
                is_primary: true,
                seg_hits: None,
                text,
                links: Rc::new(links),
                selectable: self.selectable,
                on_link_click: self.on_link_click,
            }
            .into_any_element();
        }

        // Inline channel emojis present: flatten into one shared plain-text buffer
        // with one selection owner, splitting only at `<img>` and line-break boundaries.
        let flattened = flatten_markdown_segments(&spans);
        let shared_plain = SharedString::from(flattened.plain_text);
        let seg_hits: Rc<RefCell<Vec<SegmentHit>>> =
            Rc::new(RefCell::new(Vec::with_capacity(flattened.segments.len())));
        let owner_id = self.id;
        let on_link_click = self.on_link_click;
        let selectable = self.selectable;
        let mut col = div().id(owner_id.clone()).flex().flex_col().w_full();
        let mut img_ix = 0usize;
        let mut primary_assigned = false;

        for line_items in flattened.lines {
            let mut row = div().flex().flex_wrap().items_center().w_full();
            if line_items.is_empty() {
                row = row.child(div().h(px(14.)));
            }
            for item in line_items {
                match item {
                    InlineLayoutItem::Text { seg_idx } => {
                        let seg = &flattened.segments[seg_idx];
                        let seg_text = SharedString::from(
                            shared_plain[seg.base_range.clone()].to_string(),
                        );
                        let is_primary = !primary_assigned;
                        primary_assigned = true;
                        row = row.child(RichTextElement {
                            id: ElementId::from(("rt-seg", seg_idx)),
                            selection_owner: owner_id.clone(),
                            selection_text: shared_plain.clone(),
                            base_offset: seg.base_range.start,
                            is_primary,
                            seg_hits: Some(seg_hits.clone()),
                            text: seg_text,
                            links: Rc::new(seg.links.clone()),
                            selectable,
                            on_link_click: on_link_click.clone(),
                        });
                    }
                    InlineLayoutItem::Image { src, width, height } => {
                        let img_id = ElementId::from(("rt-img", img_ix));
                        img_ix += 1;
                        row = row.child(
                            img(SharedUri::from(src))
                                .id(img_id)
                                .w(px(width))
                                .h(px(height))
                                .flex_none()
                                .object_fit(ObjectFit::Contain),
                        );
                    }
                }
            }
            col = col.child(row);
        }
        col.into_any_element()
    }
}

struct RichTextElement {
    id: ElementId,
    selection_owner: ElementId,
    selection_text: SharedString,
    base_offset: usize,
    is_primary: bool,
    seg_hits: Option<Rc<RefCell<Vec<SegmentHit>>>>,
    text: SharedString,
    links: Rc<Vec<(Range<usize>, SharedString)>>,
    selectable: bool,
    on_link_click: Option<Rc<dyn Fn(&str, &ClickEvent, &mut Window, &mut App)>>,
}

impl IntoElement for RichTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

fn build_link_runs(
    text_len: usize,
    base_style: &gpui::TextStyle,
    links: &[(Range<usize>, SharedString)],
    link_color: gpui::Hsla,
    hovered_link: Option<usize>,
) -> Vec<TextRun> {
    let mut runs = Vec::with_capacity(links.len() * 2 + 1);
    let mut cursor = 0usize;
    for (idx, (range, _)) in links.iter().enumerate() {
        let start = range.start.min(text_len).max(cursor);
        let end = range.end.min(text_len).max(start);
        if start > cursor {
            runs.push(base_style.to_run(start - cursor));
        }
        if end > start {
            let mut run = base_style.to_run(end - start);
            run.color = link_color;
            if hovered_link == Some(idx) {
                run.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(link_color),
                    wavy: false,
                });
            }
            runs.push(run);
        }
        cursor = end;
    }
    if cursor < text_len {
        runs.push(base_style.to_run(text_len - cursor));
    }
    runs
}

struct RichTextState {
    hovered_link: Option<usize>,
    last_down: Rc<RefCell<Option<(MouseDownEvent, Option<usize>)>>>,
}

impl Default for RichTextState {
    fn default() -> Self {
        Self {
            hovered_link: None,
            last_down: Rc::new(RefCell::new(None)),
        }
    }
}

pub struct RichTextPrepaint {
    cache: Rc<WrappedTextCache>,
    hitbox: Hitbox,
    hovered_link: Rc<RefCell<Option<usize>>>,
    last_down: Rc<RefCell<Option<(MouseDownEvent, Option<usize>)>>>,
}

impl Element for RichTextElement {
    type RequestLayoutState = Rc<RefCell<Option<Rc<WrappedTextCache>>>>;
    type PrepaintState = RichTextPrepaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let hovered_link = window.with_element_state(
            global_id.expect("RichTextElement always has an ElementId"),
            |existing: Option<Rc<RefCell<RichTextState>>>, _| {
                let st = existing.unwrap_or_default();
                let h = st.borrow().hovered_link;
                (h, st)
            },
        );
        let link_color = Theme::global(cx).link;
        let text = self.text.clone();
        let links = self.links.clone();
        let slot: Rc<RefCell<Option<Rc<WrappedTextCache>>>> = Rc::new(RefCell::new(None));
        let slot_measure = slot.clone();
        let layout_id = window.request_measured_layout(
            Default::default(),
            move |known, available, window, cx| {
                let base_style = window.text_style();
                let runs = build_link_runs(text.len(), &base_style, &links, link_color, hovered_link);
                let cache = Rc::new(measure_wrapped_text(
                    &text,
                    &runs,
                    window,
                    cx,
                    known.width,
                    available.width,
                ));
                let sz = cache.size;
                *slot_measure.borrow_mut() = Some(cache);
                sz
            },
        );
        (layout_id, slot)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (hovered_cell, last_down) = window.with_element_state(
            global_id.expect("RichTextElement always has an ElementId"),
            |existing: Option<Rc<RefCell<RichTextState>>>, _| {
                let st = existing.unwrap_or_default();
                let ld = st.borrow().last_down.clone();
                let cell = Rc::new(RefCell::new(st.borrow().hovered_link));
                ((cell, ld), st)
            },
        );
        let link_color = Theme::global(cx).link;
        let cache = state.borrow().clone().unwrap_or_else(|| {
            let base_style = window.text_style();
            let runs = build_link_runs(
                self.text.len(),
                &base_style,
                &self.links,
                link_color,
                *hovered_cell.borrow(),
            );
            Rc::new(measure_wrapped_text(
                &self.text,
                &runs,
                window,
                cx,
                Some(bounds.size.width),
                gpui::AvailableSpace::Definite(bounds.size.width),
            ))
        });
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        RichTextPrepaint {
            cache,
            hitbox,
            hovered_link: hovered_cell,
            last_down,
        }
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let selection_color = Theme::global(cx).selection;
        let wid = window.window_handle().window_id();
        let active_sel = if self.selectable {
            let seg_end = self.base_offset + self.text.len();
            cx.try_global::<TextSelectionState>()
                .and_then(|s| s.by_window.get(&wid))
                .filter(|s| s.owner == self.selection_owner)
                .map(|s| {
                    let r = s.range();
                    let ls = r.start.max(self.base_offset).min(seg_end) - self.base_offset;
                    let le = r.end.max(self.base_offset).min(seg_end) - self.base_offset;
                    ls..le
                })
                .filter(|r| !r.is_empty())
        } else {
            None
        };
        if let Some(hits) = &self.seg_hits {
            hits.borrow_mut().push(SegmentHit {
                bounds,
                hitbox: prepaint.hitbox.clone(),
                base_offset: self.base_offset,
                cache: prepaint.cache.clone(),
            });
        }
        let text_align = window.text_style().text_align;

        let hovered = *prepaint.hovered_link.borrow();
        if hovered.is_some() {
            window.set_cursor_style(CursorStyle::PointingHand, &prepaint.hitbox);
        } else if self.selectable {
            window.set_cursor_style(CursorStyle::IBeam, &prepaint.hitbox);
        }

        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(sel) = active_sel {
                paint_selection_highlight(&prepaint.cache, bounds, sel, selection_color, window);
            }
            paint_wrapped_lines(&prepaint.cache, bounds, text_align, window, cx);
        });

        let state_rc = window.with_element_state(
            global_id.expect("RichTextElement always has an ElementId"),
            |existing: Option<Rc<RefCell<RichTextState>>>, _| {
                let st = existing.unwrap_or_default();
                (st.clone(), st)
            },
        );

        let links_hover = self.links.clone();
        let cache_hover = prepaint.cache.clone();
        let hitbox_hover = prepaint.hitbox.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, _| {
            if !phase.bubble() {
                return;
            }
            let next_hover = if hitbox_hover.is_hovered(window) {
                let idx = index_for_position(&cache_hover, bounds, ev.position);
                links_hover.iter().position(|(r, _)| r.contains(&idx))
            } else {
                None
            };
            let mut st = state_rc.borrow_mut();
            if st.hovered_link != next_hover {
                st.hovered_link = next_hover;
                window.refresh();
            }
        });

        if self.selectable {
            install_selection_handlers(
                SelectionTarget {
                    owner: self.selection_owner.clone(),
                    text: self.selection_text.clone(),
                    base_offset: self.base_offset,
                    is_primary: self.is_primary,
                    seg_hits: self.seg_hits.clone(),
                },
                prepaint.cache.clone(),
                bounds,
                prepaint.hitbox.clone(),
                Some(self.links.clone()),
                self.on_link_click.clone(),
                prepaint.last_down.clone(),
                window,
                cx,
            );
        } else if let Some(callback) = self.on_link_click.clone() {
            let hitbox_down = prepaint.hitbox.clone();
            let cache_down = prepaint.cache.clone();
            let links_down = self.links.clone();
            let last_down = prepaint.last_down.clone();
            let last_down_up = last_down.clone();
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, _| {
                if !phase.bubble()
                    || !matches!(ev.button, MouseButton::Left | MouseButton::Middle)
                    || !hitbox_down.is_hovered(window)
                {
                    return;
                }
                let idx = index_for_position(&cache_down, bounds, ev.position);
                let link_idx = links_down.iter().position(|(r, _)| r.contains(&idx));
                *last_down.borrow_mut() = Some((ev.clone(), link_idx));
            });
            let hitbox_up = prepaint.hitbox.clone();
            let cache_up = prepaint.cache.clone();
            let links_up = self.links.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if !phase.bubble() || !matches!(ev.button, MouseButton::Left | MouseButton::Middle)
                {
                    return;
                }
                let pending_down = last_down_up.borrow_mut().take();
                if !hitbox_up.is_hovered(window) {
                    return;
                }
                if let Some((down, Some(link_idx))) = pending_down
                    && down.button == ev.button
                {
                    let up_idx = index_for_position(&cache_up, bounds, ev.position);
                    if let Some((range, url)) = links_up.get(link_idx)
                        && range.contains(&up_idx)
                    {
                        let click = ClickEvent::Mouse(MouseClickEvent {
                            down,
                            up: ev.clone(),
                        });
                        callback(url.as_ref(), &click, window, cx);
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_escaped_links_and_hard_breaks() {
        let md = r"Watch [\[this\]](<https://www.youtube.com/watch?v=_0do0jAoJt8>) at [1\:23](st-time:83)  
[\#Playlist](<https://www.youtube.com/playlist?list=PLExample>)";
        let spans = parse_markdown(md);
        assert_eq!(
            spans,
            vec![
                MdSpan::Text("Watch ".into()),
                MdSpan::Link {
                    label: "[this]".into(),
                    url: "https://www.youtube.com/watch?v=_0do0jAoJt8".into(),
                },
                MdSpan::Text(" at ".into()),
                MdSpan::Link {
                    label: "1:23".into(),
                    url: "st-time:83".into(),
                },
                MdSpan::Break,
                MdSpan::Link {
                    label: "#Playlist".into(),
                    url: "https://www.youtube.com/playlist?list=PLExample".into(),
                },
            ]
        );
    }

    #[test]
    fn parses_inline_emoji_img_and_escapes() {
        let md = r#"Cool \\ \[not a link\] <img src="https://yt3.ggpht.com/e1.png" alt="cat" width="18" height="18" />!"#;
        let spans = parse_markdown(md);
        assert_eq!(
            spans,
            vec![
                MdSpan::Text(r"Cool \ [not a link] ".into()),
                MdSpan::Image {
                    src: "https://yt3.ggpht.com/e1.png".into(),
                    alt: "cat".into(),
                    width: 18.0,
                    height: 18.0,
                },
                MdSpan::Text("!".into()),
            ]
        );
    }

    #[test]
    fn parses_plain_links_crlf_and_malformed_tokens() {
        let md = "A [bare](https://example.com/a(1))\r\n[broken <img alt='x'>";
        let spans = parse_markdown(md);
        assert_eq!(
            spans,
            vec![
                MdSpan::Text("A ".into()),
                MdSpan::Link {
                    label: "bare".into(),
                    url: "https://example.com/a(1)".into(),
                },
                MdSpan::Break,
                MdSpan::Text("[broken <img alt='x'>".into()),
            ]
        );
    }

    #[test]
    fn flattens_multi_segment_text_links_and_inline_emojis() {
        let md = r#"Hello [click here](https://example.com) <img src="https://yt3.ggpht.com/e.png" alt="cat" width="18" height="18" /> bye!
Line [two](st-time:42)"#;
        let spans = parse_markdown(md);
        let flat = flatten_markdown_segments(&spans);

        assert_eq!(flat.plain_text, "Hello click here  bye!\nLine two");
        let seg_slices: Vec<&str> = flat
            .segments
            .iter()
            .map(|s| &flat.plain_text[s.base_range.clone()])
            .collect();
        assert_eq!(
            seg_slices,
            vec!["Hello ", "click ", "here ", " ", "bye!", "Line ", "two"]
        );

        // Both halves of the multi-word link retain exact chunk-relative link ranges.
        assert!(flat.segments[0].links.is_empty());
        assert_eq!(flat.segments[1].links, vec![(0..6, SharedString::from("https://example.com"))]);
        assert_eq!(flat.segments[2].links, vec![(0..4, SharedString::from("https://example.com"))]);
        assert!(flat.segments[3].links.is_empty());
        assert!(flat.segments[4].links.is_empty());
        assert!(flat.segments[5].links.is_empty());
        assert_eq!(flat.segments[6].links, vec![(0..3, SharedString::from("st-time:42"))]);

        // Every segment's base_range stays aligned with the single flattened string.
        assert_eq!(flat.segments[1].base_range, 6..12);
        assert_eq!(flat.segments[2].base_range, 12..17);
        assert_eq!(flat.segments[3].base_range, 17..18);
        assert_eq!(flat.segments[4].base_range, 18..22);
        assert_eq!(flat.segments[5].base_range, 23..28);
        assert_eq!(flat.segments[6].base_range, 28..31);
        assert_eq!(&flat.plain_text[6..27], "click here  bye!\nLine");

        assert_eq!(flat.lines.len(), 2);
        assert_eq!(flat.lines[0].len(), 6);
        assert!(matches!(flat.lines[0][0], InlineLayoutItem::Text { seg_idx: 0 }));
        assert!(matches!(flat.lines[0][1], InlineLayoutItem::Text { seg_idx: 1 }));
        assert!(matches!(flat.lines[0][2], InlineLayoutItem::Text { seg_idx: 2 }));
        assert!(matches!(flat.lines[0][3], InlineLayoutItem::Image { .. }));
        assert!(matches!(flat.lines[0][4], InlineLayoutItem::Text { seg_idx: 3 }));
        assert!(matches!(flat.lines[0][5], InlineLayoutItem::Text { seg_idx: 4 }));
        assert_eq!(flat.lines[1].len(), 2);
        assert!(matches!(flat.lines[1][0], InlineLayoutItem::Text { seg_idx: 5 }));
        assert!(matches!(flat.lines[1][1], InlineLayoutItem::Text { seg_idx: 6 }));
    }
}
