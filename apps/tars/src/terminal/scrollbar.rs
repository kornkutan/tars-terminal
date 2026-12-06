// SPDX-License-Identifier: GPL-3.0-or-later
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, Corners, DispatchPhase, Edges, Element, ElementId, Entity,
    GlobalElementId, Hsla, InspectorElementId, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Position, Style, Window, point, px, quad, relative, size,
    transparent_black,
};
use terminal::Terminal;

use crate::terminal::view::TerminalView;

const THUMB_WIDTH: f32 = 6.0;
const THUMB_MIN_HEIGHT: f32 = 24.0;
const TRACK_MARGIN: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    track: Bounds<Pixels>,
    thumb: Bounds<Pixels>,
}

/// Survives across frames so a drag keeps its grab point while the thumb moves.
#[derive(Default)]
pub struct ScrollbarState {
    grab: Cell<Option<Pixels>>,
    /// Offset already asked of the terminal but not applied yet, so a fast drag
    /// accumulates instead of measuring every step against a stale buffer.
    target: Cell<Option<usize>>,
}

impl ScrollbarState {
    fn is_dragging(&self) -> bool {
        self.grab.get().is_some()
    }
}

fn max_display_offset(total_lines: usize, viewport_lines: usize) -> usize {
    total_lines.saturating_sub(viewport_lines)
}

fn thumb_for_offset(
    track: Bounds<Pixels>,
    max_offset: usize,
    display_offset: usize,
    viewport_lines: usize,
    total_lines: usize,
) -> Bounds<Pixels> {
    let track_height = track.size.height.as_f32();
    let ratio = viewport_lines as f32 / total_lines.max(1) as f32;
    let height = (track_height * ratio)
        .max(THUMB_MIN_HEIGHT)
        .min(track_height);
    let from_top = (max_offset.saturating_sub(display_offset)) as f32 / max_offset as f32;
    let top = from_top * (track_height - height);
    Bounds::new(
        point(track.origin.x, track.origin.y + px(top)),
        size(track.size.width, px(height)),
    )
}

fn offset_for_thumb_top(
    track: Bounds<Pixels>,
    thumb_height: Pixels,
    thumb_top: Pixels,
    max_offset: usize,
) -> usize {
    let travel = (track.size.height - thumb_height).as_f32();
    if travel <= 0.0 {
        return 0;
    }
    let from_top = ((thumb_top - track.origin.y).as_f32() / travel).clamp(0.0, 1.0);
    ((1.0 - from_top) * max_offset as f32).round() as usize
}

pub struct TerminalScrollbar {
    terminal: Entity<Terminal>,
    view: Entity<TerminalView>,
    state: Rc<ScrollbarState>,
    total_lines: usize,
    viewport_lines: usize,
    display_offset: usize,
    thumb_color: Hsla,
    active_thumb_color: Hsla,
}

impl TerminalScrollbar {
    pub fn new(
        terminal: Entity<Terminal>,
        view: Entity<TerminalView>,
        state: Rc<ScrollbarState>,
        viewport_lines: usize,
        display_offset: usize,
        total_lines: usize,
        thumb_color: Hsla,
        active_thumb_color: Hsla,
    ) -> Self {
        Self {
            terminal,
            view,
            state,
            total_lines,
            viewport_lines,
            display_offset,
            thumb_color,
            active_thumb_color,
        }
    }

    fn geometry(&self, bounds: Bounds<Pixels>) -> Option<Geometry> {
        let max_offset = max_display_offset(self.total_lines, self.viewport_lines);
        if max_offset == 0 {
            return None;
        }
        let track = Bounds::new(
            point(
                bounds.origin.x + bounds.size.width - px(THUMB_WIDTH + TRACK_MARGIN),
                bounds.origin.y + px(TRACK_MARGIN),
            ),
            size(px(THUMB_WIDTH), bounds.size.height - px(2.0 * TRACK_MARGIN)),
        );
        if track.size.height <= px(THUMB_MIN_HEIGHT) {
            return None;
        }
        let thumb = thumb_for_offset(
            track,
            max_offset,
            self.display_offset,
            self.viewport_lines,
            self.total_lines,
        );
        Some(Geometry { track, thumb })
    }
}

