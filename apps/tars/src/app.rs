use gpui::{App, Context, Entity, FocusHandle, Focusable, Render, Window, div, prelude::*};
use theme::ActiveTheme;

use crate::pane::Pane;

pub struct AppView {
    focus_handle: FocusHandle,
    pane: Entity<Pane>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let pane = cx.new(|cx| Pane::new(window, cx));
        Self { focus_handle, pane }
    }
}

impl Focusable for AppView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = crate::stats::frame_start();
        crate::stats::mark("first-frame");
        let colors = cx.theme().colors();

        let view = div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .bg(colors.terminal_background)
            .text_color(colors.terminal_foreground)
            .child(self.pane.clone())
            .children(frame.map(|_| crate::stats::FrameEnd));
        view
    }
}
