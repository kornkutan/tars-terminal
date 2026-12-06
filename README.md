# TARS Terminal

A terminal emulator built on Zed's core, with the editor removed. macOS only.

```
./scripts/bootstrap.sh          # fetch vendor/zed at the pinned commit
cargo run --release -p tars     # the product
cargo run --release -p tars -- --stats   # boot and frame timings
./scripts/bundle.sh            # .app and dmg in target/release/bundle
```

The bundle is signed ad-hoc, so no Developer ID is needed to build it. On
another Mac, open it with a right click the first time, or sign it with a real
certificate.

## Keys

- Tabs: `cmd-t` new, `cmd-w` close, `ctrl-tab` and `ctrl-shift-tab` next and
  previous, `cmd-}` and `cmd-{` next and previous
- Panes: `cmd-d` split right, `cmd-shift-d` split down, `cmd-alt` with an
  arrow moves focus, `cmd-w` on a one-tab pane closes the pane
- Terminal: `cmd-c`, `cmd-v`, `cmd-a` select all, `cmd-k` clear, `shift-pageup`
  and `shift-pagedown`, `alt-up` and `alt-down`, `cmd-up` and `cmd-down`
- Search: `cmd-f`, then `enter` next match, `shift-enter` previous, `escape` close
- Links: `cmd-click` a URL or a file path opens it with the system
- `cmd-n` new window, `cmd-q` quit

## Command line

`tars -d <path>` (or `--working-directory`) starts the first shell in that
directory and skips the saved session.

`tars --version` prints the package version.

## Session

Tabs, panes and each shell's working directory are saved to
`~/.local/state/tars-terminal/session.json` on quit and two seconds after any
tab or pane change, and restored on the next start. Scrollback is not saved.

## Settings

`~/.config/tars-terminal/settings.json` and `keymap.json`, both written on
first run. Comments and trailing commas are allowed. Changes apply on the next
start. Keys this app uses:

- `theme`: a bundled theme name such as `"One Dark"`, or
  `{ "mode": "light" | "dark" | "system", "light": "One Light", "dark": "One Dark" }`
- `terminal.font_family`, `terminal.font_size`, `terminal.line_height`
- `terminal.cursor_shape`: `block`, `bar`, `underline` or `hollow`
- `terminal.blinking`: `off`, `on` or `terminal_controlled`
- `terminal.bell`: `system` or `off`
- `terminal.shell`, `terminal.env`
- `terminal.option_as_meta`, `terminal.scroll_multiplier`
- `terminal.max_scroll_history_lines`: default 10000, capped at 50000

Other keys are ignored. A mistake in the file is printed to stderr when the app
starts from a terminal.

Keymap example, rebinding and removing:

```json
[
  {
    "context": "Terminal",
    "bindings": {
      "cmd-k": null,
      "ctrl-shift-l": "terminal::Clear"
    }
  }
]
```

`null` removes a binding. Terminal actions are `terminal::Clear`, `Copy`,
`Paste`, `SelectAll`, `ScrollToTop`, `ScrollToBottom`, `ScrollLineUp`,
`ScrollLineDown`, `ScrollPageUp`, `ScrollPageDown`. App actions are
`tars::NewTab`, `CloseTab`, `NextTab`, `PreviousTab`, `SplitRight`, `SplitDown`.

Docs:
- `AGENTS.md` agent work instructions, hard rules, traps found the hard way
- `PLAN.md` milestones, keep and drop lists, performance budget, risks
- `PATCHES.md` every edit made inside `vendor/zed`
- `scripts/bootstrap.sh` rebuilds the vendored tree from upstream

License GPL-3.0-or-later, because `terminal`, `ui` and `theme` are GPL-3.0.
