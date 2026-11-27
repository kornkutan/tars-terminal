use gpui::{App, Context, Entity, FocusHandle, Focusable, Render, Window, div, prelude::*, px};
use theme::ActiveTheme;

use crate::terminal::TerminalView;

pub struct AppView {
    focus_handle: FocusHandle,
    terminal: Entity<TerminalView>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let command = std::env::var("TARS_COMMAND").ok();
        let terminal = crate::terminal::open_terminal(None, command, window, cx);
        let terminal_focus = terminal.read(cx).focus_handle(cx);
        window.focus(&terminal_focus, cx);
        Self {
            focus_handle,
            terminal,
        }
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
            .child(div().flex_1().w_full().child(self.terminal.clone()));

        if let Some(start) = frame {
            crate::stats::frame_end(start);
        }
        view
    }
}
