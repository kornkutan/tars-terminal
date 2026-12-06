// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, ClickEvent, Context, Entity, Focusable, KeyBinding, MouseButton, MouseDownEvent, Render,
    Subscription, Window, actions, div, prelude::*, px,
};
use theme::ActiveTheme;

use crate::terminal::TerminalView;

actions!(tars, [NewTab, CloseTab, NextTab, PreviousTab]);

const TITLE_BAR_HEIGHT: f32 = 38.;
const TRAFFIC_LIGHT_PADDING: f32 = 84.;
const TAB_MIN_WIDTH: f32 = 96.;
const TAB_MAX_WIDTH: f32 = 220.;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("cmd-}", NextTab, None),
        KeyBinding::new("cmd-{", PreviousTab, None),
    ]);
}

struct Tab {
    view: Entity<TerminalView>,
    _subscription: Subscription,
}

pub struct Pane {
    tabs: Vec<Tab>,
    active: usize,
    window_title: String,
}

impl Pane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            tabs: Vec::new(),
            active: 0,
            window_title: String::new(),
        };
        let command = std::env::var("TARS_COMMAND").ok();
        this.push_tab(None, command, window, cx);
        this.spawn_debug_tabs(window, cx);
        this
    }

    fn push_tab(
        &mut self,
        working_directory: Option<PathBuf>,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = crate::terminal::open_terminal(working_directory, command, window, cx);
        let subscription = cx.observe(&view, |_, _, cx| cx.notify());
        self.tabs.push(Tab {
            view,
            _subscription: subscription,
        });
        let index = self.tabs.len() - 1;
        self.activate(index, window, cx);
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let working_directory = self.active_working_directory(cx);
        self.push_tab(working_directory, None, window, cx);
    }

    fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            crate::stats::report();
            cx.quit();
            return;
        }
        self.activate(index.saturating_sub(1), window, cx);
    }

    fn next_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() < 2 {
            return;
        }
        self.activate((self.active + 1) % self.tabs.len(), window, cx);
    }

    fn prev_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() < 2 {
            return;
        }
        let last = self.tabs.len() - 1;
        self.activate((self.active + last) % self.tabs.len(), window, cx);
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        let focus_handle = self.tabs[index].view.read(cx).focus_handle(cx);
        window.focus(&focus_handle, cx);
        cx.notify();
    }

    fn active_working_directory(&self, cx: &App) -> Option<PathBuf> {
        let view = self.tabs.get(self.active)?.view.read(cx);
        view.terminal.as_ref()?.read(cx).working_directory()
    }

    fn sync_window_title(&mut self, window: &mut Window, cx: &App) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let title = tab.view.read(cx).title();
        let title = if title.is_empty() {
            "TARS Terminal".to_string()
        } else {
            title.to_string()
        };
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
    }

    fn spawn_debug_tabs(&self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |pane, cx| {
            let Ok(requested) = std::env::var("TARS_TABS") else {
                return;
            };
            let Ok(requested) = requested.parse::<usize>() else {
                return;
            };
            cx.background_executor().timer(Duration::from_secs(2)).await;
            for _ in 1..requested {
                let opened = pane.update_in(cx, |pane, window, cx| pane.new_tab(window, cx));
                if opened.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();

        if self.tabs.is_empty() {
            return div().size_full();
        }

        self.sync_window_title(window, cx);
        let active = self.active.min(self.tabs.len() - 1);

        let mut strip = div()
            .id("tab-strip")
            .h(px(TITLE_BAR_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .pl(px(TRAFFIC_LIGHT_PADDING))
            .gap(px(1.))
            .bg(colors.title_bar_background)
            .text_sm();

        for (index, tab) in self.tabs.iter().enumerate() {
            let view = tab.view.read(cx);
            let mut label = match view.title() {
                "" => "Shell".to_string(),
                title => title.to_string(),
            };
            if view.has_exited() {
                label.push_str(" [exited]");
            }
            let is_active = index == active;

            let close = is_active.then(|| {
                div()
                    .id(("close-tab", index))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .size(px(14.))
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|style| style.bg(colors.element_hover))
                    .on_click(cx.listener(move |pane, _: &ClickEvent, window, cx| {
                        pane.close_tab(index, window, cx);
                    }))
                    .child("x")
            });

            strip = strip.child(
                div()
                    .id(("tab", index))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .flex_1()
                    .min_w(px(TAB_MIN_WIDTH))
                    .max_w(px(TAB_MAX_WIDTH))
                    .overflow_hidden()
                    .rounded_sm()
                    .bg(if is_active {
                        colors.tab_active_background
                    } else {
                        colors.tab_inactive_background
                    })
                    .text_color(if is_active {
                        colors.text
                    } else {
                        colors.text_muted
                    })
                    .when(!is_active, |tab| {
                        tab.cursor_pointer()
                            .hover(|style| style.bg(colors.element_hover))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |pane, _: &MouseDownEvent, window, cx| {
                            pane.activate(index, window, cx);
                        }),
                    )
                    .child(div().flex_1().min_w(px(0.)).truncate().child(label))
                    .children(close),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|pane, _: &NewTab, window, cx| pane.new_tab(window, cx)))
            .on_action(
                cx.listener(|pane, _: &CloseTab, window, cx| {
                    pane.close_tab(pane.active, window, cx)
                }),
            )
            .on_action(cx.listener(|pane, _: &NextTab, window, cx| pane.next_tab(window, cx)))
            .on_action(cx.listener(|pane, _: &PreviousTab, window, cx| pane.prev_tab(window, cx)))
            .child(strip)
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(self.tabs[active].view.clone()),
            )
    }
}
