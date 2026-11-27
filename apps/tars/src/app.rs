use gpui::{App, Context, FocusHandle, Focusable, Render, Window, div, prelude::*, px};
use theme::ActiveTheme;

pub struct AppView {
    focus_handle: FocusHandle,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self { focus_handle }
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
            .child(
                div()
                    .h(px(38.))
                    .w_full()
                    .flex()
                    .items_center()
                    .pl(px(84.))
                    .bg(colors.title_bar_background)
                    .text_sm()
                    .child("TARS Terminal"),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(colors.text_muted)
                    .child("terminal goes here"),
            );

        if let Some(start) = frame {
            crate::stats::frame_end(start);
        }
        view
    }
}
