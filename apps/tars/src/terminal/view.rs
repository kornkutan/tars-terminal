// SPDX-License-Identifier: GPL-3.0-or-later
use anyhow::Result;
use gpui::{
    Anchor, App, Context, DismissEvent, Entity, FocusHandle, Focusable, MouseButton,
    MouseDownEvent, Pixels, Point, Render, ScrollEvent, Subscription, Task, Window, anchored,
    deferred, div, prelude::*, px, relative,
};
use settings::{Settings as _, SettingsStore, TerminalBell, TerminalBlink};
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
use ui::ContextMenu;

use crate::config;
use crate::stats;
use crate::terminal::element::TerminalElement;
use crate::terminal::scrollbar::{ScrollbarState, TerminalScrollbar};
use crate::terminal::types::{ContentMode, TerminalMode};

// links.rs and search.rs sit next to this file, not under a view/ directory.
#[path = "links.rs"]
mod links;
#[path = "search.rs"]
mod search;

pub use search::bind_keys as bind_search_keys;

const BLINK_INTERVAL: Duration = Duration::from_millis(530);
const BLINK_PAUSE: Duration = Duration::from_millis(500);
const RUNNING_CHECK_DELAY: Duration = Duration::from_millis(150);
const RUNNING_CHECK_INTERVAL: Duration = Duration::from_secs(2);
const RUNNING_BAR_PERIOD: Duration = Duration::from_millis(16);
const RUNNING_BAR_WIDTH: f32 = 0.35;
const RUNNING_BAR_HEIGHT: f32 = 2.;
const SEARCH_DEBUG_DELAY: Duration = Duration::from_millis(2500);
static LOG_KEYS: AtomicBool = AtomicBool::new(false);
static LOG_KEYS_INIT: Once = Once::new();

fn log_keys() -> bool {
    LOG_KEYS_INIT
        .call_once(|| LOG_KEYS.store(std::env::var("TARS_KEYS").is_ok(), Ordering::Relaxed));
    LOG_KEYS.load(Ordering::Relaxed)
}

/// The link under the pointer, set from the terminal navigation events and
/// cleared as soon as the pointer leaves it. The element stays quiet while it
/// is None.
pub struct HoverState {
    pub hovered_word: terminal::HoveredWord,
    pub tooltip: String,
}

pub struct ImeState {
    pub marked_text: String,
}

/// The shell process is gone.
pub struct Exited;

