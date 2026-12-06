// SPDX-License-Identifier: GPL-3.0-or-later
pub mod element;
pub mod scrollbar;
pub mod types;
pub mod view;

pub use view::TerminalView;
pub use view::bind_search_keys;

use gpui::KeyBinding;
pub use view::{
    Clear, Copy, Paste, ScrollLineDown, ScrollLineUp, ScrollPageDown, ScrollPageUp, ScrollToBottom,
    ScrollToTop, SelectAll,
};

/// Key bindings for the terminal surface.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-c", Copy, Some("Terminal")),
        KeyBinding::new("cmd-v", Paste, Some("Terminal")),
        KeyBinding::new("cmd-a", SelectAll, Some("Terminal")),
        KeyBinding::new("cmd-k", Clear, Some("Terminal")),
        KeyBinding::new("cmd-up", ScrollToTop, Some("Terminal")),
        KeyBinding::new("cmd-down", ScrollToBottom, Some("Terminal")),
        KeyBinding::new("shift-pageup", ScrollPageUp, Some("Terminal")),
        KeyBinding::new("shift-pagedown", ScrollPageDown, Some("Terminal")),
        KeyBinding::new("alt-up", ScrollLineUp, Some("Terminal")),
        KeyBinding::new("alt-down", ScrollLineDown, Some("Terminal")),
    ]);
}

use anyhow::{Context as _, Result};
use gpui::{App, AppContext as _, Entity, Task, Window};
use settings::Settings as _;
use std::time::Duration;
use terminal::{Terminal, TerminalBuilder, TerminalMode as EngineMode};
use util::paths::{PathStyle, home_dir};
use util::shell::Shell;

const MAX_SCROLLBACK_LINES: usize = 50_000;

/// Spawns a login shell in the given directory, or the home directory when the
/// caller has no preference.
pub fn spawn_terminal(
    working_directory: Option<std::path::PathBuf>,
    command: Option<String>,
    window_id: u64,
    cx: &mut App,
) -> Task<Result<Entity<Terminal>>> {
    let settings = terminal::terminal_settings::TerminalSettings::get_global(cx).clone();
    let max_scroll_history_lines = settings
        .max_scroll_history_lines
        .map(|lines| lines.min(MAX_SCROLLBACK_LINES));
    let working_directory = Some(working_directory.unwrap_or_else(|| home_dir().to_path_buf()));
    let mut env: collections::HashMap<String, String> = std::env::vars().collect();
    env.extend(settings.env.clone());
    let shell = match command {
        Some(command) => Shell::WithArguments {
            program: "/bin/zsh".to_string(),
            args: vec!["-c".to_string(), command],
            title_override: None,
        },
        None => settings.shell.clone(),
    };

    cx.spawn(async move |cx| {
        let spawn = cx.update(|cx| {
            TerminalBuilder::new(
                working_directory,
                EngineMode::interactive(),
                shell,
                env,
                settings.cursor_shape,
                settings.alternate_scroll,
                max_scroll_history_lines,
                settings.path_hyperlink_regexes.clone(),
                Duration::from_millis(settings.path_hyperlink_timeout_ms),
                false,
                window_id,
                cx,
                Vec::new(),
                PathStyle::local(),
            )
        });
        let builder = spawn.await.context("failed to start shell")?;
        let terminal = cx.new(|cx| builder.subscribe(cx));
        Ok(terminal)
    })
}

/// Creates the view for a spawned terminal and focuses it.
pub fn open_terminal(
    working_directory: Option<std::path::PathBuf>,
    command: Option<String>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TerminalView> {
    let window_id = window.window_handle().window_id().as_u64();
    let terminal = spawn_terminal(working_directory, command, window_id, cx);
    cx.new(|cx| TerminalView::new_loading(terminal, window, cx))
}
