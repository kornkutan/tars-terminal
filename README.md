<p align="center">
  <img src="apps/tars/resources/icon.png" width="128" height="128" alt="TARS Terminal app icon">
</p>

<h1 align="center">TARS Terminal</h1>

<p align="center">
  A fast, lightweight native terminal emulator for macOS, written in Rust on
  Zed's <code>gpui</code>. No editor inside. The base for a terminal built for
  agentic workflows.
</p>

<p align="center">
  <img src="docs/screenshots/main.png" width="880" alt="TARS Terminal window with styled text, the 16 color palette, truecolor and a clickable link">
</p>

## Why

Zed renders a terminal very well: GPU painted text, a cached glyph atlas, a
frame only when the terminal wakes up. All of that lives in `gpui` and the
`terminal` engine, and neither needs an editor. TARS Terminal keeps those
parts and drops the rest: the workspace is 61 crates instead of 255, the
binary is 26 MB, and no code path knows what a buffer, a language model or a
project is.

## Where it is going

This is the first step. The goal is a lightweight terminal for agentic
workflows: a place to run and watch coding agents, built on a terminal that
stays out of the way. None of that is in this repository yet. What is here is
the terminal it will be built on, finished and measured.

## What it does

- Tabs and splits: `cmd-t`, `cmd-d`, `cmd-shift-d`, drag a tab to reorder it
  or drop it into another pane.
- Search in scrollback: `cmd-f`.
- Clickable URLs and file paths with `cmd-click`.
- A bar at the top of a pane while a command runs, so you can see which of
  your panes is busy. Can be switched off.
- Session restore for every window: tabs, splits, working directories, window
  position.
- Themes, font size, key bindings, light and dark mode from `settings.json`
  and `keymap.json`.
- Menus, About, a right click menu, system bell, IME for languages such as
  Thai.

More screens: [splits](docs/screenshots/splits.png), [search](docs/screenshots/search.png).

## Performance

Measured on an M3 Pro, release build, with `tars --stats`:

| Metric | Result |
| --- | --- |
| Cold start to first painted frame | 145 to 180 ms |
| Key to shell echo, idle | p95 1.0 ms |
| CPU time per frame, 4 panes under `yes` | p95 4.5 ms |
| Resize while `yes` runs | slowest frame 8 ms |
| Idle CPU, focused | 0.2 to 0.3 percent |
| Memory, 4 panes with full scrollbacks | 162 MB |

## Build

Needs Xcode with the Metal toolchain. The Rust toolchain (1.100.0) is pinned
in `rust-toolchain.toml`.

```sh
./scripts/bootstrap.sh          # fetch vendor/zed at the pinned commit
cargo run --release -p tars     # run it
./scripts/bundle.sh             # .app and dmg in target/release/bundle
```

`bootstrap.sh` needs the network once. `bundle.sh` signs ad-hoc, so no
certificate is needed to build. On another Mac, open the app with a right
click the first time.

Tests and checks:

```sh
cargo test -p tars
cargo clippy -p tars --all-targets -- -D warnings
```

## Keys

- Tabs: `cmd-t` new, `cmd-w` close, `cmd-1` to `cmd-9` select, `ctrl-tab` and
  `ctrl-shift-tab` next and previous
- Panes: `cmd-d` split right, `cmd-shift-d` split down, `cmd-alt` with an
  arrow moves focus
- Terminal: `cmd-c`, `cmd-v`, `cmd-a` select all, `cmd-k` clear, `shift-pageup`
  and `shift-pagedown`
- Search: `cmd-f`, `enter` next match, `shift-enter` previous, `escape` close
- Links: `cmd-click` a URL or a file path opens it with the system
- Font: `cmd-=` bigger, `cmd--` smaller, `cmd-0` reset
- Window: `cmd-n` new window, `cmd-m` minimize, `cmd-q` quit

`exit` closes its tab. `cmd-w` on the last tab closes that window. The app
quits when the last window closes.

## Command line

`tars -d <path>` starts the first shell in that directory.
`tars --stats` prints boot, frame and key timings.

## Settings

`~/.config/tars-terminal/settings.json` and `keymap.json`, both written on
first run. Comments and trailing commas are allowed.

```json
{
  "theme": "One Dark",
  "terminal": {
    "font_size": 13,
    "cursor_shape": "bar",
    "bell": "system",
    "running_indicator": true
  }
}
```

Also read: `terminal.font_family`, `terminal.line_height`,
`terminal.blinking`, `terminal.shell`, `terminal.env`,
`terminal.option_as_meta`, `terminal.scroll_multiplier`,
`terminal.max_scroll_history_lines` (default 10000, capped at 50000).

Keymap example:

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

## How it is built

```
apps/tars/           the app: window, tabs, splits, terminal view, settings
vendor/zed/          Zed at commit ed8dc1b, sparse: 61 crates, one line patched
Cargo.toml           workspace root
scripts/bootstrap.sh rebuilds vendor/zed
scripts/bundle.sh    .app and dmg
```

One source line is changed inside `vendor/zed`. Every change is listed in
`PATCHES.md`.

## Docs

- `AGENTS.md`: rules for working in this code base, and the traps already paid for
- `PLAN.md`: milestones, performance budget, measured numbers, decisions
- `PATCHES.md`: every edit inside `vendor/zed`

## Status

macOS only. Feature complete as a terminal. Not signed with a Developer ID.
No releases published yet; build from source.

## License

GPL-3.0-or-later. Derived from [Zed](https://github.com/zed-industries/zed):
`terminal`, `ui` and `theme` are GPL-3.0-or-later, `gpui` is Apache-2.0.
