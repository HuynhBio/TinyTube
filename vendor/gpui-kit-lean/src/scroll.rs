use crate::theme::Theme;
use gpui::{
    App, Bounds, Corners, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Size, Style,
    UniformListScrollHandle, Window, fill, point, px, quad, relative, size, transparent_black,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const TRACK_WIDTH: f32 = 12.;
const THUMB_WIDTH_IDLE: f32 = 6.;
const THUMB_WIDTH_ACTIVE: f32 = 8.;
const THUMB_MARGIN_RIGHT: f32 = 2.;
const MIN_THUMB_HEIGHT: f32 = 28.;
const HIDE_AFTER_SCROLL: Duration = Duration::from_millis(900);

/// Controls when the scrollbar thumb is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollbarMode {
    #[default]
    Hover,
    Always,
}

/// Dyn-compatible abstraction over GPUI scroll handles.
pub trait ScrollbarHandle: 'static {
    fn offset(&self) -> Point<Pixels>;
    fn set_offset(&self, point: Point<Pixels>);
    fn content_size(&self) -> Size<Pixels>;
    fn viewport_bounds(&self) -> Bounds<Pixels>;
    fn is_dragging(&self) -> bool {
        false
    }
}

impl ScrollbarHandle for ScrollHandle {
    fn offset(&self) -> Point<Pixels> {
        ScrollHandle::offset(self)
    }

    fn set_offset(&self, point: Point<Pixels>) {
        ScrollHandle::set_offset(self, point);
    }

    fn content_size(&self) -> Size<Pixels> {
        let viewport = self.bounds().size;
        let max = self.max_offset();
        size(viewport.width + max.x.max(px(0.)), viewport.height + max.y.max(px(0.)))
    }

    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.bounds()
    }
}

impl ScrollbarHandle for ListState {
    fn offset(&self) -> Point<Pixels> {
        self.scroll_px_offset_for_scrollbar()
    }

    fn set_offset(&self, point: Point<Pixels>) {
        self.set_offset_from_scrollbar(point);
    }

    fn content_size(&self) -> Size<Pixels> {
        let viewport = ListState::viewport_bounds(self).size;
        let max = self.max_offset_for_scrollbar();
        size(viewport.width + max.x.max(px(0.)), viewport.height + max.y.max(px(0.)))
    }

    fn viewport_bounds(&self) -> Bounds<Pixels> {
        ListState::viewport_bounds(self)
    }

    fn is_dragging(&self) -> bool {
        ListState::is_scrollbar_dragging(self)
    }
}

impl ScrollbarHandle for UniformListScrollHandle {
    fn offset(&self) -> Point<Pixels> {
        self.0.borrow().base_handle.offset()
    }

    fn set_offset(&self, point: Point<Pixels>) {
        self.0.borrow().base_handle.set_offset(point);
    }

    fn content_size(&self) -> Size<Pixels> {
        let state = self.0.borrow();
        if let Some(item_size) = state.last_item_size {
            item_size.contents
        } else {
            let viewport = state.base_handle.bounds().size;
            let max = state.base_handle.max_offset();
            size(
                viewport.width + max.x.max(px(0.)),
                viewport.height + max.y.max(px(0.)),
            )
        }
    }

    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().base_handle.bounds()
    }
}

#[derive(Default)]
struct DragState {
    dragging: bool,
    drag_start_y: Pixels,
    drag_start_offset_y: Pixels,
    hovered: bool,
    last_offset_y: Pixels,
    last_scroll_at: Option<Instant>,
}

struct Geometry {
    track_bounds: Bounds<Pixels>,
    thumb_bounds: Bounds<Pixels>,
    viewport_h: Pixels,
    max_offset_y: Pixels,
    track_travel: Pixels,
}

/// Vertical overlay scrollbar that supports `ScrollHandle`, `ListState`, and
/// `UniformListScrollHandle`.
pub struct Scrollbar {
    id: ElementId,
    handle: Rc<dyn ScrollbarHandle>,
    mode: ScrollbarMode,
    viewport_from_layout: bool,
}

