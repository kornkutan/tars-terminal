use anyhow::Result;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, MouseButton, MouseDownEvent, Pixels, Render,
    ScrollEvent, Task, Window, div, prelude::*,
};
use settings::{Settings as _, TerminalBell, TerminalBlink};
use std::rc::Rc;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use terminal::terminal_settings::{CursorShape as SettingsCursorShape, TerminalSettings};
pub use terminal::{
    Clear, Copy, Modes, MouseInputMode, Paste, ScrollLineDown, ScrollLineUp, ScrollPageDown,
    ScrollPageUp, ScrollToBottom, ScrollToTop, SelectAll, Terminal, TerminalBounds,
};
use theme::ActiveTheme;

use crate::stats;
use crate::terminal::element::TerminalElement;
use crate::terminal::scrollbar::{ScrollbarState, TerminalScrollbar};
use crate::terminal::types::{ContentMode, TerminalMode};

const BLINK_INTERVAL: Duration = Duration::from_millis(530);
const BLINK_PAUSE: Duration = Duration::from_millis(500);

static LOG_KEYS: AtomicBool = AtomicBool::new(false);
static LOG_KEYS_INIT: Once = Once::new();

fn log_keys() -> bool {
    LOG_KEYS_INIT
        .call_once(|| LOG_KEYS.store(std::env::var("TARS_KEYS").is_ok(), Ordering::Relaxed));
    LOG_KEYS.load(Ordering::Relaxed)
}

/// Filled in when link hovering lands. The element reads it and stays quiet
/// while it is None.
pub struct HoverState {
    pub hovered_word: HoveredWord,
    pub tooltip: String,
}

pub struct HoveredWord {
    pub id: usize,
}

pub struct ImeState {
    pub marked_text: String,
}

