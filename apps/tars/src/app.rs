// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{App, Context, Entity, FocusHandle, Focusable, Render, Window, div, prelude::*};
use theme::ActiveTheme;

use crate::menu::{Minimize, Zoom};
use crate::pane::{Pane, Startup};

pub struct AppView {
    focus_handle: FocusHandle,
    pane: Entity<Pane>,
}

impl AppView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        startup: Startup,
        window_id: u64,
        command: Option<String>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let pane = cx.new(|cx| Pane::new(window, cx, startup, window_id, command));
        window.on_window_should_close(cx, {
            let pane = pane.clone();
            move |_window, cx| {
                pane.update(cx, |pane, _| pane.forget_session());
                true
            }
        });
        Self { focus_handle, pane }
    }

    pub fn save_session(&self, window: &Window, cx: &App) {
        self.pane.read(cx).save_session(window, cx);
    }
}

/// Writes the session file for every open window before the app goes away.
pub fn save_session(cx: &mut App) {
    for handle in cx.windows() {
        let Some(handle) = handle.downcast::<AppView>() else {
            continue;
        };
        handle
            .update(cx, |view, window, cx| view.save_session(window, cx))
            .ok();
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
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|_, _: &Zoom, window, _| window.zoom_window()))
            .child(self.pane.clone())
            .children(frame.map(|_| crate::stats::FrameEnd));
        view
    }
}
