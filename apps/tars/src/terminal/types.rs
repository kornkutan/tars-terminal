// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    App, BorderStyle, Bounds, Pixels, Point, ShapedLine, TextAlign, Window, fill, outline, px, size,
};

/// The four cursor shapes a terminal can ask for, plus the hollow variant used
/// when the view is not focused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Bar,
    Block,
    Underline,
    Hollow,
}

/// Cursor geometry for one frame. A trimmed copy of the editor's cursor
/// layout, kept local so the terminal does not depend on the editor crate.
pub struct CursorLayout {
    origin: Point<Pixels>,
    block_width: Pixels,
    line_height: Pixels,
    color: gpui::Hsla,
    shape: CursorShape,
    block_text: Option<ShapedLine>,
}

impl CursorLayout {
    pub fn new(
        origin: Point<Pixels>,
        block_width: Pixels,
        line_height: Pixels,
        color: gpui::Hsla,
        shape: CursorShape,
        block_text: Option<ShapedLine>,
    ) -> Self {
        Self {
            origin,
            block_width,
            line_height,
            color,
            shape,
            block_text,
        }
    }

    fn bounds(&self, origin: Point<Pixels>) -> Bounds<Pixels> {
        match self.shape {
            CursorShape::Bar => Bounds {
                origin: self.origin + origin,
                size: size(px(2.), self.line_height),
            },
            CursorShape::Block | CursorShape::Hollow => Bounds {
                origin: self.origin + origin,
                size: size(self.block_width, self.line_height),
            },
            CursorShape::Underline => Bounds {
                origin: self.origin + origin + Point::new(Pixels::ZERO, self.line_height - px(2.)),
                size: size(self.block_width, px(2.)),
            },
        }
    }

    pub fn paint(&mut self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let bounds = window.pixel_snap_bounds(self.bounds(origin));
        let quad = if matches!(self.shape, CursorShape::Hollow) {
            outline(bounds, self.color, BorderStyle::Solid)
        } else {
            fill(bounds, self.color)
        };
        window.paint_quad(quad);

        if let Some(block_text) = &self.block_text {
            block_text
                .paint(
                    self.origin + origin,
                    self.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                )
                .ok();
        }
    }
}

/// Layout mode of the view. Only standalone exists for now; the embedded mode
/// belongs to the editor, which this app does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalMode {
    Standalone,
}

#[derive(Clone, Debug)]
pub enum ContentMode {
    Scrollable,
}

impl ContentMode {
    pub fn is_scrollable(&self) -> bool {
        matches!(self, ContentMode::Scrollable)
    }
}