impl Scrollbar {
    #[must_use]
    pub fn vertical(handle: &(impl ScrollbarHandle + Clone + 'static)) -> Self {
        Self {
            id: ElementId::from("scrollbar"),
            handle: Rc::new(handle.clone()),
            mode: ScrollbarMode::Hover,
            viewport_from_layout: false,
        }
    }

    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    #[must_use]
    pub fn mode(mut self, mode: ScrollbarMode) -> Self {
        self.mode = mode;
        self
    }

    #[must_use]
    pub fn viewport_from_layout(mut self) -> Self {
        self.viewport_from_layout = true;
        self
    }

    fn geometry(&self, layout_bounds: Bounds<Pixels>, offset_y: Pixels) -> Option<Geometry> {
        let viewport = if self.viewport_from_layout {
            layout_bounds
        } else {
            self.handle.viewport_bounds()
        };
        let viewport_h = viewport.size.height;
        let content_h = self.handle.content_size().height;
        let max_offset_y = (content_h - viewport_h).max(px(0.));
        if viewport_h <= px(1.) || max_offset_y <= px(0.5) {
            return None;
        }
        let ratio = (f32::from(viewport_h) / f32::from(content_h)).clamp(0.0, 1.0);
        let thumb_h = (viewport_h * ratio).max(px(MIN_THUMB_HEIGHT)).min(viewport_h);
        let track_travel = (viewport_h - thumb_h).max(px(0.));
        let progress = if max_offset_y > px(0.) {
            (-f32::from(offset_y) / f32::from(max_offset_y)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let track_w = px(TRACK_WIDTH);
        let track_bounds = Bounds::new(
            point(viewport.right() - track_w, viewport.top()),
            size(track_w, viewport_h),
        );
        let thumb_bounds = Bounds::new(
            point(viewport.right() - track_w, viewport.top() + track_travel * progress),
            size(track_w, thumb_h),
        );
        Some(Geometry {
            track_bounds,
            thumb_bounds,
            viewport_h,
            max_offset_y,
            track_travel,
        })
    }
}

impl IntoElement for Scrollbar {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

pub struct ScrollbarPrepaint {
    state: Rc<RefCell<DragState>>,
    geometry: Option<Geometry>,
    hitbox: Option<Hitbox>,
}

impl Element for Scrollbar {
    type RequestLayoutState = ();
    type PrepaintState = ScrollbarPrepaint;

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
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let state = window.with_element_state(
            global_id.expect("Scrollbar always has an ElementId"),
            |existing: Option<Rc<RefCell<DragState>>>, _| {
                let s = existing.unwrap_or_default();
                (s.clone(), s)
            },
        );
        let offset_y = self.handle.offset().y;
        {
            let mut st = state.borrow_mut();
            if (f32::from(offset_y) - f32::from(st.last_offset_y)).abs() > 0.5 {
                st.last_offset_y = offset_y;
                st.last_scroll_at = Some(Instant::now());
            }
        }
        let geometry = self.geometry(bounds, offset_y);
        let hitbox = geometry
            .as_ref()
            .map(|g| window.insert_hitbox(g.track_bounds, HitboxBehavior::Normal));
        ScrollbarPrepaint {
            state,
            geometry,
            hitbox,
        }
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (Some(geom), Some(hitbox)) = (prepaint.geometry.take(), prepaint.hitbox.take()) else {
            return;
        };
        let state = prepaint.state.clone();
        let st_snapshot = state.borrow();
        let hovered = st_snapshot.hovered || hitbox.is_hovered(window);
        let dragging = st_snapshot.dragging || self.handle.is_dragging();
        let recently_scrolled = st_snapshot
            .last_scroll_at
            .is_some_and(|t| t.elapsed() < HIDE_AFTER_SCROLL);
        drop(st_snapshot);

        let visible = matches!(self.mode, ScrollbarMode::Always)
            || hovered
            || dragging
            || recently_scrolled;

        if visible {
            let theme = Theme::global(cx);
            let active = hovered || dragging;
            let width = px(if active { THUMB_WIDTH_ACTIVE } else { THUMB_WIDTH_IDLE });
            let left = geom.track_bounds.right() - px(THUMB_MARGIN_RIGHT) - width;
            let thumb = Bounds::new(
                point(left, geom.thumb_bounds.top()),
                size(width, geom.thumb_bounds.size.height),
            );
            let color = if active {
                theme.scrollbar_thumb_hover
            } else {
                theme.scrollbar_thumb
            };
            if dragging {
                window.paint_quad(fill(
                    geom.track_bounds,
                    theme.scrollbar_thumb.opacity(0.08),
                ));
            }
            window.paint_quad(quad(
                thumb,
                Corners::all(width * 0.5),
                color,
                px(0.),
                transparent_black(),
                gpui::BorderStyle::Solid,
            ));
        }

        let track_bounds = geom.track_bounds;
        let thumb_bounds = geom.thumb_bounds;
        let max_offset_y = geom.max_offset_y;
        let track_travel = geom.track_travel;
        let viewport_h = geom.viewport_h;

        let handle_down = self.handle.clone();
        let state_down = state.clone();
        let hitbox_down = hitbox.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if !phase.bubble() || ev.button != MouseButton::Left || !hitbox_down.is_hovered(window) {
                return;
            }
            if !track_bounds.contains(&ev.position) {
                return;
            }
            let current = handle_down.offset();
            let start_offset_y = if thumb_bounds.contains(&ev.position) {
                current.y
            } else if track_travel > px(0.) {
                let desired_thumb_top =
                    (ev.position.y - track_bounds.top() - thumb_bounds.size.height * 0.5)
                        .clamp(px(0.), track_travel);
                let ratio = f32::from(desired_thumb_top) / f32::from(track_travel);
                let new_y = -max_offset_y * ratio;
                handle_down.set_offset(point(current.x, new_y));
                new_y
            } else {
                let ratio = ((f32::from(ev.position.y) - f32::from(track_bounds.top()))
                    / f32::from(viewport_h).max(1.))
                .clamp(0., 1.);
                let new_y = -max_offset_y * ratio;
                handle_down.set_offset(point(current.x, new_y));
                new_y
            };
            let mut st = state_down.borrow_mut();
            st.dragging = true;
            st.drag_start_y = ev.position.y;
            st.drag_start_offset_y = start_offset_y;
            st.hovered = true;
            cx.stop_propagation();
            window.refresh();
        });

        let handle_move = self.handle.clone();
        let state_move = state.clone();
        let hitbox_move = hitbox.clone();
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if !phase.bubble() {
                return;
            }
            let mut st = state_move.borrow_mut();
            if st.dragging {
                if ev.pressed_button != Some(MouseButton::Left) {
                    st.dragging = false;
                    window.refresh();
                    return;
                }
                if track_travel > px(0.) {
                    let dy = ev.position.y - st.drag_start_y;
                    let delta_offset = -max_offset_y * (f32::from(dy) / f32::from(track_travel));
                    let new_y = (st.drag_start_offset_y + delta_offset).clamp(-max_offset_y, px(0.));
                    let current = handle_move.offset();
                    handle_move.set_offset(point(current.x, new_y));
                    st.last_offset_y = new_y;
                    st.last_scroll_at = Some(Instant::now());
                }
                cx.stop_propagation();
                window.refresh();
            } else {
                let now_hovered = hitbox_move.is_hovered(window);
                if now_hovered != st.hovered {
                    st.hovered = now_hovered;
                    window.refresh();
                }
            }
        });

        let state_up = state;
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() || ev.button != MouseButton::Left {
                return;
            }
            let mut st = state_up.borrow_mut();
            if st.dragging {
                st.dragging = false;
                cx.stop_propagation();
                window.refresh();
            }
        });
    }
}