impl Element for TerminalScrollbar {
    type RequestLayoutState = ();
    type PrepaintState = Option<Geometry>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            position: Position::Absolute,
            inset: Edges::default(),
            size: size(relative(1.), relative(1.)).map(Into::into),
            ..Default::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        self.geometry(bounds)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let Some(geometry) = prepaint.take() else {
            self.state.grab.set(None);
            self.state.target.set(None);
            return;
        };

        if !self.state.is_dragging() {
            self.state.target.set(None);
        }

        let color = if self.state.is_dragging() {
            self.active_thumb_color
        } else {
            self.thumb_color
        };
        let corners =
            Corners::all(px(THUMB_WIDTH / 2.0)).clamp_radii_for_quad_size(geometry.thumb.size);
        window.paint_quad(quad(
            geometry.thumb,
            corners,
            color,
            Edges::default(),
            transparent_black(),
            BorderStyle::default(),
        ));

        let max = max_display_offset(self.total_lines, self.viewport_lines);

        window.on_mouse_event({
            let state = self.state.clone();
            let terminal = self.terminal.clone();
            let view = self.view.clone();
            move |event: &MouseDownEvent, phase, _, cx: &mut App| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                if !geometry.track.contains(&event.position) {
                    return;
                }
                if geometry.thumb.contains(&event.position) {
                    state
                        .grab
                        .set(Some(event.position.y - geometry.thumb.origin.y));
                } else {
                    let half = geometry.thumb.size.height / 2.0;
                    let travel =
                        (geometry.track.size.height - geometry.thumb.size.height).max(px(0.));
                    let top =
                        (event.position.y - geometry.track.origin.y - half).clamp(px(0.), travel);
                    let offset = offset_for_thumb_top(
                        geometry.track,
                        geometry.thumb.size.height,
                        geometry.track.origin.y + top,
                        max,
                    );
                    scroll_to(&state, &terminal, &view, offset, cx);
                }
                cx.stop_propagation();
            }
        });

        window.on_mouse_event({
            let state = self.state.clone();
            let terminal = self.terminal.clone();
            let view = self.view.clone();
            move |event: &MouseMoveEvent, phase, _window, cx: &mut App| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let Some(grab) = state.grab.get() else {
                    return;
                };
                if event.pressed_button != Some(MouseButton::Left) {
                    state.grab.set(None);
                    state.target.set(None);
                    return;
                }
                let travel = (geometry.track.size.height - geometry.thumb.size.height).max(px(0.));
                let top = (event.position.y - geometry.track.origin.y - grab).clamp(px(0.), travel);
                let offset = offset_for_thumb_top(
                    geometry.track,
                    geometry.thumb.size.height,
                    geometry.track.origin.y + top,
                    max,
                );
                scroll_to(&state, &terminal, &view, offset, cx);
                cx.stop_propagation();
            }
        });

        window.on_mouse_event({
            let state = self.state.clone();
            move |_event: &MouseUpEvent, phase, _window, cx: &mut App| {
                if phase != DispatchPhase::Bubble || state.grab.get().is_none() {
                    return;
                }
                state.grab.set(None);
                state.target.set(None);
                cx.stop_propagation();
            }
        });
    }
}

fn scroll_to(
    state: &ScrollbarState,
    terminal: &Entity<Terminal>,
    view: &Entity<TerminalView>,
    offset: usize,
    cx: &mut App,
) {
    let base = if state.is_dragging() {
        state
            .target
            .get()
            .unwrap_or_else(|| terminal.read(cx).last_content.display_offset)
    } else {
        terminal.read(cx).last_content.display_offset
    };
    terminal.update(cx, |terminal, _| match offset.cmp(&base) {
        std::cmp::Ordering::Greater => terminal.scroll_up_by(offset - base),
        std::cmp::Ordering::Less => terminal.scroll_down_by(base - offset),
        std::cmp::Ordering::Equal => {}
    });
    state.target.set(state.is_dragging().then_some(offset));
    view.update(cx, |_, cx| cx.notify());
}