pub struct TerminalView {
    pub(crate) terminal: Option<Entity<Terminal>>,
    _terminal_task: Option<Task<()>>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) scroll_top: Pixels,
    pub(crate) ime_state: Option<ImeState>,
    pub(crate) hover: Option<HoverState>,
    pub(crate) mode: TerminalMode,
    read_only: bool,
    cursor_visible: bool,
    terminal_wants_blink: bool,
    window_title: String,
    pending_bell: bool,
    exited: bool,
    blink_task: Option<Task<()>>,
    blink_paused_until: Option<Instant>,
    scrollbar: Rc<ScrollbarState>,
    pub(crate) error: Option<String>,
    dumped: bool,
    window_handle: Option<gpui::AnyWindowHandle>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl TerminalView {
    pub fn new_loading(
        spawn: Task<Result<Entity<Terminal>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let focus_in = cx.on_focus_in(&focus_handle, window, |view, window, cx| {
            view.focus_in(window, cx);
        });
        let focus_out = cx.on_focus_out(&focus_handle, window, |view, _, window, cx| {
            view.focus_out(window, cx);
        });

        let view = Self {
            terminal: None,
            _terminal_task: Some(spawn_terminal_view(spawn, cx)),
            focus_handle,
            scroll_top: Pixels::ZERO,
            ime_state: None,
            hover: None,
            mode: TerminalMode::Standalone,
            read_only: false,
            cursor_visible: true,
            terminal_wants_blink: false,
            window_title: String::new(),
            pending_bell: false,
            exited: false,
            blink_task: None,
            blink_paused_until: None,
            scrollbar: Rc::new(ScrollbarState::default()),
            error: None,
            dumped: false,
            window_handle: Some(window.window_handle()),
            _subscriptions: vec![focus_in, focus_out],
        };
        view
    }

    /// True when the cursor should be painted this frame.
    fn should_show_cursor(&self, focused: bool, cx: &App) -> bool {
        if !focused || self.is_alt_screen(cx) {
            return true;
        }
        match TerminalSettings::get_global(cx).blinking {
            TerminalBlink::Off => true,
            TerminalBlink::TerminalControlled => !self.terminal_wants_blink,
            TerminalBlink::On => self.cursor_visible,
        }
    }

    /// True when a blink toggle would change a pixel. Alt screen, blinking off and a
    /// terminal that asked for a solid cursor all draw the cursor anyway.
    fn blink_changes_paint(&self, cx: &App) -> bool {
        if self.is_alt_screen(cx) {
            return false;
        }
        match TerminalSettings::get_global(cx).blinking {
            TerminalBlink::Off => false,
            TerminalBlink::TerminalControlled => !self.terminal_wants_blink,
            TerminalBlink::On => true,
        }
    }

    /// Keeps the cursor solid for a moment after input, the way Zed does.
    fn pause_cursor_blinking(&mut self, cx: &mut Context<Self>) {
        self.cursor_visible = true;
        self.blink_paused_until = Some(Instant::now() + BLINK_PAUSE);
        cx.notify();
    }

    fn stop_blinking(&mut self) {
        self.blink_task = None;
        self.blink_paused_until = None;
        self.cursor_visible = true;
    }

    fn start_blinking(&mut self, cx: &mut Context<Self>) {
        if self.blink_task.is_some() {
            return;
        }
        self.cursor_visible = true;
        self.blink_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK_INTERVAL).await;
                let alive = this.update(cx, |view, cx| {
                    if !view.blink_changes_paint(cx) {
                        return;
                    }
                    if view
                        .blink_paused_until
                        .is_some_and(|until| Instant::now() < until)
                    {
                        return;
                    }
                    view.blink_paused_until = None;
                    view.cursor_visible = !view.cursor_visible;
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    fn handle_terminal_event(&mut self, event: &terminal::Event, cx: &mut Context<Self>) {
        match event {
            terminal::Event::TitleChanged => {
                if let Some(terminal) = self.terminal.clone() {
                    let title = terminal.read(cx).title(true);
                    if !title.is_empty() && title != self.window_title {
                        self.window_title = title;
                    }
                }
            }
            terminal::Event::Wakeup => stats::key_wakeup(),
            terminal::Event::CloseTerminal => self.exited = true,
            terminal::Event::Bell => {
                if matches!(TerminalSettings::get_global(cx).bell, TerminalBell::System) {
                    self.pending_bell = true;
                }
            }
            terminal::Event::BlinkChanged(blinking) => {
                self.terminal_wants_blink = *blinking;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Debug helper: prints the visible buffer as plain text after a delay.
    fn dump_buffer(&self, cx: &mut Context<Self>) {
        if std::env::var("TARS_DUMP").is_err() {
            return;
        }
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let buffer = terminal.read(cx).last_content.clone();
        let mut rows: std::collections::BTreeMap<i32, String> = Default::default();
        for cell in &buffer.cells {
            let entry = rows.entry(cell.point.line).or_default();
            if entry.chars().count() < cell.point.column + 1 {
                entry.push_str(&" ".repeat(cell.point.column + 1 - entry.chars().count()));
            }
            entry.push(cell.character());
        }
        let bounds = buffer.terminal_bounds;
        eprintln!(
            "--- buffer dump -- {} cols x {} rows, cell {}x{}, display_offset {} ---",
            bounds.num_columns(),
            bounds.num_lines(),
            f32::from(bounds.cell_width),
            f32::from(bounds.line_height),
            buffer.display_offset
        );
        for (line, text) in rows {
            eprintln!("{line:>3}|{}", text.trim_end());
        }
        eprintln!("--- end ---");
        cx.notify();
    }

    /// Debug helper: resizes the window so resize reflow can be checked.
    fn resize_window(&self, delta_x: f32, delta_y: f32, cx: &mut Context<Self>) {
        let Some(window_handle) = self.window_handle else {
            return;
        };
        cx.update_window(window_handle, |_, window, _| {
            let current = window.bounds().size;
            window.resize(gpui::size(
                current.width + gpui::px(delta_x),
                current.height + gpui::px(delta_y),
            ));
        })
        .ok();
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Last title reported by the shell.
    pub fn title(&self) -> &str {
        &self.window_title
    }

    /// True once the shell process has exited. The last frame stays on screen.
    pub fn has_exited(&self) -> bool {
        self.exited
    }

    pub(crate) fn mouse_input_mode(&self) -> MouseInputMode {
        if self.read_only {
            MouseInputMode::LocalSelection
        } else {
            MouseInputMode::ReportToTerminal
        }
    }

    pub(crate) fn content_mode(&self, _window: &Window, _cx: &App) -> ContentMode {
        ContentMode::Scrollable
    }

    pub(crate) fn terminal_bounds(&self, cx: &App) -> TerminalBounds {
        self.terminal
            .as_ref()
            .map(|terminal| terminal.read(cx).last_content.terminal_bounds)
            .unwrap_or_default()
    }

    fn is_alt_screen(&self, cx: &App) -> bool {
        self.terminal.as_ref().is_some_and(|terminal| {
            terminal
                .read(cx)
                .last_content
                .mode
                .contains(Modes::ALT_SCREEN)
        })
    }

    pub(crate) fn marked_text_range(&self, _cx: &App) -> Option<std::ops::Range<usize>> {
        self.ime_state
            .as_ref()
            .map(|state| 0..state.marked_text.len())
    }

    pub(crate) fn set_marked_text(&mut self, text: String, cx: &mut Context<Self>) {
        self.ime_state = Some(ImeState { marked_text: text });
        cx.notify();
    }

    pub(crate) fn clear_marked_text(&mut self, cx: &mut Context<Self>) {
        self.ime_state = None;
        cx.notify();
    }

    pub(crate) fn commit_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.input(text.as_bytes().to_vec()));
        }
        cx.notify();
    }

    fn process_keystroke(&mut self, keystroke: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        if self.read_only {
            return false;
        }
        let Some(terminal) = &self.terminal else {
            return false;
        };
        let handled = terminal.update(cx, |terminal, cx| {
            terminal.try_keystroke(keystroke, TerminalSettings::get_global(cx).option_as_meta)
        });
        if handled {
            stats::key_sent();
            cx.notify();
        }
        handled
    }

    fn key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if log_keys() {
            eprintln!(
                "[keys] key={:?} char={:?} modifiers={:?} prefer_character_input={}",
                event.keystroke.key,
                event.keystroke.key_char,
                event.keystroke.modifiers,
                event.prefer_character_input
            );
        }
        self.pause_cursor_blinking(cx);
        if event.prefer_character_input && event.keystroke.key_char.is_some() {
            return;
        }
        if self.process_keystroke(&event.keystroke, cx) {
            cx.stop_propagation();
        }
    }

    fn focus_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cursor_shape = TerminalSettings::get_global(cx).cursor_shape;
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| {
                terminal.set_cursor_shape(cursor_shape);
                if !self.read_only {
                    terminal.focus_in();
                }
            });
        }
        self.start_blinking(cx);
        window.invalidate_character_coordinates();
        cx.notify();
    }

    fn focus_out(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.stop_blinking();
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| {
                if !self.read_only {
                    terminal.focus_out();
                }
                terminal.set_cursor_shape(SettingsCursorShape::Hollow);
            });
        }
        cx.notify();
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.copy(None));
        }
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if std::env::var("TARS_DEBUG").is_ok() {
            eprintln!("[debug] Paste action fired");
        }
        self.paste_from_clipboard(cx);
    }

    fn paste_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Some(terminal) = &self.terminal else {
            return;
        };
        let Some(clipboard) = cx.read_from_clipboard() else {
            return;
        };
        let text = clipboard.text();
        if std::env::var("TARS_DEBUG").is_ok() {
            eprintln!("[debug] paste text = {text:?}");
        }
        if let Some(text) = text {
            if log_keys() {
                eprintln!("[keys] paste {} bytes", text.len());
            }
            stats::key_sent();
            terminal.update(cx, |terminal, _| terminal.paste(&text));
        }
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.select_all());
        }
        cx.notify();
    }

    fn clear(&mut self, _: &Clear, _: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.clear());
        }
        cx.notify();
    }

    pub(crate) fn scroll_wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let multiplier = TerminalSettings::get_global(cx).scroll_multiplier.max(0.01);
        let mouse_input_mode = self.mouse_input_mode();
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| {
                terminal.scroll_wheel(event, multiplier, mouse_input_mode)
            });
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn scroll_line_up(&mut self, _: &ScrollLineUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_line_up());
        }
        cx.notify();
    }

    fn scroll_line_down(&mut self, _: &ScrollLineDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_line_down());
        }
        cx.notify();
    }

    fn scroll_page_up(&mut self, _: &ScrollPageUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_page_up());
        }
        cx.notify();
    }

    fn scroll_page_down(&mut self, _: &ScrollPageDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_page_down());
        }
        cx.notify();
    }

    fn scroll_to_top(&mut self, _: &ScrollToTop, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_alt_screen(cx) {
            return;
        }
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_to_top());
        }
        cx.notify();
    }

    fn scroll_to_bottom(&mut self, _: &ScrollToBottom, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_alt_screen(cx) {
            return;
        }
        if let Some(terminal) = &self.terminal {
            terminal.update(cx, |terminal, _| terminal.scroll_to_bottom());
        }
        cx.notify();
    }

    fn handle_mouse_down(
        &mut self,
        _event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle.clone(), cx);
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        if self.pending_bell {
            self.pending_bell = false;
            window.play_system_bell();
        }
        let focus_handle = self.focus_handle.clone();
        if !self.dumped {
            self.dumped = true;
            let send = std::env::var("TARS_SEND").ok();
            cx.spawn(async move |this, cx| {
                if let Some(send) = send {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    this.update(cx, |view, cx| {
                        if let Some(terminal) = &view.terminal {
                            let text = send.replace("\\n", "\n").replace("\\e", "\u{1b}");
                            terminal.update(cx, |terminal, _| terminal.input(text.into_bytes()));
                        }
                    })
                    .ok();
                }
                if std::env::var("TARS_RESIZE").is_ok() {
                    this.update(cx, |view, cx| view.resize_window(-260., -160., cx))
                        .ok();
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                }
                this.update(cx, |view, cx| {
                    if std::env::var("TARS_SELECT_ALL").is_ok()
                        && let Some(terminal) = view.terminal.clone()
                    {
                        terminal.update(cx, |terminal, _| terminal.select_all());
                        cx.notify();
                    }
                    if std::env::var("TARS_PASTE").is_ok() {
                        let clip = cx.read_from_clipboard().and_then(|c| c.text());
                        if std::env::var("TARS_DEBUG").is_ok() {
                            eprintln!("[debug] clipboard = {clip:?}");
                        }
                        view.paste_from_clipboard(cx);
                    }
                    if std::env::var("TARS_COPY").is_ok() {
                        if let Some(terminal) = &view.terminal {
                            terminal.update(cx, |terminal, _| terminal.copy(None));
                        }
                    }
                })
                .ok();
                if std::env::var("TARS_ENTER").is_ok() {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(1))
                        .await;
                    this.update(cx, |view, cx| {
                        if let Some(terminal) = &view.terminal {
                            terminal.update(cx, |terminal, _| terminal.input(b"\r".to_vec()));
                        }
                        cx.notify();
                    })
                    .ok();
                }
                this.update(cx, |view, cx| view.dump_buffer(cx)).ok();
            })
            .detach();
        }

        let colors = cx.theme().colors();
        let content = match &self.terminal {
            Some(terminal) => TerminalElement::new(
                terminal.clone(),
                cx.entity(),
                focus_handle.clone(),
                focused,
                self.should_show_cursor(focused, cx),
                self.mode.clone(),
            )
            .into_any_element(),
            None => div().size_full().into_any_element(),
        };
        let scrollbar = self.terminal.as_ref().map(|terminal| {
            let last_content = &terminal.read(cx).last_content;
            TerminalScrollbar::new(
                terminal.clone(),
                cx.entity(),
                self.scrollbar.clone(),
                last_content.terminal_bounds.num_lines(),
                last_content.display_offset,
                last_content.total_lines,
                colors.scrollbar_thumb_background,
                colors.scrollbar_thumb_active_background,
            )
        });
        div()
            .id("terminal-view")
            .size_full()
            .relative()
            .track_focus(&focus_handle)
            .key_context("Terminal")
            .bg(colors.terminal_background)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::clear))
            .on_action(cx.listener(Self::scroll_line_up))
            .on_action(cx.listener(Self::scroll_line_down))
            .on_action(cx.listener(Self::scroll_page_up))
            .on_action(cx.listener(Self::scroll_page_down))
            .on_action(cx.listener(Self::scroll_to_top))
            .on_action(cx.listener(Self::scroll_to_bottom))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(|view, event: &ScrollEvent, _, cx| view.scroll_wheel(event, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.handle_mouse_down(event, window, cx)
                }),
            )
            .child(content)
            .children(scrollbar)
    }
}

fn spawn_terminal_view(
    spawn: Task<Result<Entity<Terminal>>>,
    cx: &mut Context<TerminalView>,
) -> Task<()> {
    cx.spawn(async move |this, cx| match spawn.await {
        Ok(terminal) => {
            let cursor_shape = this
                .update(cx, |view, cx| {
                    view.terminal = Some(terminal.clone());
                    let events = cx.subscribe(&terminal, |view, _, event: &terminal::Event, cx| {
                        view.handle_terminal_event(event, cx);
                    });
                    view._subscriptions.push(events);
                    cx.notify();
                    TerminalSettings::get_global(cx).cursor_shape
                })
                .ok();
            if let Some(cursor_shape) = cursor_shape {
                terminal.update(cx, |terminal, _| terminal.set_cursor_shape(cursor_shape));
            }
        }
        Err(error) => {
            this.update(cx, |view, cx| {
                view.error = Some(format!("{error:#}"));
                cx.notify();
            })
            .ok();
        }
    })
}