impl gpui::EventEmitter<Exited> for TerminalView {}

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
    search: Option<search::SearchState>,
    search_task: Option<Task<()>>,
    context_menu: Option<(Entity<ContextMenu>, Point<Pixels>, Subscription)>,
    running: bool,
    confirmed: bool,
    shell_pgid: Option<u32>,
    bar_phase: f32,
    running_task: Option<Task<()>>,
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

        let settings = cx.observe_global::<SettingsStore>(|_, cx| cx.notify());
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
            search: None,
            search_task: None,
            context_menu: None,
            running: false,
            confirmed: false,
            shell_pgid: None,
            bar_phase: 0.,
            running_task: None,
            _subscriptions: vec![focus_in, focus_out, settings],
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
                self.poll_running(cx);
                if let Some(terminal) = self.terminal.clone() {
                    let title = terminal.read(cx).title(true);
                    if !title.is_empty() && title != self.window_title {
                        self.window_title = title;
                    }
                }
            }
            terminal::Event::Wakeup => {
                stats::key_wakeup();
                self.poll_running(cx);
            }
            terminal::Event::CloseTerminal => {
                self.exited = true;
                cx.emit(Exited);
            }
            terminal::Event::Bell => {
                if std::env::var("TARS_DEBUG").is_ok() {
                    eprintln!(
                        "[debug] bell event, setting {:?}",
                        TerminalSettings::get_global(cx).bell
                    );
                }
                if matches!(TerminalSettings::get_global(cx).bell, TerminalBell::System) {
                    self.pending_bell = true;
                    cx.notify();
                }
            }
            terminal::Event::BlinkChanged(blinking) => {
                self.terminal_wants_blink = *blinking;
            }
            terminal::Event::NewNavigationTarget(target) => self.set_hover(target.as_ref(), cx),
            terminal::Event::Open(target) => {
                links::open(target, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn set_hover(
        &mut self,
        target: Option<&terminal::MaybeNavigationTarget>,
        cx: &mut Context<Self>,
    ) {
        let hovered_word = self
            .terminal
            .as_ref()
            .and_then(|terminal| terminal.read(cx).last_content.last_hovered_word.clone());
        self.hover = match (target, hovered_word) {
            (Some(terminal::MaybeNavigationTarget::Url(url)), Some(hovered_word)) => {
                Some(HoverState {
                    hovered_word,
                    tooltip: url.clone(),
                })
            }
            (Some(terminal::MaybeNavigationTarget::PathLike(target)), Some(hovered_word)) => {
                links::resolve(target).map(|path| HoverState {
                    hovered_word,
                    tooltip: path.to_string_lossy().into_owned(),
                })
            }
            _ => None,
        };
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

    /// Debug helper: replays `TARS_CLICK` points as cmd-clicks and
    /// `TARS_RIGHT_CLICK` points as right clicks once the window has settled.
    /// The modifier is the one the terminal engine opens links with.
    fn spawn_click_debug(&self, cx: &mut Context<Self>) {
        let left = std::env::var("TARS_CLICK").unwrap_or_default();
        let right = std::env::var("TARS_RIGHT_CLICK").unwrap_or_default();
        let drag = std::env::var("TARS_DRAG").unwrap_or_default();
        if left.is_empty() && right.is_empty() && drag.is_empty() {
            return;
        }
        let Some(window_handle) = self.window_handle else {
            return;
        };
        let mut clicks = parse_click_points(&left)
            .into_iter()
            .map(|point| (point, MouseButton::Left))
            .collect::<Vec<_>>();
        clicks.extend(
            parse_click_points(&right)
                .into_iter()
                .map(|point| (point, MouseButton::Right)),
        );
        {
            // "sx,sy>tx,ty": press on the first point, release on the second.
            if let Some((from, to)) = drag.split_once('>') {
                let from = parse_click_points(from);
                let to = parse_click_points(to);
                if let (Some(from), Some(to)) = (from.first(), to.first()) {
                    return self.spawn_drag_debug((*from, *to), window_handle, cx);
                }
            }
        }
        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            for (index, ((x, y), button)) in clicks.into_iter().enumerate() {
                if index > 0 {
                    cx.background_executor()
                        .timer(Duration::from_millis(600))
                        .await;
                }
                eprintln!("[debug] click {x},{y} {button:?}");
                cx.update_window(window_handle, |_, window, cx| {
                    dispatch_click(window, x, y, button, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn spawn_drag_debug(
        &self,
        (from, to): ((f32, f32), (f32, f32)),
        window_handle: gpui::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |_this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            cx.update_window(window_handle, |_, window, cx| {
                let modifiers = gpui::Modifiers::default();
                let (sx, sy) = from;
                let (tx, ty) = to;
                let at = |x: f32, y: f32| gpui::point(px(x), px(y));
                let steps = 8;
                window.dispatch_event(
                    gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                        position: at(sx, sy),
                        modifiers,
                        pressed_button: None,
                    }),
                    cx,
                );
                window.dispatch_event(
                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                        position: at(sx, sy),
                        modifiers,
                        button: MouseButton::Left,
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                for step in 1..=steps {
                    let t = step as f32 / steps as f32;
                    window.dispatch_event(
                        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: at(sx + (tx - sx) * t, sy + (ty - sy) * t),
                            modifiers,
                            pressed_button: Some(MouseButton::Left),
                        }),
                        cx,
                    );
                }
                window.dispatch_event(
                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                        position: at(tx, ty),
                        modifiers,
                        button: MouseButton::Left,
                        click_count: 1,
                    }),
                    cx,
                );
            })
            .ok();
        })
        .detach();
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
        if self.search.is_some() {
            self.push_query_text(text, cx);
            return;
        }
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
            // The shell forks the command a moment after it reads the return key,
            // so the first look often comes too early.
            self.poll_running(cx);
            if !self.running {
                self.schedule_running_check(RUNNING_CHECK_DELAY, cx);
            }
        }
        handled
    }

    /// True while a program other than the shell holds the terminal. The
    /// foreground group of the pty is the process that spawned the shell, the
    /// shell itself, or a job. The shell is learned the first time the
    /// foreground moves off its parent, which happens before any command runs.
    /// zsh leaves a finished job as the foreground group, so the group must
    /// still have a living member.
    fn foreground_is_job(foreground: u32, shell: &mut Option<u32>, parent: u32) -> bool {
        if foreground == parent {
            return false;
        }
        if *shell == Some(foreground) {
            return false;
        }
        if shell.is_none() {
            *shell = Some(foreground);
            return false;
        }
        process_group_alive(foreground)
    }

    fn poll_running(&mut self, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        let terminal = terminal.read(cx);
        let running = match (terminal.pid(), terminal.pid_getter()) {
            (Some(foreground), Some(getter)) => {
                let parent = getter.fallback_pid().as_u32();
                Self::foreground_is_job(foreground.as_u32(), &mut self.shell_pgid, parent)
            }
            _ => false,
        };
        if running == self.running {
            return;
        }
        // Prompt helpers come and go in a blink; a job is one that is still
        // there a moment later.
        if running && !self.confirmed {
            self.confirmed = true;
            self.schedule_running_check(RUNNING_CHECK_DELAY, cx);
            return;
        }
        if std::env::var("TARS_DEBUG").is_ok() {
            eprintln!(
                "[debug] running {running}, shell group {:?}",
                self.shell_pgid
            );
        }
        self.confirmed = false;
        self.running = running;
        if running {
            self.schedule_running_check(RUNNING_CHECK_INTERVAL, cx);
        } else {
            self.running_task = None;
        }
        cx.notify();
    }

    /// Looks again after a delay, for a command that ends without printing a
    /// prompt. A command found running hands over to the moving bar.
    fn schedule_running_check(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.running_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let running = this
                .update(cx, |view, cx| {
                    view.poll_running(cx);
                    view.running
                })
                .unwrap_or(false);
            if running {
                this.update(cx, |view, cx| view.animate_running_bar(cx))
                    .ok();
            }
        }));
    }

    /// Slides the bar along the top edge while a command runs, and looks again
    /// every couple of seconds for a command that ends quietly.
    fn animate_running_bar(&mut self, cx: &mut Context<Self>) {
        if !config::running_indicator() {
            self.schedule_running_check(RUNNING_CHECK_INTERVAL, cx);
            return;
        }
        self.running_task = Some(cx.spawn(async move |this, cx| {
            let mut ticks = 0u32;
            loop {
                cx.background_executor().timer(RUNNING_BAR_PERIOD).await;
                let keep_going = this
                    .update(cx, |view, cx| {
                        if !view.running || !config::running_indicator() {
                            return false;
                        }
                        view.bar_phase = (view.bar_phase + 0.02) % 2.;
                        ticks += 1;
                        if ticks.is_multiple_of(125) {
                            view.poll_running(cx);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    this.update(cx, |view, cx| {
                        if view.running {
                            view.schedule_running_check(RUNNING_CHECK_INTERVAL, cx);
                        }
                    })
                    .ok();
                    break;
                }
            }
        }));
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
        if self.search_key_down(event, cx) {
            cx.stop_propagation();
            return;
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
        self.close_search(cx);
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

    /// Opens the edit menu, unless the program in the terminal asked for mouse
    /// reporting, in which case the right click belongs to it.
    fn handle_right_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle.clone(), cx);
        let Some(terminal) = self.terminal.clone() else {
            return;
        };
        if terminal
            .read(cx)
            .mouse_mode(event.modifiers.shift, self.mouse_input_mode())
        {
            return;
        }
        // A click on unselected text selects the word under it, so Copy has something to take.
        if terminal.read(cx).last_content.selection.is_none() {
            terminal.update(cx, |terminal, _| {
                terminal.select_word_at_event_position(event)
            });
        }
        let focus_handle = self.focus_handle.clone();
        let read_only = self.read_only;
        let context_menu = ContextMenu::build(window, cx, move |menu, _, _| {
            menu.context(focus_handle)
                .action("Copy", Box::new(Copy))
                .when(!read_only, |menu| menu.action("Paste", Box::new(Paste)))
                .action("Select All", Box::new(SelectAll))
                .when(!read_only, |menu| {
                    menu.separator().action("Clear Screen", Box::new(Clear))
                })
        });
        window.focus(&context_menu.focus_handle(cx), cx);
        let subscription = cx.subscribe_in(
            &context_menu,
            window,
            |view, _, _: &DismissEvent, window, cx| {
                view.focus_handle.focus(window, cx);
                view.context_menu.take();
                cx.notify();
            },
        );
        self.context_menu = Some((context_menu, event.position, subscription));
        cx.notify();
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
            if std::env::var("TARS_DEBUG").is_ok() {
                eprintln!("[debug] bell played");
            }
        }
        let focus_handle = self.focus_handle.clone();
        if !self.dumped {
            self.dumped = true;
            self.spawn_click_debug(cx);
            let send = std::env::var("TARS_SEND").ok();
            // The dump must come after the shell has drawn, so a run without an
            // injected send still waits before printing.
            let waited = send.is_some() || std::env::var("TARS_RESIZE").is_ok();
            cx.spawn(async move |this, cx| {
                if let Some(send) = send {
                    let delay = std::env::var("TARS_SEND_DELAY_MS")
                        .ok()
                        .and_then(|ms| ms.parse().ok())
                        .unwrap_or(2000);
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(delay))
                        .await;
                    this.update(cx, |view, cx| {
                        if let Some(terminal) = &view.terminal {
                            let text = send.replace("\\n", "\n").replace("\\e", "\u{1b}");
                            terminal.update(cx, |terminal, _| terminal.input(text.into_bytes()));
                        }
                        view.poll_running(cx);
                        if !view.running {
                            view.schedule_running_check(RUNNING_CHECK_DELAY, cx);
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
                if !waited {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                }
                this.update(cx, |view, cx| view.dump_buffer(cx)).ok();
            })
            .detach();
            if let Ok(query) = std::env::var("TARS_SEARCH") {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SEARCH_DEBUG_DELAY).await;
                    this.update(cx, |view, cx| view.open_search_with(query, cx))
                        .ok();
                })
                .detach();
            }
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
        let search_bar = self.search.as_ref().map(|state| {
            let status = if state.query.is_empty() {
                String::new()
            } else if !state.settled {
                "...".to_string()
            } else if state.matches.is_empty() {
                "no matches".to_string()
            } else {
                format!(
                    "{} of {}",
                    state.active.map_or(0, |index| index + 1),
                    state.matches.len()
                )
            };
            let query = if state.query.is_empty() {
                "search".to_string()
            } else {
                state.query.clone()
            };
            div()
                .absolute()
                .top(px(8.))
                .right(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .max_w(px(360.))
                .overflow_hidden()
                .px(px(8.))
                .py(px(4.))
                .rounded_sm()
                .border_1()
                .border_color(colors.border)
                .bg(colors.elevated_surface_background)
                .text_sm()
                .text_color(colors.text)
                .child(div().truncate().child(query))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(colors.text_muted)
                        .child(status),
                )
        });
        div()
            .id("terminal-view")
            .size_full()
            .relative()
            .track_focus(&focus_handle)
            .key_context("Terminal")
            .bg(colors.terminal_background)
            .on_action(cx.listener(Self::toggle_search))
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
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|view, event: &MouseDownEvent, window, cx| {
                    view.handle_right_click(event, window, cx)
                }),
            )
            .child(content)
            .children((self.running && config::running_indicator()).then(|| {
                div()
                    .absolute()
                    .top_0()
                    .left(relative(
                        (1. - (1. - self.bar_phase).abs()) * (1. + RUNNING_BAR_WIDTH)
                            - RUNNING_BAR_WIDTH,
                    ))
                    .w(relative(RUNNING_BAR_WIDTH))
                    .h(px(RUNNING_BAR_HEIGHT))
                    .rounded_full()
                    .bg(colors.terminal_ansi_blue)
            }))
            .children(scrollbar)
            .children(search_bar)
            .children(self.context_menu.as_ref().map(|(menu, position, _)| {
                deferred(
                    anchored()
                        .position(*position)
                        .anchor(Anchor::TopLeft)
                        .child(menu.clone()),
                )
                .with_priority(1)
            }))
    }
}

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Signal 0 only tests whether the process group still has a member.
fn process_group_alive(pgid: u32) -> bool {
    unsafe { kill(-(pgid as i32), 0) == 0 }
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

fn dispatch_click(window: &mut Window, x: f32, y: f32, button: MouseButton, cx: &mut App) {
    let position = gpui::point(gpui::px(x), gpui::px(y));
    let modifiers = gpui::Modifiers::secondary_key(cx);
    window.dispatch_event(
        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            modifiers,
            pressed_button: None,
        }),
        cx,
    );
    window.dispatch_event(
        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
            position,
            modifiers,
            button,
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    window.dispatch_event(
        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            position,
            modifiers,
            button,
            click_count: 1,
        }),
        cx,
    );
}

fn parse_click_points(spec: &str) -> Vec<(f32, f32)> {
    spec.split(';')
        .filter_map(|group| {
            let (x, y) = group.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect()
}
